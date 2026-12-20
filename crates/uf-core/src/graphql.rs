//! GraphQL de base (plan 20) : variables JSON et corps de requête HTTP.

use serde_json::{Map, Value};
use uf_model::CoreError;

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("graphql-invalid").arg("message", message.into())
}

/// Lit les variables GraphQL : texte vide = objet vide, sinon un objet JSON.
pub fn parse_variables(text: &str) -> Result<Value, CoreError> {
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let value: Value = serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
    if !value.is_object() {
        return Err(invalid("les variables GraphQL doivent être un objet JSON"));
    }
    Ok(value)
}

/// Corps JSON d'un POST GraphQL : `query`, `variables`, `operationName` optionnel.
pub fn body(
    query: &str,
    variables_text: &str,
    operation_name: Option<&str>,
) -> Result<String, CoreError> {
    let mut payload = Map::new();
    payload.insert("query".into(), Value::String(query.to_owned()));
    payload.insert("variables".into(), parse_variables(variables_text)?);
    if let Some(name) = operation_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        payload.insert("operationName".into(), Value::String(name.to_owned()));
    }
    serde_json::to_string(&Value::Object(payload)).map_err(|error| invalid(error.to_string()))
}

/// Requête GET : query string encodée (`query`, `variables`, `operationName`).
pub fn query_string(
    query: &str,
    variables_text: &str,
    operation_name: Option<&str>,
) -> Result<String, CoreError> {
    let variables = parse_variables(variables_text)?;
    let mut out = format!("query={}", encode(query));
    if variables
        .as_object()
        .is_some_and(|object| !object.is_empty())
    {
        out.push_str(&format!("&variables={}", encode(&variables.to_string())));
    }
    if let Some(name) = operation_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        out.push_str(&format!("&operationName={}", encode(name)));
    }
    Ok(out)
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_contains_query_variables_and_name() {
        let payload = body("query Q { products { id } }", "{\"first\":2}", Some("Q")).unwrap();
        let value: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(value["query"], "query Q { products { id } }");
        assert_eq!(value["variables"]["first"], 2);
        assert_eq!(value["operationName"], "Q");
        assert!(parse_variables("[1]").is_err());
        assert!(parse_variables("{oops").is_err());
        assert_eq!(parse_variables("  ").unwrap(), Value::Object(Map::new()));
    }

    #[test]
    fn get_query_string_is_encoded() {
        let query = query_string("query { categories }", "{\"a\":\"é\"}", None).unwrap();
        assert!(query.starts_with("query=query+%7B+categories+%7D"));
        assert!(query.contains("variables="));
        assert!(query.contains("%C3%A9"));
    }
}
