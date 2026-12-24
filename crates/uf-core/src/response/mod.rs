//! Analyse de réponse (plan 17) : JSON, JSONPath et vue tableau ; comparaison
//! sémantique de deux réponses (plan 39).
//!
//! Les opérations prennent les octets du body et ne touchent jamais au disque.

pub mod diff;

use serde::Serialize;
use serde_json::Value;
use serde_json_path::JsonPath;
use uf_model::CoreError;

use crate::settings::JsonValue;

fn not_json(error: serde_json::Error) -> CoreError {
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
    let path = JsonPath::parse(expression).map_err(|error| {
        CoreError::new("response-jsonpath-invalid").arg("message", error.to_string())
    })?;
    Ok(path
        .query(&value)
        .all()
        .into_iter()
        .cloned()
        .map(JsonValue)
        .collect())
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

/// Découpe un tableau en page de cellules ; `path` absent = racine.
pub fn table_page(
    bytes: &[u8],
    path: Option<&str>,
    offset: f64,
    limit: f64,
) -> Result<TablePage, CoreError> {
    let value: Value = serde_json::from_slice(bytes).map_err(not_json)?;
    let node = match path.map(str::trim).filter(|path| !path.is_empty()) {
        Some(expression) => {
            let selector = JsonPath::parse(expression).map_err(|error| {
                CoreError::new("response-jsonpath-invalid").arg("message", error.to_string())
            })?;
            selector
                .query(&value)
                .all()
                .into_iter()
                .next()
                .ok_or_else(|| CoreError::new("response-table-not-array").arg("path", expression))?
        }
        None => &value,
    };
    let Value::Array(array) = node else {
        return Err(CoreError::new("response-table-not-array"));
    };
    let offset = offset.max(0.0) as usize;
    let limit = limit.max(1.0) as usize;
    let mut columns: Vec<String> = Vec::new();
    for row in array {
        if let Value::Object(map) = row {
            for key in map.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
    }
    if columns.is_empty() {
        columns.push("value".to_owned());
    }
    let rows = array
        .iter()
        .skip(offset)
        .take(limit)
        .map(|row| match row {
            Value::Object(map) => columns
                .iter()
                .map(|name| JsonValue(map.get(name).cloned().unwrap_or(Value::Null)))
                .collect(),
            other => vec![JsonValue(other.clone())],
        })
        .collect();
    Ok(TablePage {
        columns,
        rows,
        total: array.len() as f64,
        offset: offset as f64,
    })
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

    #[test]
    fn table_page_uses_union_of_columns() {
        let page = table_page(ITEMS, Some("$.items"), 1.0, 10.0).unwrap();
        assert_eq!(page.columns, ["id", "name"]);
        assert_eq!(page.total, 2.0);
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0][0].0, Value::from(2));
        assert_eq!(
            table_page(b"{}", None, 0.0, 10.0).unwrap_err().code,
            "response-table-not-array"
        );
        assert!(hex_dump(b"AB\x00").starts_with("00000000  41 42 00"));
    }
}
