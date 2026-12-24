//! Documentation d'API générée depuis une collection (plan 56).
//!
//! Le rendu HTML est dans `uf_convert::docs` (portable) ; ici on rassemble
//! les pages : documentation, requêtes, exemples, extraits de code, schémas.

use std::fmt::Write as _;
use std::path::Path;

use serde::Serialize;
use uf_convert::codegen::{self, CodegenBody, CodegenHeader, CodegenOptions, CodegenRequest};
use uf_convert::docs::{Page, Site};
use uf_model::CoreError;
use uf_model::collection::{AuthConfig, Body, GraphqlRequest, Request, SoapRequest};
use uf_model::protocol::WsRequest;
use uf_store::collection::read_file;
use uf_store::file::Item;
use uf_store::index::{EntryKind, IndexEntry};
use uf_store::storage::Storage;

use crate::tree::Tree;

/// Bilan d'une génération de documentation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct DocsSummary {
    pub requests: u32,
    pub pages: u32,
    pub files: u32,
}

/// Fichiers produits par la documentation de la collection. Les valeurs de
/// `secrets` sont masquées partout, exemples de réponse compris.
pub fn build(tree: &Tree, secrets: &[String]) -> Result<(Site, DocsSummary), CoreError> {
    let storage = tree.storage();
    let manifest = match read_file(storage, "ufetch.yaml")?.item {
        Item::Manifest(manifest) => manifest,
        _ => return Err(CoreError::new("item-parent-invalid").arg("path", "ufetch.yaml")),
    };
    let entries = tree.snapshot().entries;
    let mut pages: Vec<Page> = Vec::new();
    let mut requests = 0u32;
    let root_folder =
        read_file(storage, "collection/_folder.yaml")
            .ok()
            .and_then(|file| match file.item {
                Item::Folder(folder) => Some(folder),
                _ => None,
            });
    let mut intro = format!(
        "# {}\n\nDocumentation générée de la collection.",
        manifest.name
    );
    if let Some(folder) = &root_folder
        && let Some(text) = folder
            .docs
            .as_deref()
            .filter(|text| !text.trim().is_empty())
    {
        let _ = write!(intro, "\n\n{text}");
    }
    pages.push(Page {
        id: "collection".into(),
        title: manifest.name.clone(),
        section: "Collection".into(),
        markdown: intro,
    });
    // Dossiers : seulement ceux qui portent une documentation.
    for entry in &entries {
        if entry.kind != EntryKind::Folder {
            continue;
        }
        let Ok(file) = read_file(storage, &entry.path) else {
            continue;
        };
        if let Item::Folder(folder) = file.item
            && let Some(text) = folder
                .docs
                .as_deref()
                .filter(|text| !text.trim().is_empty())
        {
            pages.push(Page {
                id: page_id("folder", &entry.path),
                title: entry.name.clone(),
                section: "Folders".into(),
                markdown: text.to_owned(),
            });
        }
    }
    for entry in &entries {
        let Some(kind) = entry.kind.request_kind() else {
            continue;
        };
        let Ok(file) = read_file(storage, &entry.path) else {
            continue;
        };
        let examples: Vec<Example> = examples_of(&entries, &entry.path, storage);
        let markdown = page_markdown(entry, &file.item, &examples, storage, &manifest.name);
        let _ = kind;
        pages.push(Page {
            id: page_id("request", &entry.path),
            title: entry.name.clone(),
            section: section_of(entry.kind).into(),
            markdown,
        });
        requests += 1;
    }
    for page in &mut pages {
        page.title = uf_vars::mask(&page.title, secrets);
        page.markdown = uf_vars::mask(&page.markdown, secrets);
    }
    let site = Site {
        title: manifest.name.clone(),
        description: "API documentation".into(),
        pages,
    };
    let summary = DocsSummary {
        requests,
        pages: u32::try_from(site.pages.len()).unwrap_or(u32::MAX),
        files: 2,
    };
    Ok((site, summary))
}

/// Écrit le site dans `dir` (créé au besoin) : un seul `index.html` autonome
/// et `search-index.json`.
pub fn export(tree: &Tree, dir: &Path, secrets: &[String]) -> Result<DocsSummary, CoreError> {
    let (site, summary) = build(tree, secrets)?;
    std::fs::create_dir_all(dir).map_err(|error| io(dir, &error))?;
    for (name, bytes) in uf_convert::docs::render(&site) {
        let path = dir.join(&name);
        std::fs::write(&path, bytes).map_err(|error| io(&path, &error))?;
    }
    Ok(summary)
}

fn io(path: &Path, error: &std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", error.to_string())
}

fn page_id(prefix: &str, path: &str) -> String {
    let mut out = String::from(prefix);
    for ch in path.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

fn section_of(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Request | EntryKind::Graphql | EntryKind::Soap => "Requests",
        EntryKind::Ws | EntryKind::Sse | EntryKind::Sio | EntryKind::Mqtt | EntryKind::Grpc => {
            "Realtime"
        }
        _ => "Requests",
    }
}

fn examples_of(entries: &[IndexEntry], request_path: &str, storage: &dyn Storage) -> Vec<Example> {
    let mut found: Vec<Example> = entries
        .iter()
        .filter(|entry| {
            entry.kind == EntryKind::Example && entry.parent.as_deref() == Some(request_path)
        })
        .filter_map(|entry| match read_file(storage, &entry.path).ok()?.item {
            Item::Example(example) => Some(example),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// Bloc de code Markdown dont la clôture ne peut pas être cassée par le contenu.
fn fence(lang: &str, text: &str) -> String {
    let mut longest = 0usize;
    let mut run = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let marks = "`".repeat(longest.max(2) + 1);
    format!("{marks}{lang}\n{text}\n{marks}\n")
}

fn auth_line(auth: Option<&AuthConfig>) -> Option<String> {
    let auth = auth?;
    if auth.is_none() || auth.is_inherit() {
        return None;
    }
    Some(format!(
        "**Authentification :** `{}` (type seulement)",
        auth.kind_code()
    ))
}

fn body_text(body: &Body) -> Option<String> {
    let content = body.content.clone();
    match body.kind {
        uf_model::collection::BodyType::None => None,
        uf_model::collection::BodyType::Form | uf_model::collection::BodyType::Urlencoded => {
            let fields: Vec<String> = body
                .fields
                .iter()
                .filter(|field| field.enabled)
                .map(|field| {
                    format!(
                        "{}={}",
                        field.name,
                        field.value.clone().unwrap_or_else(|| format!(
                            "@{}",
                            field.src.clone().unwrap_or_default()
                        ))
                    )
                })
                .collect();
            Some(fields.join("&"))
        }
        uf_model::collection::BodyType::Binary => {
            Some(body.src.clone().unwrap_or_else(|| "<binary>".to_owned()))
        }
        _ => content,
    }
}

fn codegen_of(request: &Request) -> CodegenRequest {
    let mut headers: Vec<CodegenHeader> = request
        .headers
        .iter()
        .filter(|header| header.enabled)
        .map(|header| CodegenHeader {
            name: header.name.clone(),
            value: redact_header(&header.name, header.value.as_deref().unwrap_or_default()),
        })
        .collect();
    if request.body.as_ref().and_then(body_text).is_some() {
        let kind = request.body.as_ref().map(|body| body.kind);
        let content_type = match kind {
            Some(uf_model::collection::BodyType::Json) => Some("application/json"),
            Some(uf_model::collection::BodyType::Xml) => Some("application/xml"),
            Some(uf_model::collection::BodyType::Html) => Some("text/html"),
            Some(uf_model::collection::BodyType::Urlencoded) => {
                Some("application/x-www-form-urlencoded")
            }
            _ => None,
        };
        if let Some(content_type) = content_type
            && !headers
                .iter()
                .any(|h| h.name.eq_ignore_ascii_case("content-type"))
        {
            headers.push(CodegenHeader {
                name: "Content-Type".into(),
                value: content_type.into(),
            });
        }
    }
    let body = match request.body.as_ref() {
        None => CodegenBody::None,
        Some(body) => match body.kind {
            uf_model::collection::BodyType::None => CodegenBody::None,
            uf_model::collection::BodyType::Form | uf_model::collection::BodyType::Urlencoded => {
                CodegenBody::Form(
                    body.fields
                        .iter()
                        .filter(|field| field.enabled)
                        .map(|field| uf_convert::codegen::CodegenPart {
                            name: field.name.clone(),
                            value: field.value.clone(),
                            file: field.src.clone(),
                            content_type: field.content_type.clone(),
                        })
                        .collect(),
                )
            }
            uf_model::collection::BodyType::Binary => CodegenBody::None,
            _ => CodegenBody::Text(body.content.clone().unwrap_or_default()),
        },
    };
    CodegenRequest {
        method: request.method.clone(),
        url: request.url.clone(),
        headers,
        body,
    }
}

fn kv_table(headers: &[(String, String)]) -> String {
    if headers.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n| Nom | Valeur |\n| --- | --- |\n");
    for (name, value) in headers {
        let _ = writeln!(out, "| `{name}` | `{value}` |");
    }
    out
}

/// En-tête `Authorization` etc. : valeur retirée si elle n'est pas une variable.
fn redact_header(name: &str, value: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let sensitive = [
        "authorization",
        "proxy-authorization",
        "cookie",
        "api-key",
        "apikey",
        "x-api-key",
        "token",
        "secret",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if sensitive && !value.contains("{{{") && !value.contains("{{") {
        return "<masqué>".to_owned();
    }
    value.to_owned()
}

fn page_markdown(
    entry: &IndexEntry,
    item: &Item,
    examples: &[Example],
    storage: &dyn Storage,
    collection: &str,
) -> String {
    let mut md = String::new();
    if let Some(method) = &entry.method {
        let _ = writeln!(md, "**Méthode :** `{method}`");
    }
    if let Some(url) = &entry.url {
        let _ = writeln!(md, "\n**URL :** `{url}`");
    }
    let _ = writeln!(md, "\n**Collection :** {collection} · `{}`", entry.path);
    match item {
        Item::Request(request) => {
            if let Some(line) = auth_line(request.auth.as_ref()) {
                let _ = writeln!(md, "\n{line}");
            }
            md.push_str(&headers_and_body(request));
            if let Some(docs) = request
                .docs
                .as_deref()
                .filter(|text| !text.trim().is_empty())
            {
                let _ = write!(md, "\n## Documentation\n\n{docs}\n");
            }
            md.push_str(&snippets(request));
        }
        Item::Graphql(request) => md.push_str(&graphql_details(request, storage)),
        Item::Soap(request) => md.push_str(&soap_details(request, storage)),
        Item::Ws(request) => md.push_str(&ws_details(request)),
        _ => {
            // Autres protocoles : au moins la documentation déclarée.
            if let Some(docs) = docs_of(item) {
                let _ = write!(md, "\n## Documentation\n\n{docs}\n");
            }
        }
    }
    md.push_str(&examples_markdown(examples));
    md
}

fn docs_of(item: &Item) -> Option<&str> {
    match item {
        Item::Request(request) => request.docs.as_deref(),
        Item::Graphql(request) => request.docs.as_deref(),
        Item::Soap(request) => request.docs.as_deref(),
        Item::Ws(request) => request.docs.as_deref(),
        Item::Sse(request) => request.docs.as_deref(),
        Item::Sio(request) => request.docs.as_deref(),
        _ => None,
    }
}

fn headers_and_body(request: &Request) -> String {
    let mut md = String::new();
    let headers: Vec<(String, String)> = request
        .headers
        .iter()
        .filter(|header| header.enabled)
        .map(|header| {
            (
                header.name.clone(),
                redact_header(&header.name, header.value.as_deref().unwrap_or_default()),
            )
        })
        .collect();
    if !headers.is_empty() {
        let _ = write!(md, "\n## En-têtes{}\n", kv_table(&headers));
    }
    let params: Vec<(String, String)> = request
        .params
        .iter()
        .filter(|p| p.enabled)
        .map(|p| (p.name.clone(), p.value.clone().unwrap_or_default()))
        .collect();
    if !params.is_empty() {
        let _ = write!(md, "\n## Paramètres de requête{}\n", kv_table(&params));
    }
    if let Some(body) = &request.body
        && let Some(text) = body_text(body)
        && !text.trim().is_empty()
    {
        let _ = write!(md, "\n## Corps de la requête\n\n{}", fence("", &text));
    }
    md
}

fn snippets(request: &Request) -> String {
    let codegen = codegen_of(request);
    let options = CodegenOptions {
        secrets: Vec::new(),
        indent: 2,
        keep_variables: true,
    };
    let mut md = String::from("\n## Extraits de code\n");
    for id in ["curl", "fetch", "python-requests"] {
        if let Ok(code) = codegen::generate(id, &codegen, &options) {
            let _ = write!(md, "\n### {id}\n\n{}", fence("", &code));
        }
    }
    md
}

fn graphql_details(request: &GraphqlRequest, storage: &dyn Storage) -> String {
    let mut md = String::new();
    if let Some(docs) = request
        .docs
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        let _ = write!(md, "\n## Documentation\n\n{docs}\n");
    }
    let _ = write!(
        md,
        "\n## Requête GraphQL\n\n{}",
        fence("graphql", &request.graphql.query)
    );
    if let Some(variables) = request
        .graphql
        .variables
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        let _ = write!(md, "\n### Variables\n\n{}", fence("json", variables));
    }
    if let Some(path) = &request.schema
        && let Ok(bytes) = storage.read(path)
    {
        let sdl = String::from_utf8_lossy(&bytes);
        let _ = write!(
            md,
            "\n## Schéma GraphQL (`{path}`)\n\n{}",
            fence("graphql", &sdl)
        );
    }
    md
}

fn soap_details(request: &SoapRequest, storage: &dyn Storage) -> String {
    let mut md = String::new();
    if let Some(docs) = request
        .docs
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        let _ = write!(md, "\n## Documentation\n\n{docs}\n");
    }
    if let Some(path) = &request.wsdl {
        let _ = writeln!(md, "\n**WSDL :** `{path}`");
        if let Ok(description) = crate::soap::describe(storage, path) {
            for service in &description.services {
                for port in &service.ports {
                    for operation in &port.operations {
                        let doc = operation
                            .doc
                            .as_deref()
                            .map(|d| format!(" — {d}"))
                            .unwrap_or_default();
                        let _ = writeln!(
                            md,
                            "- `{}` ({} {}){doc}",
                            operation.name, service.name, port.name
                        );
                    }
                }
            }
        }
    }
    let _ = write!(
        md,
        "\n## Enveloppe SOAP\n\n{}",
        fence("xml", &request.envelope)
    );
    md
}

fn ws_details(request: &WsRequest) -> String {
    let mut md = String::new();
    if let Some(docs) = request
        .docs
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        let _ = write!(md, "\n## Documentation\n\n{docs}\n");
    }
    if !request.messages.is_empty() {
        md.push_str("\n## Messages d'exemple\n");
        for message in &request.messages {
            let node = uf_model::record::ToNode::to_node(message);
            let value = uf_convert::ir::node_to_json(&node);
            let text = serde_json::to_string_pretty(&value).unwrap_or_default();
            let _ = write!(md, "\n{}\n", fence("json", &text));
        }
    }
    md
}

fn examples_markdown(examples: &[Example]) -> String {
    if examples.is_empty() {
        return String::new();
    }
    let mut md = String::from("\n## Exemples de réponse\n");
    for example in examples {
        let response = &example.response;
        let _ = write!(md, "\n### {} — statut {}\n", example.name, response.status);
        let headers: Vec<(String, String)> = response
            .headers
            .iter()
            .filter(|header| header.enabled)
            .map(|header| {
                (
                    header.name.clone(),
                    redact_header(&header.name, header.value.as_deref().unwrap_or_default()),
                )
            })
            .collect();
        md.push_str(&kv_table(&headers));
        if let Some(body) = response
            .body
            .as_deref()
            .filter(|text| !text.trim().is_empty())
        {
            let _ = write!(md, "\n{}\n", fence("", body));
        }
    }
    md
}

use uf_model::collection::Example;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_never_collides_with_its_content() {
        let text = "code ``` inside";
        let block = fence("json", text);
        assert!(block.starts_with("````json\n"));
        assert!(block.ends_with("\n````\n"));
    }

    #[test]
    fn sensitive_headers_are_redacted_without_variables() {
        assert_eq!(redact_header("Authorization", "Bearer secret"), "<masqué>");
        assert_eq!(
            redact_header("Authorization", "Bearer {{token}}"),
            "Bearer {{token}}"
        );
        assert_eq!(
            redact_header("Accept", "application/json"),
            "application/json"
        );
    }
}
