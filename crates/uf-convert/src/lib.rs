//! Importeurs et exportateurs (un module par format), génération de code.
//!
//! Crate **portable** : aucun accès disque ni réseau (l'appelant fournit les
//! octets, les fichiers voisins et les identifiants).

mod altair;
mod asyncapi;
pub mod codegen;
mod common;
pub mod contract;
pub mod curl;
pub mod docs;
pub mod graphql_schema;
pub mod har;
pub mod hoppscotch;
pub mod http_file;
pub mod httpie;
pub mod infer;
pub mod insomnia;
pub mod insomnia_v5;
pub mod ir;
pub mod live;
pub mod openapi;
pub mod opencollection;
mod paw;
pub mod plain;
pub mod postman;
mod postman_v1;
mod proto;
mod raml;
pub mod scripts;
mod soapui;
mod thunder;
mod wsdl;
mod yaak;

use serde_json::Value;
use uf_model::CoreError;

pub use common::Export;
pub use ir::{Format, Ids, Import, ImportItem, Input, Note, Report};
pub use soapui::{COMPOSITE, COMPOSITE_ORDER};

/// Format d'une entrée : inspection du contenu, puis extension du nom.
pub fn detect(input: &Input) -> Option<Format> {
    let text = input.text();
    let trimmed = text.trim_start();
    if curl::detect(trimmed) {
        return Some(Format::Curl);
    }
    if soapui::detect(trimmed) {
        return Some(Format::Soapui);
    }
    if wsdl::detect(trimmed) {
        return Some(Format::Wsdl);
    }
    let lower = input.name.to_ascii_lowercase();
    if proto::detect(&lower) {
        return Some(Format::Proto);
    }
    if http_file::detect(&input.name, trimmed) {
        return Some(Format::HttpFile);
    }
    if raml::detect(trimmed) {
        return Some(Format::Raml);
    }
    if postman_v1::detect_dump(input, None) {
        return Some(Format::PostmanDump);
    }
    let value = if trimmed.starts_with(['{', '[']) {
        serde_json::from_str::<Value>(trimmed).ok()
    } else if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        openapi::parse_document(&text).ok()
    } else {
        None
    };
    if let Some(value) = &value {
        type Detect = fn(&Value) -> bool;
        let known: &[(Detect, Format)] = &[
            (postman::detect, Format::Postman),
            (postman_v1::detect, Format::Postman),
            (postman::detect_environment, Format::PostmanEnvironment),
            (insomnia_v5::detect, Format::InsomniaV5),
            (insomnia::detect, Format::Insomnia),
            (opencollection::detect, Format::Opencollection),
            (thunder::detect, Format::Thunder),
            (httpie::detect, Format::Httpie),
            (hoppscotch::detect, Format::Hoppscotch),
            (paw::detect, Format::Paw),
            (openapi::detect, Format::Openapi),
            (asyncapi::detect, Format::Asyncapi),
            (yaak::detect, Format::Yaak),
            (altair::detect, Format::Altair),
            (har::detect, Format::Har),
            (graphql_schema::detect_introspection, Format::GraphqlSchema),
        ];
        if postman_v1::detect_dump(input, Some(value)) {
            return Some(Format::PostmanDump);
        }
        return known
            .iter()
            .find(|(detect, _)| detect(value))
            .map(|(_, format)| *format);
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

/// Importe l'entrée dans l'IR, au format détecté. Un export de compte Postman
/// contient plusieurs collections : voir [`import_all`].
pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let mut all = import_all(input, ids)?;
    if all.len() != 1 {
        let count = u32::try_from(all.len()).unwrap_or(u32::MAX);
        return Err(CoreError::new("import-several").arg("count", count));
    }
    Ok(all.remove(0))
}

/// Importe toutes les collections de l'entrée (une seule, sauf export de compte).
pub fn import_all(input: &Input, ids: Ids<'_>) -> Result<Vec<Import>, CoreError> {
    let mut imports = match detect(input) {
        Some(Format::PostmanDump) => postman_v1::import_dump(input, ids)?,
        Some(Format::Paw) => paw::import_all(input, ids)?,
        format => vec![import_format(input, format, ids)?],
    };
    imports.iter_mut().for_each(common::classify);
    Ok(imports)
}

fn import_format(input: &Input, format: Option<Format>, ids: Ids<'_>) -> Result<Import, CoreError> {
    match format {
        Some(Format::Curl) => curl::import(input, ids),
        Some(Format::Postman | Format::PostmanEnvironment) => postman::import(input, ids),
        Some(Format::Insomnia) => insomnia::import(input, ids),
        Some(Format::InsomniaV5) => insomnia_v5::import(input, ids),
        Some(Format::Opencollection) => opencollection::import(input, ids),
        Some(Format::Hoppscotch) => hoppscotch::import(input, ids),
        Some(Format::Thunder) => thunder::import(input, ids),
        Some(Format::Httpie) => httpie::import(input, ids),
        Some(Format::HttpFile) => http_file::import(input, ids),
        Some(Format::Openapi) => openapi::import(input, ids),
        Some(Format::Asyncapi) => asyncapi::import(input, ids),
        Some(Format::Yaak) => yaak::import(input, ids),
        Some(Format::Altair) => altair::import(input, ids),
        Some(Format::Wsdl) => wsdl::import(input, ids),
        Some(Format::Soapui) => soapui::import(input, ids),
        Some(Format::Proto) => proto::import(input, ids),
        Some(Format::Har) => har::import(input, ids),
        Some(Format::GraphqlSchema) => graphql_schema::import(input, ids),
        Some(Format::Paw) => paw::import(input, ids),
        Some(Format::Raml) => raml::import(input, ids),
        Some(Format::PostmanDump | Format::Asyncapi2 | Format::Plugin) | None => {
            Err(ir::unknown_format(input))
        }
    }
}

/// Formats dans lesquels une collection s'exporte.
pub const EXPORTS: &[Format] = &[
    Format::Postman,
    Format::Opencollection,
    Format::InsomniaV5,
    Format::Hoppscotch,
    Format::Httpie,
    Format::HttpFile,
    Format::Openapi,
    Format::Asyncapi,
    Format::Asyncapi2,
];

/// Écrit la collection au format `to` ; `None` s'il ne s'exporte pas.
pub fn export(import: &Import, to: Format) -> Option<Export> {
    let mut lost = Vec::new();
    // AsyncAPI ne décrit que les connexions que les autres formats laissent.
    if matches!(to, Format::Asyncapi | Format::Asyncapi2) {
        return Some(asyncapi::export(import, to == Format::Asyncapi));
    }
    let import = &Import {
        items: live::without(&import.items, "", &mut lost),
        ..import.clone()
    };
    let mut out = match to {
        Format::Postman => postman::export(import),
        Format::Opencollection => opencollection::export(import),
        Format::InsomniaV5 => insomnia_v5::export(import),
        Format::Hoppscotch => hoppscotch::export(import),
        Format::Httpie => httpie::export(import),
        Format::HttpFile => http_file::export(import),
        Format::Openapi => openapi::export(import),
        _ => return None,
    };
    out.report.ignored.extend(lost);
    for automation in &import.automations {
        common::lost(&mut out.report, &automation.name, "automation");
    }
    Some(out)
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
