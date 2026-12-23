//! HTTPie Desktop 1.0 (plan 35) : espace de travail, collection, requête ou
//! environnement. Une collection HTTPie n'a qu'un niveau, sans scripts ni exemples.

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    ApiKeyIn, AuthConfig, Body, BodyType, Environment, FieldType, Folder, FormField, KeyValue,
    Request, Variable,
};
use uf_model::node::Map;

use crate::common::{
    Export, bare_url, compact, fields_body, file_body, flag, give_back, graphql_request, keep_rest,
    list, lost, note_folder_losses, note_request_losses, original_auth, separate_params,
    soap_to_request, str_of, text_of,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, Report, body_type_for, folder, invalid, kv,
    request, text_body,
};

const FORMAT: &str = "httpie";

pub fn detect(value: &Value) -> bool {
    value.pointer("/meta/format").and_then(Value::as_str) == Some("httpie")
}

fn pairs(value: &Value, key: &str) -> Vec<KeyValue> {
    list(value, key)
        .map(|v| KeyValue {
            enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            ..kv(
                str_of(v, "name").unwrap_or_default(),
                str_of(v, "value").unwrap_or_default(),
            )
        })
        .collect()
}

fn pairs_json(pairs: &[KeyValue]) -> Value {
    pairs
        .iter()
        .map(|p| {
            json!({ "name": p.name, "value": p.value.clone().unwrap_or_default(), "enabled": p.enabled })
        })
        .collect()
}

/// Les identifiants tiennent dans deux champs : pour une clé d'API, `username`
/// est son nom et `password` sa valeur ; pour un jeton, `password` seul.
fn auth(value: &Value, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let value = value.get("auth")?;
    let get = |key: &str| {
        value
            .get("credentials")
            .and_then(|c| str_of(c, key))
            .unwrap_or_default()
    };
    let (username, password) = (get("username"), get("password"));
    match str_of(value, "type").as_deref() {
        Some("inherited") | None => None,
        Some("none") => Some(AuthConfig::None),
        Some("basic") => Some(AuthConfig::Basic { username, password }),
        Some("bearer") => Some(AuthConfig::Bearer {
            token: password,
            prefix: None,
        }),
        Some("apiKey") => Some(AuthConfig::ApiKey {
            key: username,
            value: password,
            place: if str_of(value, "target").as_deref() == Some("params") {
                ApiKeyIn::Query
            } else {
                ApiKeyIn::Header
            },
        }),
        Some(other) => Some(crate::common::other_auth(
            FORMAT, other, value, location, import,
        )),
    }
}

fn auth_json(
    auth: Option<&AuthConfig>,
    default: &str,
    location: &str,
    report: &mut Report,
) -> Value {
    let credentials = |kind: &str, target: &str, username: &str, password: &str| {
        json!({
            "type": kind,
            "target": target,
            "credentials": { "username": username, "password": password },
        })
    };
    match auth {
        None | Some(AuthConfig::Inherit) => json!({ "type": default }),
        Some(AuthConfig::None) => json!({ "type": "none" }),
        Some(AuthConfig::Basic { username, password }) => {
            credentials("basic", "headers", username, password)
        }
        Some(AuthConfig::Bearer { token, prefix }) if prefix.is_none() => {
            credentials("bearer", "headers", "", token)
        }
        Some(AuthConfig::ApiKey { key, value, place }) => {
            let target = match place {
                ApiKeyIn::Header => "headers",
                ApiKeyIn::Query => "params",
            };
            credentials("apiKey", target, key, value)
        }
        Some(other) => original_auth(FORMAT, other, location, report)
            .unwrap_or_else(|| json!({ "type": "none" })),
    }
}

fn body(value: &Value) -> Option<Body> {
    match str_of(value, "type")?.as_str() {
        "text" => {
            let text = value.get("text")?;
            Some(text_body(
                body_type_for(&str_of(text, "format").unwrap_or_default()),
                str_of(text, "value").unwrap_or_default(),
            ))
        }
        "form" => {
            let form = value.get("form")?;
            let multipart = flag(form, "isMultipart");
            let fields = list(form, "fields")
                .map(|f| {
                    let file = str_of(f, "type").as_deref() == Some("file");
                    FormField {
                        name: str_of(f, "name").unwrap_or_default(),
                        kind: multipart.then_some(if file {
                            FieldType::File
                        } else {
                            FieldType::Text
                        }),
                        value: (!file).then(|| str_of(f, "value").unwrap_or_default()),
                        src: file
                            .then(|| f.get("file").and_then(|x| text_of(x, "name")))
                            .flatten(),
                        content_type: None,
                        enabled: f.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                        extra: Map::new(),
                    }
                })
                .collect();
            Some(fields_body(
                if multipart {
                    BodyType::Form
                } else {
                    BodyType::Urlencoded
                },
                fields,
            ))
        }
        "file" => Some(file_body(
            value.get("file").and_then(|f| text_of(f, "name")),
        )),
        _ => None,
    }
}

fn body_json(body: Option<&Body>) -> Value {
    let Some(body) = body else {
        return json!({ "type": "none" });
    };
    match body.kind {
        BodyType::None => json!({ "type": "none" }),
        BodyType::Binary => {
            json!({ "type": "file", "file": { "name": body.src.clone().unwrap_or_default() } })
        }
        BodyType::Form | BodyType::Urlencoded => json!({
            "type": "form",
            "form": {
                "isMultipart": body.kind == BodyType::Form,
                "fields": body.fields.iter().map(|f| {
                    let file = f.kind == Some(FieldType::File);
                    compact(json!({
                        "enabled": f.enabled,
                        "name": f.name,
                        "type": if file { "file" } else { "text" },
                        "value": if file { None } else { Some(f.value.clone().unwrap_or_default()) },
                        "file": f.src.as_ref().map(|name| json!({ "name": name })),
                    }))
                }).collect::<Vec<_>>(),
            },
        }),
        kind => json!({
            "type": "text",
            "text": {
                "format": match kind {
                    BodyType::Json => "application/json",
                    BodyType::Xml => "application/xml",
                    _ => "text/plain",
                },
                "value": body.content.clone().unwrap_or_default(),
            },
        }),
    }
}

fn request_json(request: &Request, auth: &str, location: &str, report: &mut Report) -> Value {
    json!({
        "name": request.name,
        "url": bare_url(&request.url, &request.params),
        "method": request.method,
        "headers": pairs_json(&request.headers),
        "queryParams": pairs_json(&separate_params(&request.url, &request.params)),
        "pathParams": pairs_json(&request.path_params),
        "auth": auth_json(request.auth.as_ref(), auth, location, report),
        "body": body_json(request.body.as_ref()),
    })
}

/// `auth` : ce que veut dire une auth absente (`inherited`, `none` en brouillon).
fn node(item: &ImportItem, auth: &str, location: &str, report: &mut Report) -> Value {
    match item {
        ImportItem::Folder { .. } | ImportItem::Live(_) => Value::Null,
        ImportItem::Request { request, examples } => {
            note_request_losses(request, examples.len(), location, report);
            if request.scripts.is_some() {
                lost(report, location, "scripts");
            }
            request_json(request, auth, location, report)
        }
        ImportItem::Soap(soap) => request_json(&soap_to_request(soap), auth, location, report),
        ImportItem::Graphql(gql) => {
            if gql.scripts.is_some() {
                lost(report, location, "scripts");
            }
            json!({
                "name": gql.name,
                "url": gql.url,
                "method": if gql.transport == uf_model::collection::GraphqlTransport::Get { "GET" } else { "POST" },
                "headers": pairs_json(&gql.headers),
                "queryParams": [],
                "pathParams": [],
                "auth": auth_json(gql.auth.as_ref(), auth, location, report),
                "body": { "type": "graphql", "graphql": {
                    "query": gql.graphql.query,
                    "variables": gql.graphql.variables.clone().unwrap_or_default(),
                } },
            })
        }
    }
}

fn read_request(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> ImportItem {
    import.report.imported += 1;
    let url = str_of(value, "url").unwrap_or_default();
    let method = text_of(value, "method").unwrap_or_else(|| "GET".to_owned());
    let name = text_of(value, "name").unwrap_or_else(|| {
        let shown = url.split('?').next().unwrap_or("").trim_end_matches('/');
        format!("{method} {}", shown.rsplit('/').next().unwrap_or(shown))
    });
    let location = format!("{path}/{name}");
    let headers = pairs(value, "headers");
    let auth = auth(value, &location, import);
    let empty = json!({});
    let content = value.get("body").unwrap_or(&empty);
    let mut item = if str_of(content, "type").as_deref() == Some("graphql") {
        let gql = content.get("graphql").unwrap_or(&empty);
        let mut out = graphql_request(
            ids(),
            name,
            &method,
            url,
            str_of(gql, "query").unwrap_or_default(),
            str_of(gql, "variables"),
        );
        out.headers = headers;
        out.auth = auth;
        ImportItem::Graphql(out)
    } else {
        let mut out = request(ids(), name, &method.to_uppercase(), url);
        out.params = pairs(value, "queryParams");
        out.path_params = pairs(value, "pathParams");
        out.headers = headers;
        out.auth = auth;
        out.body = body(content);
        ImportItem::Request {
            request: out,
            examples: Vec::new(),
        }
    };
    let base = node(&item, "inherited", &location, &mut Report::default());
    let extra = match &mut item {
        ImportItem::Request { request, .. } => &mut request.extra,
        ImportItem::Graphql(gql) => &mut gql.extra,
        _ => return item,
    };
    keep_rest(extra, FORMAT, value, &base);
    item
}

fn collection(value: &Value, ids: Ids<'_>, import: &mut Import) -> (Folder, Vec<ImportItem>) {
    let name = text_of(value, "name").unwrap_or_else(|| "HTTPie".to_owned());
    let location = format!("/{name}");
    let mut out = folder(ids(), Some(name));
    out.auth = auth(value, &location, import).filter(|a| !a.is_none());
    let known = json!({ "name": "", "auth": value.get("auth"), "requests": [] });
    keep_rest(&mut out.extra, FORMAT, value, &known);
    let items = list(value, "requests")
        .map(|r| read_request(r, &location, ids, import))
        .collect();
    (out, items)
}

fn environment(value: &Value, ids: Ids<'_>, import: &mut Import) {
    let name = text_of(value, "name").unwrap_or_else(|| "Defaults".to_owned());
    // L'environnement par défaut vaut pour tout l'espace : variables de collection.
    if flag(value, "isDefault") {
        for v in list(value, "variables") {
            let name = str_of(v, "name").unwrap_or_default();
            let secret = flag(v, "isSecret");
            if secret {
                import
                    .report
                    .ignored
                    .push(Note::new(&name, "secret-value-skipped"));
            }
            let value = if secret {
                String::new()
            } else {
                str_of(v, "value").unwrap_or_default()
            };
            import.root.variables.push(kv(name, value));
        }
        return;
    }
    let variables = list(value, "variables")
        .map(|v| Variable {
            name: str_of(v, "name").unwrap_or_default(),
            value: str_of(v, "value"),
            description: None,
            secret: flag(v, "isSecret"),
            enabled: true,
            extra: Map::new(),
        })
        .collect();
    import.push_environment(
        Environment {
            format: uf_model::collection::FORMAT,
            id: ids(),
            name: name.clone(),
            color: text_of(value, "color"),
            protected: false,
            variables,
            extra: Map::new(),
        },
        &name,
    );
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let value: Value =
        serde_json::from_str(&input.text()).map_err(|e| invalid(FORMAT, e.to_string()))?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    let entry = value.get("entry").cloned().unwrap_or_default();
    let name = text_of(&entry, "name").unwrap_or_else(|| "HTTPie".to_owned());
    let mut out = Import::new(Format::Httpie, name, ids());
    match value.pointer("/meta/contentType").and_then(Value::as_str) {
        Some("collection") => {
            let (root, items) = collection(&entry, ids, &mut out);
            out.root = Folder { name: None, ..root };
            out.items = items;
        }
        Some("request") => out.items = vec![read_request(&entry, "", ids, &mut out)],
        Some("environment") => {
            // Seul, même l'environnement par défaut reste un environnement.
            let mut entry = entry;
            entry["isDefault"] = json!(false);
            environment(&entry, ids, &mut out);
        }
        _ => {
            let known = json!({ "name": "", "collections": [], "environments": [], "drafts": [] });
            keep_rest(&mut out.root.extra, FORMAT, &entry, &known);
            for env in list(&entry, "environments") {
                environment(env, ids, &mut out);
            }
            for item in list(&entry, "collections") {
                let (folder, children) = collection(item, ids, &mut out);
                out.items.push(ImportItem::Folder { folder, children });
            }
            let drafts: Vec<ImportItem> = list(&entry, "drafts")
                .map(|r| read_request(r, "", ids, &mut out))
                .collect();
            out.items.extend(drafts);
        }
    }
    Ok(out)
}

fn export_request(item: &ImportItem, auth: &str, path: &str, report: &mut Report) -> Value {
    let location = format!("{path}/{}", item.name());
    let mut out = node(item, auth, &location, report);
    let extra = match item {
        ImportItem::Live(_) => return out,
        ImportItem::Request { request, .. } => &request.extra,
        ImportItem::Graphql(gql) => &gql.extra,
        ImportItem::Soap(soap) => &soap.extra,
        ImportItem::Folder { folder, .. } => &folder.extra,
    };
    give_back(extra, FORMAT, &mut out);
    out
}

/// Un dossier devient une collection ; ses sous-dossiers, d'autres collections
/// nommées `Parent / Enfant`. `inherited` : l'auth la plus proche au-dessus.
fn export_folder(
    folder: &Folder,
    children: &[ImportItem],
    name: &str,
    inherited: Option<&AuthConfig>,
    out: &mut Vec<Value>,
    report: &mut Report,
) {
    let location = format!("/{name}");
    note_folder_losses(folder, &location, report);
    let auth = folder
        .auth
        .as_ref()
        .filter(|a| !a.is_inherit())
        .or(inherited);
    let mut collection = json!({
        "name": name,
        "auth": auth_json(auth, "none", &location, report),
        "requests": children.iter()
            .filter(|c| !matches!(c, ImportItem::Folder { .. }))
            .map(|c| export_request(c, "inherited", &location, report))
            .collect::<Vec<_>>(),
    });
    give_back(&folder.extra, FORMAT, &mut collection);
    let own = collection["requests"]
        .as_array()
        .is_some_and(|r| !r.is_empty());
    let nested = children
        .iter()
        .any(|c| matches!(c, ImportItem::Folder { .. }));
    if own || !nested {
        out.push(collection);
    }
    for child in children {
        if let ImportItem::Folder { folder, children } = child {
            let name = format!("{name} / {}", child.name());
            export_folder(folder, children, &name, auth, out, report);
        }
    }
}

pub fn export(import: &Import) -> Export {
    let mut report = Report::default();
    let has_folders = import
        .items
        .iter()
        .any(|i| matches!(i, ImportItem::Folder { .. }));
    let root = &import.root;
    let single = !has_folders && import.environments.is_empty() && root.variables.is_empty();
    let (kind, entry) = if single {
        let mut out = Vec::new();
        export_folder(
            root,
            &import.items,
            &import.name,
            None,
            &mut out,
            &mut report,
        );
        ("collection", out.pop().unwrap_or_default())
    } else {
        if !root.headers.is_empty() || root.scripts.is_some() {
            lost(&mut report, "", "folder");
        }
        let mut collections = Vec::new();
        for item in &import.items {
            if let ImportItem::Folder { folder, children } = item {
                export_folder(
                    folder,
                    children,
                    item.name(),
                    root.auth.as_ref(),
                    &mut collections,
                    &mut report,
                );
            }
        }
        let loose: Vec<Value> = import
            .items
            .iter()
            .filter(|i| !matches!(i, ImportItem::Folder { .. }))
            .map(|i| export_request(i, "none", "", &mut report))
            .collect();
        let variable = |name: &str, value: &Option<String>, secret: bool| {
            json!({
                "name": name,
                "value": if secret { String::new() } else { value.clone().unwrap_or_default() },
                "isSecret": secret,
            })
        };
        let mut environments = vec![json!({
            "name": "Defaults",
            "isDefault": true,
            "isLocalOnly": false,
            "variables": root.variables.iter().filter(|v| v.enabled)
                .map(|v| variable(&v.name, &v.value, false)).collect::<Vec<_>>(),
        })];
        environments.extend(import.environments.iter().map(|env| {
            const COLORS: &[&str] = &[
                "gray", "green", "pink", "blue", "red", "orange", "purple", "aqua", "yellow",
            ];
            compact(json!({
                "name": env.name,
                "color": env.color.as_deref().filter(|c| COLORS.contains(c)),
                "isDefault": false,
                "isLocalOnly": false,
                "variables": env.variables.iter().filter(|v| v.enabled)
                    .map(|v| variable(&v.name, &v.value, v.secret)).collect::<Vec<_>>(),
            }))
        }));
        let mut workspace = json!({
            "name": import.name,
            "collections": collections,
            "environments": environments,
            "drafts": loose,
        });
        give_back(&root.extra, FORMAT, &mut workspace);
        ("workspace", workspace)
    };
    let out = json!({
        "meta": {
            "format": "httpie",
            "version": "1.0.0",
            "contentType": kind,
            "schema": "https://schema.httpie.io/1.0.0.json",
            "source": "u-fetch",
        },
        "entry": entry,
    });
    let name = uf_model::slug::slugify(&import.name);
    Export {
        files: vec![(
            format!("{name}.httpie.json"),
            serde_json::to_string_pretty(&out).unwrap_or_default(),
        )],
        report,
    }
}
