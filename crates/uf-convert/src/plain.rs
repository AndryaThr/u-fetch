//! Requêtes « simples » échangées avec les plugins d'import et d'export (plan 64) :
//! une méthode, une URL, des en-têtes et un texte, dans des dossiers.

use serde_json::json;
use uf_model::collection::{BodyType, KeyValue, Request};

use crate::common::{encode, full_url, lost, mime_of, note_folder_losses, note_request_losses};
use crate::common::{header, inline_path_params, soap_to_request};
use crate::ir::{self, Format, Ids, Import, ImportItem, Report};
use crate::live;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlainRequest {
    /// Noms des dossiers, du plus haut au plus proche.
    pub folder: Vec<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

/// Requêtes de la collection ; ce qui n'a pas d'équivalent va dans le rapport.
pub fn write(import: &Import) -> (Vec<PlainRequest>, Report) {
    let mut report = Report::default();
    let items = live::without(&import.items, "", &mut report.ignored);
    note_folder_losses(&import.root, "", &mut report);
    if import.root.auth.as_ref().is_some_and(|a| !a.is_inherit()) {
        lost(&mut report, "", "folder");
    }
    for environment in &import.environments {
        lost(&mut report, &environment.name, "environment");
    }
    for automation in &import.automations {
        lost(&mut report, &automation.name, "automation");
    }
    let mut out = Vec::new();
    write_items(&items, &mut Vec::new(), &mut out, &mut report);
    (out, report)
}

fn write_items(
    items: &[ImportItem],
    folders: &mut Vec<String>,
    out: &mut Vec<PlainRequest>,
    report: &mut Report,
) {
    for item in items {
        let location = format!("{}/{}", folders.join("/"), item.name());
        match item {
            ImportItem::Folder { folder, children } => {
                note_folder_losses(folder, &location, report);
                if folder.auth.as_ref().is_some_and(|a| !a.is_inherit()) {
                    lost(report, &location, "folder");
                }
                folders.push(item.name().to_owned());
                write_items(children, folders, out, report);
                folders.pop();
            }
            ImportItem::Request { request, examples } => {
                note_request_losses(request, examples.len(), &location, report);
                out.push(write_request(request, folders, &location, report));
            }
            ImportItem::Soap(soap) => {
                if soap.soap.is_some() {
                    lost(report, &location, "soap");
                }
                out.push(write_request(
                    &soap_to_request(soap),
                    folders,
                    &location,
                    report,
                ));
            }
            ImportItem::Graphql(gql) => {
                let body = &gql.graphql;
                if !body.files.is_empty() || !body.batch.is_empty() {
                    lost(report, &location, "body");
                }
                // Les variables sont du JSON, gabarits compris : recopiées telles quelles.
                let variables = body.variables.as_deref().unwrap_or("null");
                let mut request =
                    ir::request(gql.id.clone(), gql.name.clone(), "POST", gql.url.clone());
                request.headers = gql.headers.clone();
                request.auth = gql.auth.clone();
                request.scripts = gql.scripts.clone();
                request.body = Some(ir::text_body(
                    BodyType::Json,
                    format!(
                        "{{\"query\":{},\"variables\":{variables}}}",
                        json!(body.query)
                    ),
                ));
                out.push(write_request(&request, folders, &location, report));
            }
            ImportItem::Live(_) => {}
        }
    }
}

fn write_request(
    request: &Request,
    folders: &[String],
    location: &str,
    report: &mut Report,
) -> PlainRequest {
    if let Some(auth) = &request.auth
        && !auth.is_inherit()
        && !auth.is_none()
    {
        report
            .ignored
            .push(ir::Note::new(location, "lost-auth").arg("type", auth.kind_code()));
    }
    if request.scripts.is_some() {
        lost(report, location, "scripts");
    }
    if request.settings.is_some() {
        lost(report, location, "settings");
    }
    let mut headers = enabled(&request.headers, location, report);
    let url = inline_path_params(&request.url, &request.path_params);
    let mut out = PlainRequest {
        folder: folders.to_vec(),
        name: request.name.clone(),
        method: request.method.clone(),
        url: full_url(&url, &request.params),
        headers: Vec::new(),
        body: None,
    };
    if let Some(body) = request.body.as_ref().filter(|b| b.kind != BodyType::None) {
        out.body = match (body.kind, &body.content) {
            (BodyType::Urlencoded, _) => Some(
                body.fields
                    .iter()
                    .filter(|field| field.enabled)
                    .map(|field| {
                        let value = field.value.as_deref().unwrap_or_default();
                        format!("{}={}", encode(&field.name), encode(value))
                    })
                    .collect::<Vec<_>>()
                    .join("&"),
            ),
            (BodyType::Form | BodyType::Binary, _) | (_, None) => None,
            (_, Some(content)) => Some(content.clone()),
        };
        if out.body.is_none() {
            lost(report, location, "body");
        } else if header(&request.headers, "Content-Type").is_none() {
            headers.push(("Content-Type".to_owned(), mime_of(body.kind).to_owned()));
        }
    }
    out.headers = headers;
    out
}

fn enabled(headers: &[KeyValue], location: &str, report: &mut Report) -> Vec<(String, String)> {
    if headers.iter().any(|header| !header.enabled) {
        lost(report, location, "disabled");
    }
    headers
        .iter()
        .filter(|header| header.enabled)
        .map(|header| {
            (
                header.name.clone(),
                header.value.clone().unwrap_or_default(),
            )
        })
        .collect()
}

/// Import fait par un plugin nommé `plugin`.
pub fn read(
    plugin: &str,
    name: String,
    requests: Vec<PlainRequest>,
    warnings: Vec<String>,
    ids: Ids<'_>,
) -> Import {
    let mut import = Import::new(Format::Plugin, name, ids());
    for request in requests {
        let mut item = ir::request(ids(), request.name, &request.method, request.url);
        item.headers = request
            .headers
            .into_iter()
            .map(|(name, value)| ir::kv(name, value))
            .collect();
        if let Some(body) = request.body {
            let kind =
                header(&item.headers, "Content-Type").map_or(BodyType::Text, ir::body_type_for);
            item.body = Some(ir::text_body(kind, body));
        }
        folder_at(&mut import.items, &request.folder, ids).push(ImportItem::Request {
            request: item,
            examples: Vec::new(),
        });
    }
    import.report.imported = u32::try_from(import.requests()).unwrap_or(u32::MAX);
    for message in warnings {
        import.report.approximations.push(warning(plugin, message));
    }
    crate::common::classify(&mut import);
    import
}

/// Remarque d'un plugin, dans ses propres mots.
pub fn warning(plugin: &str, message: String) -> ir::Note {
    ir::Note::new(plugin, "plugin-warning").arg("message", message)
}

/// Contenu du dossier `path`, créé s'il manque.
fn folder_at<'a>(
    items: &'a mut Vec<ImportItem>,
    path: &[String],
    ids: Ids<'_>,
) -> &'a mut Vec<ImportItem> {
    let Some((name, rest)) = path.split_first() else {
        return items;
    };
    let found = items
        .iter()
        .position(|item| matches!(item, ImportItem::Folder { .. }) && item.name() == name);
    let index = found.unwrap_or_else(|| {
        items.push(ImportItem::Folder {
            folder: ir::folder(ids(), Some(name.clone())),
            children: Vec::new(),
        });
        items.len() - 1
    });
    let ImportItem::Folder { children, .. } = &mut items[index] else {
        unreachable!("un dossier vient d'être trouvé ou créé")
    };
    folder_at(children, rest, ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Input;

    fn ids() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("id{n}")
        }
    }

    #[test]
    fn a_collection_survives_the_round_trip() {
        let request = |folder: &[&str], name: &str| PlainRequest {
            folder: folder.iter().map(|f| (*f).to_owned()).collect(),
            name: name.to_owned(),
            method: "POST".to_owned(),
            url: "https://x.test/a?b=1".to_owned(),
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: Some("{}".to_owned()),
        };
        let requests = vec![
            request(&[], "racine"),
            request(&["A", "B"], "profonde"),
            request(&["A"], "haute"),
        ];
        let import = read(
            "demo",
            "Ma collection".to_owned(),
            requests.clone(),
            vec!["attention".to_owned()],
            &mut ids(),
        );
        assert_eq!(import.requests(), 3);
        assert_eq!(import.items.len(), 2, "un seul dossier A");
        assert_eq!(import.report.approximations[0].args["message"], "attention");
        let (again, report) = write(&import);
        assert_eq!(again, requests);
        assert_eq!(report, Report::default());
    }

    #[test]
    fn what_a_plain_request_cannot_say_is_reported() {
        let text = "### Un\n# note\nPOST https://x.test/a\nAuthorization: Basic u p\n\n{}\n\n> {% client.log(1) %}\n\n### Deux\nWEBSOCKET wss://x.test/ws\n";
        let import = crate::import(&Input::new("a.http", text), &mut ids()).unwrap();
        let (requests, report) = write(&import);
        assert_eq!(requests.len(), 1);
        let codes: Vec<&str> = report.ignored.iter().map(|n| n.code.as_str()).collect();
        for code in ["lost-auth", "lost-scripts", "lost-docs"] {
            assert!(codes.contains(&code), "{code} : {codes:?}");
        }
        assert!(report.ignored.iter().any(|n| n.location.contains("Deux")));
    }
}
