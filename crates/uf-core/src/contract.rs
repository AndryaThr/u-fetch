//! Contrat OpenAPI d'une requête (plan 54) : statut et body comparés au
//! schéma de l'opération liée par `ext.openapi.operationId`.

use uf_convert::contract::{self as schema, Mismatch};
use uf_convert::ir::get_ext;
use uf_convert::openapi;
use uf_exec::ResponseMeta;
use uf_model::CoreError;
use uf_script::TestResult;
use uf_store::file::Item;

use crate::tree::Tree;

/// Contrôle d'une réponse contre son opération OpenAPI.
#[derive(Debug, Clone)]
pub struct ResponseCheck {
    operation: Result<Operation, CoreError>,
    /// `contracts.failOnMismatch` : sans lui, un écart est signalé sans échouer.
    fail_on_mismatch: bool,
}

#[derive(Debug, Clone)]
struct Operation {
    found: schema::Operation,
}

impl ResponseCheck {
    /// `None` si la requête n'est liée à aucune opération.
    pub(crate) fn of(
        tree: &Tree,
        path: &str,
        item: &Item,
        fail_on_mismatch: bool,
    ) -> Result<Option<Self>, CoreError> {
        let Item::Request(request) = item else {
            return Ok(None);
        };
        let Some(ext) = get_ext(&request.extra, "openapi") else {
            return Ok(None);
        };
        let Some(id) = ext.get("operationId").and_then(|v| v.as_str()) else {
            return Ok(None);
        };
        let operation = Self::load(tree, path, id);
        Ok(Some(Self {
            operation,
            fail_on_mismatch,
        }))
    }

    fn load(tree: &Tree, path: &str, id: &str) -> Result<Operation, CoreError> {
        let spec = crate::specs::linked_for(tree, path).ok_or_else(|| {
            CoreError::new("contract-spec-missing").arg("operation", id.to_owned())
        })?;
        let text = crate::specs::read(tree, &spec)?;
        let root = openapi::parse_document(&text)?;
        let found = schema::operation(&root, id).ok_or_else(|| {
            CoreError::new("contract-operation-missing").arg("operation", id.to_owned())
        })?;
        Ok(Operation { found })
    }

    /// Tests ajoutés à l'onglet Tests.
    pub(crate) fn run(&self, meta: &ResponseMeta, body: &[u8]) -> Vec<TestResult> {
        let test = |problems: Vec<String>, passed: bool| TestResult {
            name: "contract".into(),
            passed,
            skipped: !passed && !self.fail_on_mismatch,
            error: (!passed).then(|| problems.join("\n")),
            line: None,
        };
        let operation = match &self.operation {
            Ok(operation) => operation,
            Err(error) => return vec![test(vec![error.to_string()], false)],
        };
        let content_type = meta
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("content-type"))
            .map(|h| h.value.as_str())
            .unwrap_or("");
        let mismatches = schema::against(&operation.found, meta.status, content_type, body);
        if mismatches.is_empty() {
            return vec![test(Vec::new(), true)];
        }
        vec![test(
            mismatches
                .iter()
                .map(|Mismatch { code, path, detail }| format!("{code} {path}: {detail}"))
                .collect(),
            false,
        )]
    }
}

/// Schéma JSON inféré de plusieurs réponses (commande de l'interface).
pub fn infer(samples: &[serde_json::Value]) -> schema::JsonSchema {
    schema::infer(samples)
}

/// Écarts d'un body avec un schéma JSON.
pub fn validate(schema: &serde_json::Value, body: &[u8]) -> Result<Vec<Mismatch>, String> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    Ok(schema::validate(schema, &value))
}

/// Vrai si une opération existe dans un document OpenAPI.
pub fn has_operation(root: &serde_json::Value, id: &str) -> bool {
    schema::operation(root, id).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_from_values() {
        let samples = vec![serde_json::json!({"id": 1}), serde_json::json!({"id": 2})];
        let inferred = infer(&samples);
        assert_eq!(inferred["type"], "object");
    }
}
