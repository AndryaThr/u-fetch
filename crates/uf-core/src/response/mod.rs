//! Analyse de réponse (plan 17) : JSON, JSONPath et vue tableau ; comparaison
//! sémantique de deux réponses (plan 39).
//!
//! Les opérations prennent les octets du body et ne touchent jamais au disque.

pub mod diff;
mod stream;

use std::io::Read;

use serde::Serialize;
use serde_json::Value;
use serde_json_path::JsonPath;
use uf_model::CoreError;

use crate::settings::JsonValue;

fn not_json(error: serde_json::Error) -> CoreError {
    // Le body a été supprimé pendant la lecture.
    if error.is_io() {
        return CoreError::new("response-expired");
    }
    CoreError::new("response-not-json").arg("message", error.to_string())
}

/// JSON indenté (2 espaces), pour la vue Pretty.
pub fn pretty_json(bytes: &[u8]) -> Result<String, CoreError> {
    let value: Value = serde_json::from_slice(bytes).map_err(not_json)?;
    serde_json::to_string_pretty(&value).map_err(not_json)
}

/// Résultats d'une expression JSONPath (`$`, `$.items[*].name`, filtres…).
pub fn jsonpath(bytes: &[u8], expression: &str) -> Result<Vec<JsonValue>, CoreError> {
    if uf_model::automation::is_xpath(expression) {
        let found = uf_soap::xpath::items(expression, &uf_soap::xml::decode(bytes))?;
        return Ok(match found {
            None => Vec::new(),
            Some(Value::Array(items)) => items.into_iter().map(JsonValue).collect(),
            Some(value) => vec![JsonValue(value)],
        });
    }
    let value: Value = serde_json::from_slice(bytes).map_err(not_json)?;
    let path = parse_path(expression)?;
    Ok(path
        .query(&value)
        .all()
        .into_iter()
        .cloned()
        .map(JsonValue)
        .collect())
}

/// Premiers résultats d'une expression.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Matches {
    pub values: Vec<JsonValue>,
    /// Il y a d'autres résultats, non rendus.
    pub more: bool,
}

/// Les `limit` premiers résultats d'une expression, sans garder le body en
/// mémoire (sauf XPath, `..`, et les filtres qui lisent la racine).
pub fn first_matches(
    mut input: impl Read,
    expression: &str,
    limit: usize,
) -> Result<Matches, CoreError> {
    if uf_model::automation::is_xpath(expression) {
        let mut bytes = Vec::new();
        input
            .read_to_end(&mut bytes)
            .map_err(|_| CoreError::new("response-expired"))?;
        let mut values = jsonpath(&bytes, expression)?;
        let more = values.len() > limit;
        values.truncate(limit);
        return Ok(Matches { values, more });
    }
    parse_path(expression)?;
    let plan = stream::plan(expression);
    let rest = parse_path(&plan.rest)?;
    let mut values = Vec::new();
    let more = stream::walk(input, &plan.steps, &mut |node| {
        let node = if plan.wrapped {
            Value::Array(vec![node])
        } else {
            node
        };
        if plan.rest == "$" {
            values.push(JsonValue(node));
        } else {
            values.extend(rest.query(&node).all().into_iter().cloned().map(JsonValue));
        }
        values.len() <= limit
    })
    .map_err(not_json)?
    .stopped;
    values.truncate(limit);
    Ok(Matches { values, more })
}

fn parse_path(expression: &str) -> Result<JsonPath, CoreError> {
    JsonPath::parse(expression).map_err(|error| {
        CoreError::new("response-jsonpath-invalid").arg("message", error.to_string())
    })
}

/// Schéma JSON déduit d'une réponse, à écrire dans `expect.schema` (plan 54).
pub fn schema(bytes: &[u8]) -> Result<JsonValue, CoreError> {
    let value: Value = serde_json::from_slice(bytes).map_err(not_json)?;
    Ok(JsonValue(uf_convert::contract::infer(&[value])))
}

/// Page d'un tableau d'objets (racine ou chemin JSONPath).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TablePage {
    pub columns: Vec<String>,
    /// Cellules, ligne par ligne, dans l'ordre de `columns` (valeur JSON ou `null`).
    pub rows: Vec<Vec<JsonValue>>,
    pub total: f64,
    pub offset: f64,
}

/// Découpe un tableau en page de cellules ; `path` absent = racine. Seules les
/// lignes de la page restent en mémoire.
pub fn table_page(
    input: impl Read,
    path: Option<&str>,
    offset: f64,
    limit: f64,
) -> Result<TablePage, CoreError> {
    let expression = path
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .unwrap_or("$");
    parse_path(expression)?;
    let offset = offset.max(0.0) as usize;
    let limit = limit.max(1.0) as usize;
    let not_array = || CoreError::new("response-table-not-array").arg("path", expression);
    let mut page = Page {
        offset,
        limit,
        columns: Vec::new(),
        kept: Vec::new(),
        total: 0,
    };
    let mut plan = stream::plan(expression);
    if plan.rest == "$" && !plan.steps.contains(&stream::Step::Each) {
        plan.steps.push(stream::Step::Rows);
        let walked = stream::walk(input, &plan.steps, &mut |row| {
            page.push(row);
            true
        })
        .map_err(not_json)?;
        if !walked.array {
            return Err(not_array());
        }
    } else {
        // Plusieurs nœuds possibles : le premier est le tableau.
        let first = first_matches(input, expression, 1)?
            .values
            .into_iter()
            .next();
        let Some(JsonValue(Value::Array(rows))) = first else {
            return Err(not_array());
        };
        rows.into_iter().for_each(|row| page.push(row));
    }
    Ok(page.finish())
}

/// Page en cours de lecture.
struct Page {
    offset: usize,
    limit: usize,
    /// Clés de toutes les lignes, dans l'ordre où elles apparaissent.
    columns: Vec<String>,
    kept: Vec<Value>,
    total: usize,
}

impl Page {
    fn push(&mut self, row: Value) {
        if let Value::Object(map) = &row {
            for key in map.keys() {
                if !self.columns.contains(key) {
                    self.columns.push(key.clone());
                }
            }
        }
        if self.total >= self.offset && self.kept.len() < self.limit {
            self.kept.push(row);
        }
        self.total += 1;
    }

    fn finish(mut self) -> TablePage {
        if self.columns.is_empty() {
            self.columns.push("value".to_owned());
        }
        let rows = self
            .kept
            .into_iter()
            .map(|row| match row {
                Value::Object(mut map) => self
                    .columns
                    .iter()
                    .map(|name| JsonValue(map.remove(name).unwrap_or(Value::Null)))
                    .collect(),
                other => vec![JsonValue(other)],
            })
            .collect();
        TablePage {
            columns: self.columns,
            rows,
            total: self.total as f64,
            offset: self.offset as f64,
        }
    }
}

/// Convertit des octets en hexadécimal lisible (16 octets par ligne).
pub fn hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (index, chunk) in bytes.chunks(16).enumerate() {
        let offset = index * 16;
        let mut hex = String::new();
        let mut ascii = String::new();
        for byte in chunk {
            hex.push_str(&format!("{byte:02x} "));
            ascii.push(if (0x20..=0x7e).contains(byte) {
                *byte as char
            } else {
                '.'
            });
        }
        out.push_str(&format!("{offset:08x}  {hex:<48} {ascii}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: &[u8] = br#"{"items":[{"id":1,"name":"a"},{"id":2,"name":"b"}]}"#;

    #[test]
    fn pretty_and_jsonpath() {
        assert!(pretty_json(ITEMS).unwrap().contains("\n  \"items\""));
        let names = jsonpath(ITEMS, "$.items[*].name").unwrap();
        let names: Vec<Value> = names.into_iter().map(|value| value.0).collect();
        assert_eq!(names, vec![Value::from("a"), Value::from("b")]);
        assert_eq!(
            jsonpath(ITEMS, "$[").unwrap_err().code,
            "response-jsonpath-invalid"
        );
        assert_eq!(
            pretty_json(b"pas du json").unwrap_err().code,
            "response-not-json"
        );
    }

    /// La lecture en flux rend la même chose que la lecture entière.
    #[test]
    fn streamed_matches_are_those_of_the_whole_document() {
        let body = br#"{"a":{"b c":[1,{"x":2,"y":[3,4]},null,"s"],"e":{}},
            "list":[{"n":1,"t":{"k":true}},{"n":5},{"n":9,"t":{"k":false}}],"0":"z"}"#;
        for expression in [
            "$",
            "$.a",
            "$.a['b c'][1].y[*]",
            "$[\"a\"][\"b c\"][-1]",
            "$.a['b c'][0:2]",
            "$.*",
            "$.a.*",
            "$.list[*].n",
            "$.list[*].t.k",
            "$.list[?@.n > 3].n",
            "$.list[?@.n > $.list[0].n].n",
            "$.a[?@[1].x == 2][1].y",
            "$..k",
            "$.list[1]['n','t']",
            "$.list[9]",
            "$.list.n",
            "$.a[0]",
            "$['0']",
            "$.0x",
        ] {
            match jsonpath(body, expression) {
                Ok(whole) => {
                    let found = first_matches(&body[..], expression, 100).unwrap();
                    let text = |values: &[JsonValue]| serde_json::to_string(values).unwrap();
                    assert_eq!(text(&found.values), text(&whole), "{expression}");
                    assert!(!found.more, "{expression}");
                }
                Err(error) => assert_eq!(
                    first_matches(&body[..], expression, 100).unwrap_err().code,
                    error.code
                ),
            }
        }
    }

    /// La lecture s'arrête une fois la limite dépassée : la suite n'est pas lue.
    #[test]
    fn a_limit_stops_the_reading() {
        let body = br#"[{"n":1},{"n":2},{"n":3}, ceci n'est pas lu"#;
        let found = first_matches(&body[..], "$[*].n", 2).unwrap();
        assert_eq!((found.values.len(), found.more), (2, true));
        assert_eq!(
            first_matches(&body[..], "$[*].n", 3).unwrap_err().code,
            "response-not-json"
        );
    }

    #[test]
    fn table_page_uses_union_of_columns() {
        let page = table_page(ITEMS, Some("$.items"), 1.0, 10.0).unwrap();
        assert_eq!(page.columns, ["id", "name"]);
        assert_eq!(page.total, 2.0);
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0][0].0, Value::from(2));
        assert_eq!(
            table_page(&b"{}"[..], None, 0.0, 10.0).unwrap_err().code,
            "response-table-not-array"
        );
        assert_eq!(table_page(&b"[]"[..], None, 0.0, 10.0).unwrap().total, 0.0);
        let second = table_page(&br#"[[1],[2,3]]"#[..], Some("$[1:]"), 0.0, 10.0).unwrap();
        assert_eq!(second.rows.len(), 2);
        assert!(hex_dump(b"AB\x00").starts_with("00000000  41 42 00"));
    }
}
