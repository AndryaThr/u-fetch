//! Yaak (plan 41), import seul : export JSON d'espaces de travail (requêtes HTTP,
//! GraphQL, WebSocket et gRPC, dossiers, environnements). Seul le premier espace
//! est importé.

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, FieldType, FormField, KeyValue, Variable,
};
use uf_model::node::Map;

use crate::common::{
    AuthRule, compact, fields_body, file_body, flag, full_url, graphql_request, kept, list,
    map_strings, other_auth, read_auth, replace_tags, rule, scalar_text, str_of, text_of,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, body_type_for, folder, invalid, kv, request,
    text_body,
};
use crate::live::{self, Protocol};

const FORMAT: &str = "yaak";

const AUTHS: &[AuthRule] = &[
    rule(
        "basic",
        "basic",
        &[("username", "username", &[]), ("password", "password", &[])],
    ),
    rule(
        "bearer",
        "bearer",
        &[
            ("token", "token", &[]),
            ("prefix", "prefix", &[("Bearer", "")]),
        ],
    ),
    rule(
        "apikey",
        "apikey",
        &[
            ("key", "key", &[]),
            ("value", "value", &[]),
            ("location", "in", &[]),
        ],
    ),
    rule(
        "oauth2",
        "oauth2",
        &[
            ("grantType", "grant", &[]),
            ("authorizationUrl", "authUrl", &[]),
            ("accessTokenUrl", "tokenUrl", &[]),
            ("clientId", "clientId", &[]),
            ("clientSecret", "clientSecret", &[]),
            ("scope", "scope", &[]),
            ("username", "username", &[]),
            ("password", "password", &[]),
            ("redirectUri", "redirectUri", &[]),
        ],
    ),
];

pub fn detect(value: &Value) -> bool {
    value.get("yaakSchema").is_some() && value.get("resources").is_some_and(Value::is_object)
}

/// `${[ nom ]}` → `{{nom}}` ; un appel de fonction reste tel quel.
fn template(text: &str) -> String {
    replace_tags(text, "${[", "]}", &|inner| {
        let name = inner.trim();
        let plain = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
        match name {
            "uuid.v4()" => Some("{{$guid}}".to_owned()),
            _ => plain.then(|| format!("{{{{{name}}}}}")),
        }
    })
}

fn pair(value: &Value) -> KeyValue {
    KeyValue {
        enabled: value.get("enabled").and_then(Value::as_bool) != Some(false),
        ..kv(
            str_of(value, "name").unwrap_or_default(),
            value.get("value").map(scalar_text).unwrap_or_default(),
        )
    }
}

/// Lignes nommées : l'éditeur de Yaak garde une ligne vide à la fin.
fn pairs(value: &Value, key: &str) -> Vec<KeyValue> {
    list(value, key)
        .map(pair)
        .filter(|p| !p.name.is_empty())
        .collect()
}

fn auth(value: &Value, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let kind = text_of(value, "authenticationType")?;
    if kind == "none" {
        return Some(AuthConfig::None);
    }
    let settings = value.get("authentication").cloned().unwrap_or_default();
    read_auth(AUTHS, &kind, &settings)
        .or_else(|| Some(other_auth(FORMAT, &kind, &settings, location, import)))
}

fn body(value: &Value) -> Option<Body> {
    let kind = text_of(value, "bodyType")?;
    let content = value.get("body").cloned().unwrap_or_default();
    let field = |form: bool| {
        move |f: &Value| {
            let pair = pair(f);
            let file = text_of(f, "file");
            FormField {
                name: pair.name,
                kind: form.then_some(if file.is_some() {
                    FieldType::File
                } else {
                    FieldType::Text
                }),
                value: if file.is_some() { None } else { pair.value },
                src: file,
                content_type: text_of(f, "contentType"),
                enabled: pair.enabled,
                extra: Map::new(),
            }
        }
    };
    Some(match kind.as_str() {
        "binary" => file_body(text_of(&content, "filePath")),
        "application/x-www-form-urlencoded" => fields_body(
            BodyType::Urlencoded,
            list(&content, "form").map(field(false)).collect(),
        ),
        "multipart/form-data" => fields_body(
            BodyType::Form,
            list(&content, "form").map(field(true)).collect(),
        ),
        mime => text_body(
            body_type_for(mime),
            str_of(&content, "text").unwrap_or_default(),
        ),
    })
}

fn read_http(value: &Value, location: &str, ids: Ids<'_>, import: &mut Import) -> ImportItem {
    import.report.imported += 1;
    let name = text_of(value, "name")
        .or_else(|| text_of(value, "url"))
        .unwrap_or_else(|| "Untitled".to_owned());
    let method = text_of(value, "method").unwrap_or_else(|| "GET".to_owned());
    let url = str_of(value, "url").unwrap_or_default();
    let auth = auth(value, location, import);
    let docs = text_of(value, "description");
    if text_of(value, "bodyType").as_deref() == Some("graphql") {
        let content = value.get("body").cloned().unwrap_or_default();
        let mut out = graphql_request(
            ids(),
            name,
            &method,
            url,
            str_of(&content, "query").unwrap_or_default(),
            text_of(&content, "variables"),
        );
        out.headers = pairs(value, "headers");
        out.auth = auth;
        out.docs = docs;
        return ImportItem::Graphql(out);
    }
    let mut out = request(ids(), name, &method.to_uppercase(), url);
    // Un paramètre nommé `:id` remplit le chemin.
    let (path, query): (Vec<KeyValue>, Vec<KeyValue>) = pairs(value, "urlParameters")
        .into_iter()
        .partition(|p| p.name.starts_with(':'));
    out.path_params = path
        .into_iter()
        .map(|p| KeyValue {
            name: p.name.trim_start_matches(':').to_owned(),
            ..p
        })
        .collect();
    out.params = query;
    out.url = full_url(&out.url, &out.params);
    out.headers = pairs(value, "headers");
    out.auth = auth;
    out.body = body(value);
    out.docs = docs;
    ImportItem::Request {
        request: out,
        examples: Vec::new(),
    }
}

fn read_live(
    protocol: Protocol,
    value: &Value,
    location: &str,
    ids: Ids<'_>,
    import: &mut Import,
) -> Option<ImportItem> {
    let auth = auth(value, location, import);
    let message = text_of(value, "message");
    let mut fields = json!({
        "url": str_of(value, "url").unwrap_or_default(),
        "auth": live::auth(auth.as_ref()),
        "docs": text_of(value, "description"),
    });
    if protocol == Protocol::Grpc {
        fields["service"] = json!(str_of(value, "service").unwrap_or_default());
        fields["method"] = json!(str_of(value, "method").unwrap_or_default());
        fields["metadata"] = live::rows(&pairs(value, "metadata"));
        fields["message"] = json!(message);
    } else {
        fields["headers"] = live::rows(&pairs(value, "headers"));
        fields["params"] = live::rows(&pairs(value, "urlParameters"));
        fields["messages"] = message
            .iter()
            .map(|text| live::message("message-1", text))
            .collect();
    }
    let name = text_of(value, "name").unwrap_or_else(|| "Untitled".to_owned());
    live::item(protocol, &name, location, compact(fields), ids, import)
}

fn sort(value: &Value) -> f64 {
    value
        .get("sortPriority")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

/// Éléments de `parent` (dossier, ou racine), dossiers et requêtes mêlés comme
/// dans Yaak. `depth` borne un cycle entre dossiers.
fn build(
    resources: &Value,
    workspace: &str,
    parent: Option<&str>,
    path: &str,
    depth: usize,
    ids: Ids<'_>,
    import: &mut Import,
) -> Vec<ImportItem> {
    const MAX_DEPTH: usize = 64;
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    let kinds = [
        "folders",
        "httpRequests",
        "websocketRequests",
        "grpcRequests",
    ];
    let mut found: Vec<(&str, &Value)> = kinds
        .into_iter()
        .flat_map(|kind| list(resources, kind).map(move |value| (kind, value)))
        .filter(|(_, v)| str_of(v, "workspaceId").as_deref() == Some(workspace))
        .filter(|(_, v)| text_of(v, "folderId").as_deref() == parent)
        .collect();
    found.sort_by(|a, b| sort(a.1).total_cmp(&sort(b.1)));
    let mut out = Vec::new();
    for (kind, value) in found {
        let name = text_of(value, "name").unwrap_or_else(|| "Untitled".to_owned());
        let location = format!("{path}/{name}");
        match kind {
            "folders" => {
                let mut f = folder(ids(), Some(name));
                f.docs = text_of(value, "description");
                f.headers = pairs(value, "headers");
                f.auth = auth(value, &location, import);
                let id = str_of(value, "id").unwrap_or_default();
                let children = build(
                    resources,
                    workspace,
                    Some(&id),
                    &location,
                    depth + 1,
                    ids,
                    import,
                );
                out.push(ImportItem::Folder {
                    folder: f,
                    children,
                });
            }
            "httpRequests" => out.push(read_http(value, &location, ids, import)),
            "websocketRequests" => {
                out.extend(read_live(Protocol::Ws, value, &location, ids, import));
            }
            _ => out.extend(read_live(Protocol::Grpc, value, &location, ids, import)),
        }
    }
    out
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let mut value: Value =
        serde_json::from_str(&input.text()).map_err(|e| invalid(FORMAT, e.to_string()))?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    map_strings(&mut value, &["name", "description"], &template);
    let resources = &value["resources"];
    let mut workspaces = list(resources, "workspaces");
    let empty = json!({});
    let workspace = workspaces.next().unwrap_or(&empty);
    let id = str_of(workspace, "id").unwrap_or_default();
    let name = text_of(workspace, "name").unwrap_or_else(|| "Yaak".to_owned());
    let mut out = Import::new(Format::Yaak, name, ids());
    for other in workspaces {
        let name = text_of(other, "name").unwrap_or_default();
        out.report
            .ignored
            .push(Note::new(name, "item-unsupported").arg("type", "workspace"));
    }
    out.root.docs = text_of(workspace, "description");
    out.root.headers = pairs(workspace, "headers");
    out.root.auth = auth(workspace, "", &mut out);
    for environment in list(resources, "environments") {
        if str_of(environment, "workspaceId").as_deref() != Some(&id) {
            continue;
        }
        let name = text_of(environment, "name").unwrap_or_else(|| "Environment".to_owned());
        let variables = pairs(environment, "variables");
        let base = flag(environment, "base")
            || text_of(environment, "parentModel").as_deref() == Some("workspace");
        if text_of(environment, "parentModel").as_deref() == Some("folder") {
            // Variables d'un dossier : Yaak les range dans un environnement à part.
            kept(&mut out, &name, "environment");
        } else if base {
            out.root.variables.extend(variables);
        } else {
            let environment = Environment {
                format: uf_model::collection::FORMAT,
                id: ids(),
                name: name.clone(),
                color: text_of(environment, "color"),
                protected: false,
                variables: variables
                    .into_iter()
                    .map(|v| Variable {
                        name: v.name,
                        value: v.value,
                        description: None,
                        secret: false,
                        enabled: v.enabled,
                        extra: Map::new(),
                    })
                    .collect(),
                extra: Map::new(),
            };
            out.push_environment(environment, &name);
        }
    }
    out.items = build(resources, &id, None, "", 0, ids, &mut out);
    if value["resources"].to_string().contains("${[") {
        out.report.approximations.push(Note::new("", "yaak-tag"));
    }
    Ok(out)
}
