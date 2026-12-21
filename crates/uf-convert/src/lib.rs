//! Importeurs et exportateurs (un module par format), génération de code.
//!
//! Crate **portable** : aucun accès disque ni réseau (l'appelant fournit les
//! octets, les fichiers voisins et les identifiants).

pub mod codegen;
pub mod curl;
pub mod graphql_schema;
pub mod har;
pub mod insomnia;
pub mod ir;
pub mod openapi;
pub mod postman;

use serde_json::Value;
use uf_model::CoreError;

pub use ir::{Format, Ids, Import, ImportItem, Input, Note, Report};

/// Format d'une entrée : inspection du contenu, puis extension du nom.
pub fn detect(input: &Input) -> Option<Format> {
    let text = input.text();
    let trimmed = text.trim_start();
    if curl::detect(trimmed) {
        return Some(Format::Curl);
    }
    let lower = input.name.to_ascii_lowercase();
    let value = if trimmed.starts_with('{') {
        serde_json::from_str::<Value>(trimmed).ok()
    } else if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        openapi::parse_document(&text).ok()
    } else {
        None
    };
    if let Some(value) = &value {
        if postman::detect(value) {
            return Some(Format::Postman);
        }
        if postman::detect_environment(value) {
            return Some(Format::PostmanEnvironment);
        }
        if insomnia::detect(value) {
            return Some(Format::Insomnia);
        }
        if openapi::detect(value) {
            return Some(Format::Openapi);
        }
        if har::detect(value) {
            return Some(Format::Har);
        }
        if graphql_schema::detect_introspection(value) {
            return Some(Format::GraphqlSchema);
        }
        return None;
    }
    if lower.ends_with(".graphql")
        || lower.ends_with(".graphqls")
        || lower.ends_with(".gql")
        || graphql_schema::looks_like_sdl(trimmed)
    {
        return Some(Format::GraphqlSchema);
    }
    None
}

/// Importe l'entrée dans l'IR, au format détecté.
pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    match detect(input) {
        Some(Format::Curl) => curl::import(input, ids),
        Some(Format::Postman | Format::PostmanEnvironment) => postman::import(input, ids),
        Some(Format::Insomnia) => insomnia::import(input, ids),
        Some(Format::Openapi) => openapi::import(input, ids),
        Some(Format::Har) => har::import(input, ids),
        Some(Format::GraphqlSchema) => graphql_schema::import(input, ids),
        None => Err(ir::unknown_format(input)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_each_format() {
        let cases = [
            ("a.txt", "curl https://x.test", Some(Format::Curl)),
            (
                "c.json",
                r#"{"info":{"schema":"https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},"item":[]}"#,
                Some(Format::Postman),
            ),
            (
                "e.json",
                r#"{"values":[],"_postman_variable_scope":"globals"}"#,
                Some(Format::PostmanEnvironment),
            ),
            (
                "i.json",
                r#"{"__export_format":4,"resources":[]}"#,
                Some(Format::Insomnia),
            ),
            (
                "o.yaml",
                "openapi: 3.0.0\ninfo:\n  title: x\npaths: {}\n",
                Some(Format::Openapi),
            ),
            ("h.har", r#"{"log":{"entries":[]}}"#, Some(Format::Har)),
            (
                "s.json",
                r#"{"data":{"__schema":{"types":[]}}}"#,
                Some(Format::GraphqlSchema),
            ),
            (
                "s.graphql",
                "type Query { a: Int }",
                Some(Format::GraphqlSchema),
            ),
            ("x.json", r#"{"a":1}"#, None),
        ];
        for (name, text, expected) in cases {
            assert_eq!(detect(&Input::new(name, text)), expected, "{name}");
        }
    }
}
