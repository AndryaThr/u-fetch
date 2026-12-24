//! Assertions générées et validation `expect:` sans script (plan 27).

use serde_json::Value;
use uf_exec::ResponseMeta;
use uf_model::CoreError;
use uf_model::expect::Expect;
use uf_script::TestResult;

/// Type d'assertion proposé au clic droit sur une valeur JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssertionKind {
    Equal,
    Type,
    Exists,
    Regex,
    Length,
}

impl AssertionKind {
    pub fn parse(name: &str) -> Result<Self, CoreError> {
        Ok(match name {
            "equal" | "equals" | "eql" => Self::Equal,
            "type" => Self::Type,
            "exists" => Self::Exists,
            "regex" | "match" => Self::Regex,
            "length" => Self::Length,
            _ => return Err(CoreError::new("assertion-kind-unknown").arg("kind", name)),
        })
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Type => "type",
            Self::Exists => "exists",
            Self::Regex => "regex",
            Self::Length => "length",
        }
    }
}

/// Traduit un JSONPath simple (`$.a.b[0]['c-d']`) en accès JavaScript sur
/// `pm.response.json()`. Les filtres et jokers ne désignent pas une valeur.
fn response_expression(path: &str) -> Option<String> {
    let path = path.trim();
    if uf_model::automation::is_xpath(path) {
        return Some(format!("uf.xml.xpath({})", Value::from(path)));
    }
    let rest = path.strip_prefix('$')?;
    let mut out = String::from("pm.response.json()");
    let chars: Vec<char> = rest.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '.' => {
                i += 1;
                let start = i;
                while i < chars.len() && chars[i] != '.' && chars[i] != '[' {
                    i += 1;
                }
                if start == i {
                    return None;
                }
                let name: String = chars[start..i].iter().collect();
                if name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
                    && !name.chars().next().is_some_and(|c| c.is_ascii_digit())
                {
                    out.push('.');
                    out.push_str(&name);
                } else {
                    out.push('[');
                    out.push_str(&serde_json::to_string(&name).ok()?);
                    out.push(']');
                }
            }
            '[' => {
                let start = i + 1;
                let mut end = start;
                let mut quote: Option<char> = None;
                while end < chars.len() {
                    let c = chars[end];
                    if let Some(q) = quote {
                        if c == q && chars.get(end.wrapping_sub(1)) != Some(&'\\') {
                            quote = None;
                        }
                    } else if c == '\'' || c == '"' {
                        quote = Some(c);
                    } else if c == ']' {
                        break;
                    }
                    end += 1;
                }
                if end >= chars.len() {
                    return None;
                }
                let raw: String = chars[start..end]
                    .iter()
                    .collect::<String>()
                    .trim()
                    .to_owned();
                if raw.is_empty() {
                    return None;
                }
                if raw.parse::<u64>().is_ok() {
                    out.push('[');
                    out.push_str(&raw);
                    out.push(']');
                } else if (raw.starts_with('\'') && raw.ends_with('\''))
                    || (raw.starts_with('"') && raw.ends_with('"'))
                {
                    let inner = &raw[1..raw.len() - 1];
                    out.push('[');
                    out.push_str(&serde_json::to_string(inner).ok()?);
                    out.push(']');
                } else {
                    return None;
                }
                i = end + 1;
            }
            _ => return None,
        }
    }
    Some(out)
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Code JavaScript d'un `pm.test` pour une assertion sur `path`.
pub fn generate(path: &str, kind: AssertionKind, value: Option<&Value>) -> String {
    let expression = response_expression(path).unwrap_or_else(|| "pm.response.json()".into());
    let literal = value
        .map(|value| value.to_string())
        .unwrap_or_else(|| "undefined".into());
    let name = match kind {
        AssertionKind::Equal => format!("{path} equals {literal}"),
        AssertionKind::Type => format!("{path} is {}", type_name(value.unwrap_or(&Value::Null))),
        AssertionKind::Exists => format!("{path} exists"),
        AssertionKind::Regex => format!("{path} matches {literal}"),
        AssertionKind::Length => format!("{path} has length {literal}"),
    };
    let test_name = serde_json::to_string(&name).unwrap_or_else(|_| "\"assertion\"".into());
    let assertion = match kind {
        AssertionKind::Equal => {
            format!("pm.expect({expression}).to.eql({literal});")
        }
        AssertionKind::Type => match value.and_then(Value::as_str).unwrap_or("undefined") {
            "null" => format!("pm.expect({expression}).to.be.null;"),
            kind => format!(
                "pm.expect({expression}).to.be.a({});",
                serde_json::to_string(kind).unwrap_or_else(|_| "\"undefined\"".into())
            ),
        },
        AssertionKind::Exists => format!("pm.expect({expression}).to.exist;"),
        AssertionKind::Regex => {
            let pattern = value.and_then(Value::as_str).unwrap_or("").to_owned();
            let pattern = serde_json::to_string(&pattern).unwrap_or_else(|_| "\"\"".into());
            format!("pm.expect({expression}).to.match(new RegExp({pattern}));")
        }
        AssertionKind::Length => {
            let length = value.and_then(Value::as_u64).unwrap_or(0);
            format!("pm.expect({expression}).to.have.lengthOf({length});")
        }
    };
    format!("pm.test({test_name}, () => {{ {assertion} }});")
}

/// Ajoute le code généré à la fin des scripts post-response d'une requête.
pub fn append(scripts: &mut Option<uf_model::collection::Scripts>, code: &str) {
    let scripts = scripts.get_or_insert_with(|| uf_model::collection::Scripts {
        pre_request: None,
        post_response: None,
        dialect: None,
        extra: Default::default(),
    });
    let existing = scripts.post_response.take().unwrap_or_default();
    scripts.post_response = Some(if existing.trim().is_empty() {
        code.to_owned()
    } else {
        format!("{}\n{code}", existing.trim_end())
    });
}

fn test(name: &str, passed: bool, failure: String) -> TestResult {
    TestResult {
        name: name.to_owned(),
        passed,
        skipped: false,
        error: (!passed).then_some(failure),
        line: None,
    }
}

/// Écarts d'un document JSON avec un schéma (plan 54), en texte lisible.
pub fn schema_problems(schema: &Value, body: &[u8]) -> Result<Vec<String>, String> {
    let value: Value = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    Ok(uf_convert::contract::validate(schema, &value)
        .into_iter()
        .map(|m| format!("{} {}: {}", m.code, m.path, m.detail))
        .collect())
}

/// Évalue `expect:` après la réponse : statut, en-têtes, durée maximale et
/// schéma JSON.
pub fn validate_expect(expect: &Expect, meta: &ResponseMeta, body: &[u8]) -> Vec<TestResult> {
    let mut out = Vec::new();
    if !expect.status.is_empty() {
        let passed = expect.status.contains(&meta.status);
        let wanted = expect
            .status
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        out.push(test(
            "expect.status",
            passed,
            format!("expected status {wanted}, got {}", meta.status),
        ));
    }
    for (name, expected) in &expect.headers.0 {
        let actual = meta
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value.as_str());
        let passed = actual == Some(expected.as_str());
        out.push(test(
            &format!("expect.header.{name}"),
            passed,
            format!(
                "expected header {name}: {expected}, got {}",
                actual.unwrap_or("missing")
            ),
        ));
    }
    if let Some(limit) = expect.max_time_ms {
        let passed = meta.timings.total <= limit;
        out.push(test(
            "expect.maxTimeMs",
            passed,
            format!("expected at most {limit} ms, got {} ms", meta.timings.total),
        ));
    }
    if let Some(schema) = &expect.schema {
        let schema = uf_convert::ir::node_to_json(&schema.0);
        match schema_problems(&schema, body) {
            Ok(problems) => out.push(test(
                "expect.schema",
                problems.is_empty(),
                problems.join("\n"),
            )),
            Err(error) => out.push(test(
                "expect.schema",
                false,
                format!("response is not JSON: {error}"),
            )),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_simple_jsonpaths_to_javascript() {
        assert_eq!(
            response_expression("$.a.b[0]['x-y']").as_deref(),
            Some("pm.response.json().a.b[0][\"x-y\"]")
        );
        assert_eq!(response_expression("$..id"), None);
        assert_eq!(response_expression("$[*]"), None);
    }

    #[test]
    fn a_schema_assertion_validates_json() {
        let schema = serde_json::json!({
            "type": "object",
            "required": ["a"],
            "properties": { "a": { "type": "integer" } }
        });
        assert!(schema_problems(&schema, br#"{"a":1}"#).unwrap().is_empty());
        let problems = schema_problems(&schema, br#"{"a":"x"}"#).unwrap();
        assert!(problems.iter().any(|p| p.contains("type")), "{problems:?}");
        assert!(schema_problems(&schema, b"pas du json").is_err());
    }

    #[test]
    fn generated_expectations_use_the_chosen_kind() {
        let equal = generate("$.a.b", AssertionKind::Equal, Some(&Value::from(42)));
        assert!(equal.contains("pm.expect(pm.response.json().a.b).to.eql(42)"));
        let length = generate("$.items", AssertionKind::Length, Some(&Value::from(2)));
        assert!(length.contains("lengthOf(2)"));
        let regex = generate("$.name", AssertionKind::Regex, Some(&Value::from("^A")));
        assert!(regex.contains("new RegExp(\"^A\")"));
        let exists = generate("$.maybe", AssertionKind::Exists, None);
        assert!(exists.contains(".to.exist"));
        let typ = generate("$.n", AssertionKind::Type, Some(&Value::from("number")));
        assert!(typ.contains(".to.be.a(\"number\")"));
    }
}
