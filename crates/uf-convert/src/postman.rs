//! Import Postman collection v2.1 (plan 22) — lecture simple sans scripts.

use serde_json::Value;
use uf_model::CoreError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRequest {
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportCollection {
    pub name: String,
    pub requests: Vec<ImportRequest>,
    pub notes: Vec<String>,
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("import-postman-invalid").arg("message", message.into())
}

/// Détection : schéma v2.0/v2.1 ou marqueur d'export.
pub fn detect(value: &Value) -> bool {
    let schema = value
        .pointer("/info/schema")
        .and_then(Value::as_str)
        .unwrap_or("");
    schema.contains("schema.getpostman.com")
        || value.get("__export_format").is_some()
        || value.pointer("/info/_postman_id").is_some() && value.get("item").is_some()
}

fn collect(items: &[Value], requests: &mut Vec<ImportRequest>, notes: &mut Vec<String>) {
    for item in items {
        if let Some(children) = item.get("item").and_then(Value::as_array) {
            collect(children, requests, notes);
            continue;
        }
        let Some(request) = item.get("request") else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Requête")
            .to_owned();
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET")
            .to_uppercase();
        let url = match request.get("url") {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Object(map)) => map
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            _ => String::new(),
        };
        if url.is_empty() {
            notes.push(format!("{name}: URL absente"));
        }
        let headers = request
            .get("header")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|header| {
                !header
                    .get("disabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            })
            .filter_map(|header| {
                Some((
                    header.get("key")?.as_str()?.to_owned(),
                    header.get("value")?.as_str()?.to_owned(),
                ))
            })
            .collect();
        let body = request
            .pointer("/body/mode")
            .and_then(Value::as_str)
            .and_then(|mode| match mode {
                "raw" => request.pointer("/body/raw").and_then(Value::as_str),
                _ => None,
            })
            .map(str::to_owned);
        if request
            .pointer("/body/mode")
            .and_then(Value::as_str)
            .is_some_and(|mode| mode != "raw")
        {
            notes.push(format!(
                "{name}: body {mode:?} non importé",
                mode = request
                    .pointer("/body/mode")
                    .and_then(Value::as_str)
                    .unwrap_or("")
            ));
        }
        if request.get("auth").is_some() {
            notes.push(format!(
                "{name}: authentification Postman à reporter manuellement"
            ));
        }
        requests.push(ImportRequest {
            name,
            method,
            url,
            headers,
            body,
        });
    }
}

/// Lit une collection Postman JSON ; renvoie ses requêtes sans les scripts ni les auth avancées.
pub fn parse(text: &str) -> Result<ImportCollection, CoreError> {
    let value: Value = serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
    if !detect(&value) {
        return Err(invalid("ce JSON n'est pas une collection Postman"));
    }
    let name = value
        .pointer("/info/name")
        .and_then(Value::as_str)
        .unwrap_or("Postman")
        .to_owned();
    let mut requests = Vec::new();
    let mut notes = Vec::new();
    if let Some(items) = value.get("item").and_then(Value::as_array) {
        collect(items, &mut requests, &mut notes);
    }
    Ok(ImportCollection {
        name,
        requests,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "info": { "name": "Catalogue", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json", "_postman_id": "x" },
      "item": [
        { "name": "Users", "item": [
          { "name": "Get user", "request": {
              "method": "GET",
              "header": [ { "key": "Accept", "value": "application/json" }, { "key": "X-Off", "value": "1", "disabled": true } ],
              "url": { "raw": "{{baseUrl}}/users" }
          } },
          { "name": "Create", "request": {
              "method": "POST",
              "header": [],
              "body": { "mode": "raw", "raw": "{\"name\":\"Ada\"}" },
              "url": "{{baseUrl}}/users"
          } }
        ] },
        { "name": "Form", "request": { "method": "POST", "url": "https://example.test/f", "body": { "mode": "formdata" } } }
      ]
    }"#;

    #[test]
    fn detects_and_walks_nested_postman_items() {
        let value: Value = serde_json::from_str(SAMPLE).unwrap();
        assert!(detect(&value));
        let imported = parse(SAMPLE).unwrap();
        assert_eq!(imported.name, "Catalogue");
        assert_eq!(imported.requests.len(), 3);
        assert_eq!(imported.requests[0].name, "Get user");
        assert_eq!(imported.requests[0].url, "{{baseUrl}}/users");
        assert_eq!(
            imported.requests[0].headers,
            vec![("Accept".into(), "application/json".into())]
        );
        assert_eq!(
            imported.requests[1].body.as_deref(),
            Some("{\"name\":\"Ada\"}")
        );
        assert!(imported.notes.iter().any(|note| note.contains("formdata")));
        assert!(parse("{\"pas\":\"postman\"}").is_err());
    }
}
