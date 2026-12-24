//! Contrats de réponse (plan 54) : schéma inféré et contrôle OpenAPI.
//!
//! Portable : aucune E/S ; l'appelant fournit le texte de la spécification.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Schéma JSON.
pub type JsonSchema = Value;

/// Écart entre une réponse et son contrat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mismatch {
    /// Code stable : `status-undocumented`, `field-missing`, `type`, `property-extra`,
    /// `invalid-json`, `schema`.
    pub code: String,
    /// Chemin dans la réponse (`$.items[0].id`) ou statut.
    pub path: String,
    pub detail: String,
}

/// Schéma JSON inféré de plusieurs réponses.
pub fn infer(samples: &[Value]) -> JsonSchema {
    let refs: Vec<&Value> = samples.iter().collect();
    crate::infer::infer(&refs)
}

/// Opération OpenAPI retrouvée par son `operationId`.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub operation_id: String,
    pub method: String,
    pub path: String,
    /// Objet `responses` avec ses `$ref` remplacées.
    pub responses: Value,
}

/// Document OpenAPI dont tous les `$ref` internes sont remplacés.
fn resolved(root: &Value) -> Value {
    let files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut spec = crate::openapi::Spec {
        root: root.clone(),
        files: &files,
        external: BTreeMap::new(),
    };
    spec.resolve(root, 0)
}

/// Lit `root` et retrouve l'opération `operationId`. `None` : absente.
pub fn operation(root: &Value, operation_id: &str) -> Option<Operation> {
    let root = resolved(root);
    let paths = root.get("paths")?.as_object()?;
    for (path, item) in paths {
        let item = item.as_object()?;
        for method in [
            "get", "put", "post", "delete", "options", "head", "patch", "trace",
        ] {
            let Some(op) = item.get(method).and_then(Value::as_object) else {
                continue;
            };
            if op.get("operationId").and_then(Value::as_str) != Some(operation_id) {
                continue;
            }
            return Some(Operation {
                operation_id: operation_id.to_owned(),
                method: method.to_owned(),
                path: path.clone(),
                responses: op.get("responses").cloned().unwrap_or(Value::Null),
            });
        }
    }
    None
}

/// Statut documenté → définition de réponse (exact, `2XX`, puis `default`).
fn response_for<'a>(responses: &'a Value, status: u16) -> Option<&'a Value> {
    let map = responses.as_object()?;
    map.get(&status.to_string())
        .or_else(|| map.get(&format!("{}XX", status / 100)))
        .or_else(|| map.get(&format!("{}xx", status / 100)))
        .or_else(|| map.get("default"))
}

/// Reconnaissance très simple (sans regex) : segments littéraux ou `[^/]+`.
fn regex_lite(pattern: &str, actual: &str) -> bool {
    let pattern = pattern.trim_start_matches('^').trim_end_matches('$');
    let parts: Vec<&str> = pattern.split("[^/]+").collect();
    if parts.len() == 1 {
        return pattern == actual;
    }
    let mut rest = actual;
    for (at, part) in parts.iter().enumerate() {
        if at == parts.len() - 1 {
            return rest == *part;
        }
        let Some(found) = rest.find(part) else {
            return false;
        };
        if at == 0 && found != 0 {
            return false;
        }
        rest = &rest[found + part.len()..];
        let end = rest.find('/').unwrap_or(rest.len());
        if end == 0 {
            return false;
        }
        rest = &rest[end..];
    }
    false
}

/// Retrouve l'opération d'une réponse observée : par `operationId`, sinon
/// par méthode et chemin.
pub fn operation_for_response(
    root: &Value,
    operation_id: Option<&str>,
    method: &str,
    url: &str,
) -> Option<Operation> {
    let root_resolved = resolved(root);
    if let Some(id) = operation_id
        && let Some(found) = operation(&root_resolved, id)
    {
        return Some(found);
    }
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .split_once("://")
        .map_or(url, |(_, rest)| {
            rest.split_once('/').map_or("/", |(_, p)| p)
        });
    let path = if url.contains("://") {
        format!("/{path}")
    } else {
        path.to_owned()
    };
    let lower = method.to_ascii_lowercase();
    let paths = root_resolved.get("paths")?.as_object()?;
    for (template, item) in paths {
        if paths_match(template, &path)
            && let Some(op) = item.get(&lower).and_then(Value::as_object)
        {
            return Some(Operation {
                operation_id: op
                    .get("operationId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                method: lower.clone(),
                path: template.clone(),
                responses: op.get("responses").cloned().unwrap_or(Value::Null),
            });
        }
    }
    None
}

fn paths_match(template: &str, actual: &str) -> bool {
    let mut pattern = String::from("^");
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        pattern.push_str(&rest[..at].replace('.', "\\."));
        match rest[at..].find('}') {
            Some(end) => {
                pattern.push_str("[^/]+");
                rest = &rest[at + end + 1..];
            }
            None => {
                pattern.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    pattern.push_str(&rest.replace('.', "\\."));
    pattern.push('$');
    regex_lite(&pattern, actual)
}

/// Type de média retenu pour la réponse.
fn media_for<'a>(
    content: &'a serde_json::Map<String, Value>,
    content_type: &str,
) -> Option<&'a Value> {
    let essence = content_type
        .split(';')
        .next()
        .unwrap_or(content_type)
        .trim()
        .to_ascii_lowercase();
    if let Some(found) = content.get(&essence).or_else(|| {
        content
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&essence))
            .map(|(_, value)| value)
    }) {
        return Some(found);
    }
    if let Some(wild) = content.get("*/*") {
        return Some(wild);
    }
    if let Some((major, _)) = essence.split_once('/')
        && let Some(wild) = content.get(&format!("{major}/*"))
    {
        return Some(wild);
    }
    if essence.contains("json") {
        return content
            .iter()
            .find(|(name, _)| name.to_ascii_lowercase().contains("json"))
            .map(|(_, value)| value);
    }
    if content.len() == 1 {
        return content.values().next();
    }
    None
}

/// Valide une réponse contre une opération OpenAPI résolue.
///
/// `url` sert seulement à retrouver l'opération si `operation_id` est absent.
pub fn check_response(
    root: &Value,
    operation_id: Option<&str>,
    method: &str,
    url: &str,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<Vec<Mismatch>, uf_model::CoreError> {
    let op = operation_for_response(root, operation_id, method, url).ok_or_else(|| {
        uf_model::CoreError::new("contract-operation-missing")
            .arg("operation", operation_id.unwrap_or(method).to_owned())
    })?;
    Ok(against(&op, status, content_type, body))
}

/// Écarts d'une réponse avec une opération déjà retrouvée.
pub fn against(op: &Operation, status: u16, content_type: &str, body: &[u8]) -> Vec<Mismatch> {
    let Some(response) = response_for(&op.responses, status) else {
        return vec![Mismatch {
            code: "status-undocumented".into(),
            path: status.to_string(),
            detail: format!("status {status} is not documented for {}", op.operation_id),
        }];
    };
    let Some(content) = response.get("content").and_then(Value::as_object) else {
        return Vec::new();
    };
    let Some(media) = media_for(content, content_type) else {
        return Vec::new();
    };
    let Some(schema) = media.get("schema") else {
        return Vec::new();
    };
    let value: Value = if body.is_empty() {
        Value::Null
    } else {
        match serde_json::from_slice(body) {
            Ok(value) => value,
            Err(error) => {
                if content_type.to_ascii_lowercase().contains("json")
                    || media.get("schema").and_then(|s| s.get("type")).is_some()
                {
                    return vec![Mismatch {
                        code: "invalid-json".into(),
                        path: "$".into(),
                        detail: error.to_string(),
                    }];
                }
                return Vec::new();
            }
        }
    };
    validate(schema, &value)
}

/// Validation JSON Schema → écarts classés.
pub fn validate(schema: &Value, instance: &Value) -> Vec<Mismatch> {
    let validator = match jsonschema::validator_for(schema) {
        Ok(validator) => validator,
        Err(error) => {
            return vec![Mismatch {
                code: "schema".into(),
                path: "$".into(),
                detail: format!("invalid schema: {error}"),
            }];
        }
    };
    use jsonschema::error::ValidationErrorKind;
    let mut out = Vec::new();
    for error in validator.iter_errors(instance).take(100) {
        let at = format!("{}", error.instance_path);
        let at = if at.is_empty() {
            "$".to_owned()
        } else {
            format!("${at}")
        };
        match &error.kind {
            ValidationErrorKind::Required { property } => out.push(Mismatch {
                code: "field-missing".into(),
                path: format!("{at}/{}", property.as_str().unwrap_or("?")),
                detail: error.to_string(),
            }),
            ValidationErrorKind::Type { .. } => out.push(Mismatch {
                code: "type".into(),
                path: at,
                detail: error.to_string(),
            }),
            ValidationErrorKind::AdditionalProperties { unexpected } => {
                for name in unexpected {
                    out.push(Mismatch {
                        code: "property-extra".into(),
                        path: format!("{at}/{name}"),
                        detail: error.to_string(),
                    });
                }
            }
            _ => out.push(Mismatch {
                code: "schema".into(),
                path: at,
                detail: error.to_string(),
            }),
        }
    }
    out
}

/// Schéma JSON d'une assertion native (`expect.schema`).
pub fn assertion(schema: &Value) -> Value {
    json!({ "schema": schema })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Value {
        json!({
            "openapi": "3.1.0",
            "info": { "title": "T", "version": "1" },
            "paths": {
                "/items/{id}": {
                    "get": {
                        "operationId": "getItem",
                        "responses": {
                            "200": {
                                "description": "ok",
                                "content": { "application/json": { "schema": {
                                    "type": "object",
                                    "required": ["id", "name"],
                                    "properties": {
                                        "id": { "type": "integer" },
                                        "name": { "type": "string" }
                                    },
                                    "additionalProperties": false
                                } } }
                            }
                        }
                    }
                }
            }
        })
    }

    #[test]
    fn validates_and_reports_each_kind() {
        let root = spec();
        let op = operation(&root, "getItem").unwrap();
        assert_eq!(op.method, "get");
        assert!(against(&op, 200, "application/json", br#"{"id":1,"name":"a"}"#).is_empty());
        let missing = against(&op, 200, "application/json", br#"{"id":1}"#);
        assert_eq!(missing[0].code, "field-missing");
        assert!(missing[0].path.ends_with("/name"), "{}", missing[0].path);
        let kind = against(&op, 200, "application/json", br#"{"id":"x","name":"a"}"#);
        assert_eq!(kind[0].code, "type");
        let extra = against(
            &op,
            200,
            "application/json",
            br#"{"id":1,"name":"a","x":2}"#,
        );
        assert_eq!(extra[0].code, "property-extra");
        let status = against(&op, 404, "application/json", b"{}");
        assert_eq!(status[0].code, "status-undocumented");
    }

    #[test]
    fn finds_an_operation_by_method_and_path() {
        let root = spec();
        let op = operation_for_response(&root, None, "GET", "http://h/items/42?x=1").unwrap();
        assert_eq!(op.operation_id, "getItem");
        assert!(operation_for_response(&root, None, "POST", "http://h/items/42").is_none());
    }

    #[test]
    fn the_inferred_schema_validates_its_samples() {
        let samples: Vec<Value> = (0..10)
            .map(|n| json!({ "id": n, "kind": if n % 2 == 0 { "a" } else { "b" }, "tags": ["x"] }))
            .collect();
        let schema = infer(&samples);
        assert_eq!(schema["properties"]["kind"]["enum"], json!(["a", "b"]));
        for sample in &samples {
            assert!(validate(&schema, sample).is_empty(), "{sample}");
        }
    }
}
