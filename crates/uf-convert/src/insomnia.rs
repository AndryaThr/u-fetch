//! Insomnia v4 (JSON ou YAML) → IR (plan 22). `{{ _.var }}` devient `{{var}}` ;
//! les balises `{% … %}` restent telles quelles, signalées dans le rapport.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, FieldType, FormField, GraphqlBody, GraphqlRequest,
    GraphqlTransport, KeyValue, Scripts, Variable,
};
use uf_model::node::Map;

use crate::common::{
    AuthRule, compact, leftover, list, other_auth, read_auth, rule, settings, str_of,
};
use crate::insomnia_v5;
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, Report, body_type_for, folder, kv, put_ext,
    request, text_body,
};
use crate::live::{self, Protocol};

const FORMAT: &str = "insomnia";

pub fn detect(value: &Value) -> bool {
    value.get("__export_format").is_some() && value.get("resources").is_some_and(Value::is_array)
}

/// Scripts d'Insomnia 8+ (`preRequestScript`, `afterResponseScript`), dialecte `insomnia`.
fn scripts(resource: &Value) -> Option<Scripts> {
    let read = |key| str_of(resource, key).filter(|s| !s.trim().is_empty());
    let pre_request = read("preRequestScript");
    let post_response = read("afterResponseScript");
    (pre_request.is_some() || post_response.is_some()).then(|| Scripts {
        pre_request,
        post_response,
        dialect: Some("insomnia".into()),
        extra: Map::new(),
    })
}

/// `{{ _.var }}` / `{{_['var']}}` → `{{var}}` ; signale les balises `{% %}`.
pub(crate) fn template(text: &str, location: &str, import: &mut Import) -> String {
    // `{% faker 'randomCity' %}` et nos variables dynamiques portent le même nom.
    let text = &crate::common::replace_tags(text, "{%", "%}", &|inner| {
        let name = inner.trim().strip_prefix("faker")?.trim();
        let name = name.trim_matches(['\'', '"']);
        (!name.is_empty() && name.chars().all(char::is_alphanumeric))
            .then(|| format!("{{{{${name}}}}}"))
    });
    if text.contains("{%") {
        import
            .report
            .approximations
            .push(Note::new(location, "insomnia-tag"));
    }
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = rest[start + 2..start + end].trim();
        let name = inner
            .strip_prefix("_.")
            .map(str::to_owned)
            .or_else(|| {
                inner
                    .strip_prefix("_['")
                    .and_then(|s| s.strip_suffix("']"))
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| inner.to_owned());
        out.push_str("{{");
        out.push_str(&name);
        out.push_str("}}");
        rest = &rest[start + end + 2..];
    }
    out.push_str(rest);
    out
}

fn disabled(value: &Value) -> bool {
    value
        .get("disabled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(crate) fn pairs(values: Option<&Value>, location: &str, import: &mut Import) -> Vec<KeyValue> {
    values
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| KeyValue {
            name: str_of(v, "name").unwrap_or_default(),
            value: str_of(v, "value").map(|t| template(&t, location, import)),
            enabled: !disabled(v),
            description: str_of(v, "description").filter(|d| !d.is_empty()),
            extra: Map::new(),
        })
        .collect()
}

pub(crate) const AUTHS: &[AuthRule] = &[
    rule(
        "basic",
        "basic",
        &[("username", "username", &[]), ("password", "password", &[])],
    ),
    rule(
        "digest",
        "digest",
        &[("username", "username", &[]), ("password", "password", &[])],
    ),
    rule(
        "bearer",
        "bearer",
        &[("token", "token", &[]), ("prefix", "prefix", &[])],
    ),
    rule(
        "apikey",
        "apikey",
        &[
            ("key", "key", &[]),
            ("value", "value", &[]),
            (
                "addTo",
                "in",
                &[("queryParams", "query"), ("header", "header")],
            ),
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
            ("redirectUrl", "redirectUri", &[]),
            ("usePkce", "pkce", &[]),
            ("audience", "audience", &[]),
        ],
    ),
    rule(
        "oauth1",
        "oauth1",
        &[
            ("consumerKey", "consumerKey", &[]),
            ("consumerSecret", "consumerSecret", &[]),
            ("tokenKey", "token", &[]),
            ("tokenSecret", "tokenSecret", &[]),
            ("signatureMethod", "signatureMethod", &[]),
            ("realm", "realm", &[]),
            ("privateKey", "privateKey", &[]),
        ],
    ),
    rule(
        "iam",
        "awsv4",
        &[
            ("accessKeyId", "accessKey", &[]),
            ("secretAccessKey", "secretKey", &[]),
            ("sessionToken", "sessionToken", &[]),
            ("region", "region", &[]),
            ("service", "service", &[]),
        ],
    ),
    rule(
        "ntlm",
        "ntlm",
        &[("username", "username", &[]), ("password", "password", &[])],
    ),
    rule(
        "hawk",
        "hawk",
        &[
            ("id", "id", &[]),
            ("key", "key", &[]),
            ("algorithm", "algorithm", &[]),
            ("ext", "ext", &[]),
        ],
    ),
    rule(
        "asap",
        "asap",
        &[
            ("issuer", "issuer", &[]),
            ("audience", "audience", &[]),
            ("keyId", "keyId", &[]),
            ("privateKey", "privateKey", &[]),
        ],
    ),
];

fn auth(value: &Value, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let kind = value.get("type").and_then(Value::as_str)?;
    if disabled(value) || kind == "none" {
        return Some(AuthConfig::None);
    }
    let mut rendered = value.clone();
    if let Value::Object(map) = &mut rendered {
        for text in map.values_mut() {
            if let Value::String(text) = text {
                *text = template(text, location, import);
            }
        }
    }
    read_auth(AUTHS, kind, &rendered)
        .or_else(|| Some(other_auth(FORMAT, kind, value, location, import)))
}

/// Body d'une requête (ou d'un exemple), hors GraphQL.
pub(crate) fn body(body: &Value, location: &str, import: &mut Import) -> Option<Body> {
    let mime = str_of(body, "mimeType").unwrap_or_default();
    if let Some(Value::Array(params)) = body.get("params") {
        let form = mime.starts_with("multipart/");
        Some(Body {
            kind: if form {
                BodyType::Form
            } else {
                BodyType::Urlencoded
            },
            content: None,
            src: None,
            fields: params
                .iter()
                .map(|p| {
                    let file = str_of(p, "type").as_deref() == Some("file");
                    FormField {
                        name: str_of(p, "name").unwrap_or_default(),
                        kind: form.then_some(if file {
                            FieldType::File
                        } else {
                            FieldType::Text
                        }),
                        value: (!file).then(|| {
                            template(&str_of(p, "value").unwrap_or_default(), location, import)
                        }),
                        src: if file { str_of(p, "fileName") } else { None },
                        content_type: None,
                        enabled: !disabled(p),
                        extra: Map::new(),
                    }
                })
                .collect(),
            extra: Map::new(),
        })
    } else if let Some(file) = str_of(body, "fileName") {
        Some(Body {
            kind: BodyType::Binary,
            content: None,
            src: Some(file),
            fields: Vec::new(),
            extra: Map::new(),
        })
    } else {
        str_of(body, "text")
            .map(|t| text_body(body_type_for(&mime), template(&t, location, import)))
    }
}

fn sort_key(value: &Value) -> f64 {
    value
        .get("metaSortKey")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

/// Garde ce que l'IR ne dit pas du dernier élément : le reste du nœud v5, ou
/// l'identifiant v4 ; reconnaît ensuite une requête SOAP.
fn finish(out: &mut Vec<ImportItem>, resource: &Value) {
    let Some(mut item) = out.pop() else { return };
    let rest = match resource.get(insomnia_v5::SOURCE) {
        Some(source) => leftover(
            source,
            &insomnia_v5::node(&item, 0, "", &mut Report::default()),
        ),
        None => json!({ "_id": resource.get("_id") }),
    };
    let extra = match &mut item {
        ImportItem::Folder { folder, .. } => &mut folder.extra,
        ImportItem::Request { request, .. } => &mut request.extra,
        ImportItem::Graphql(gql) => &mut gql.extra,
        ImportItem::Soap(soap) => &mut soap.extra,
        ImportItem::Live(_) => {
            out.push(item);
            return;
        }
    };
    put_ext(extra, FORMAT, rest);
    out.push(item);
}

/// Fichier `.proto` d'un `proto_file`, dans la collection.
fn proto_path(name: &str) -> String {
    let stem = name.trim_end_matches(".proto");
    format!("protos/{}.proto", uf_model::slug::slugify(stem))
}

/// WebSocket, Socket.IO et gRPC ; les messages enregistrés sont des ressources
/// enfants dans la v4, et absents de la v5.
#[allow(clippy::too_many_arguments)]
fn live_request(
    kind: &str,
    resource: &Value,
    name: &str,
    location: &str,
    tree: &Tree<'_>,
    ids: Ids<'_>,
    import: &mut Import,
    out: &mut Vec<ImportItem>,
) {
    let id = str_of(resource, "_id").unwrap_or_default();
    let url = str_of(resource, "url").unwrap_or_default();
    let url = template(&url, location, import);
    let headers = pairs(resource.get("headers"), location, import);
    let params = pairs(resource.get("parameters"), location, import);
    let auth = resource
        .get("authentication")
        .and_then(|a| auth(a, location, import));
    let payloads: Vec<&Value> = tree.children.get(&id).cloned().unwrap_or_default();
    let mut fields = json!({
        "url": url,
        "params": live::rows(&params),
        "headers": live::rows(&headers),
        "auth": live::auth(auth.as_ref()),
        "docs": str_of(resource, "description").filter(|d| !d.is_empty()),
    });
    let protocol = match kind {
        "websocket_request" => {
            fields["messages"] = payloads
                .iter()
                .map(|p| {
                    let text = str_of(p, "value").unwrap_or_default();
                    live::message(
                        &str_of(p, "name").unwrap_or_default(),
                        &template(&text, location, import),
                    )
                })
                .collect();
            Protocol::Ws
        }
        "socketio_request" => {
            let listen: Vec<String> = list(resource, "eventListeners")
                .filter_map(|e| str_of(e, "eventName"))
                .collect();
            fields["socketio"] = compact(json!({
                "path": resource.pointer("/settings/path").and_then(Value::as_str)
                    .or_else(|| resource.get("settingPath").and_then(Value::as_str))
                    .filter(|p| !p.is_empty()),
                "listen": listen,
            }));
            fields["emits"] = payloads
                .iter()
                .map(|p| {
                    let args: Vec<Value> = list(p, "args")
                        .map(|a| {
                            let text = str_of(a, "value").unwrap_or_default();
                            let text = template(&text, location, import);
                            serde_json::from_str(&text).unwrap_or(Value::String(text))
                        })
                        .collect();
                    json!({
                        "name": str_of(p, "name").unwrap_or_default(),
                        "event": str_of(p, "eventName").unwrap_or_else(|| "message".to_owned()),
                        "args": args,
                        "ack": p.get("ack").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect();
            Protocol::Sio
        }
        _ => {
            let (service, method) =
                live::grpc_method(&str_of(resource, "protoMethodName").unwrap_or_default());
            let metadata = pairs(resource.get("metadata"), location, import);
            let body = resource.pointer("/body/text").and_then(Value::as_str);
            let proto = str_of(resource, "protoFileId").filter(|p| !p.is_empty());
            let proto = proto.and_then(|p| tree.protos.get(&p));
            fields = json!({
                "url": fields["url"],
                "auth": fields["auth"],
                "docs": fields["docs"],
                "service": service,
                "method": method,
                "metadata": live::rows(&metadata),
                "proto": proto,
                "message": body.map(|b| template(b, location, import)),
            });
            Protocol::Grpc
        }
    };
    out.extend(live::item(protocol, name, location, fields, ids, import));
}

struct Tree<'a> {
    /// Chemin dans la collection de chaque `proto_file`, par identifiant.
    protos: BTreeMap<String, String>,
    children: BTreeMap<String, Vec<&'a Value>>,
}

fn build(parent: &str, tree: &Tree<'_>, ids: Ids<'_>, import: &mut Import) -> Vec<ImportItem> {
    let Some(children) = tree.children.get(parent) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for resource in children {
        let id = str_of(resource, "_id").unwrap_or_default();
        let name = str_of(resource, "name").unwrap_or_else(|| "Untitled".to_owned());
        let location = format!("{id} ({name})");
        match resource.get("_type").and_then(Value::as_str) {
            Some("request_group") => {
                let mut f = folder(ids(), Some(name));
                f.docs = str_of(resource, "description").filter(|d| !d.is_empty());
                f.headers = pairs(resource.get("headers"), &location, import);
                if let Some(a) = resource.get("authentication") {
                    f.auth = auth(a, &location, import);
                }
                f.scripts = scripts(resource);
                f.variables = insomnia_v5::flat_variables(resource.get("environment"))
                    .into_iter()
                    .map(|(name, value)| kv(name, template(&value, &location, import)))
                    .collect();
                let children = build(&id, tree, ids, import);
                out.push(ImportItem::Folder {
                    folder: f,
                    children,
                });
                finish(&mut out, resource);
            }
            Some("request") => {
                import.report.imported += 1;
                let method = str_of(resource, "method").unwrap_or_else(|| "GET".to_owned());
                let url = template(
                    &str_of(resource, "url").unwrap_or_default(),
                    &location,
                    import,
                );
                let headers = pairs(resource.get("headers"), &location, import);
                let auth_config = resource
                    .get("authentication")
                    .and_then(|a| auth(a, &location, import));
                let docs = str_of(resource, "description").filter(|d| !d.is_empty());
                let body = resource.get("body").cloned().unwrap_or_default();
                let mime = str_of(&body, "mimeType").unwrap_or_default();
                if mime == "application/graphql" {
                    let parsed: Value = str_of(&body, "text")
                        .and_then(|t| serde_json::from_str(&t).ok())
                        .unwrap_or_default();
                    out.push(ImportItem::Graphql(GraphqlRequest {
                        format: uf_model::collection::FORMAT,
                        id: ids(),
                        name,
                        order: None,
                        url,
                        schema: None,
                        transport: if method.eq_ignore_ascii_case("GET") {
                            GraphqlTransport::Get
                        } else {
                            GraphqlTransport::Post
                        },
                        operation_name: str_of(&parsed, "operationName"),
                        graphql: GraphqlBody {
                            query: str_of(&parsed, "query").unwrap_or_default(),
                            variables: parsed
                                .get("variables")
                                .filter(|v| !v.is_null())
                                .and_then(|v| serde_json::to_string_pretty(v).ok()),
                            extra: Map::new(),
                        },
                        headers: headers
                            .into_iter()
                            .filter(|h| !h.name.eq_ignore_ascii_case("content-type"))
                            .collect(),
                        auth: auth_config,
                        scripts: scripts(resource),
                        settings: None,
                        expect: None,
                        docs,
                        extra: Map::new(),
                    }));
                    finish(&mut out, resource);
                    continue;
                }
                let mut req = request(ids(), name, &method.to_uppercase(), url);
                req.params = pairs(resource.get("parameters"), &location, import);
                req.headers = headers;
                req.auth = auth_config;
                req.docs = docs;
                req.scripts = scripts(resource);
                req.body = self::body(&body, &location, import);
                req.path_params = pairs(resource.get("pathParameters"), &location, import);
                if resource.pointer("/settings/followRedirects") == Some(&json!("off"))
                    || str_of(resource, "settingFollowRedirects").as_deref() == Some("off")
                {
                    req.settings = settings(&[("followRedirects", Some("false".to_owned()))]);
                }
                let examples = list(resource, "examples")
                    .map(|e| insomnia_v5::read_example(e, ids, &location, import))
                    .collect();
                out.push(ImportItem::Request {
                    request: req,
                    examples,
                });
                finish(&mut out, resource);
            }
            Some(kind @ ("websocket_request" | "socketio_request" | "grpc_request")) => {
                live_request(
                    kind, resource, &name, &location, tree, ids, import, &mut out,
                );
            }
            // Le fichier `.proto` est rangé avec la collection.
            Some("proto_file") => {
                let text = str_of(resource, "protoText").unwrap_or_default();
                let path = proto_path(&name);
                import.files.push((path, text.into_bytes()));
            }
            Some(other) => import
                .report
                .ignored
                .push(Note::new(&location, "insomnia-resource").arg("type", other.to_owned())),
            None => {}
        }
    }
    out
}

fn variables(data: Option<&Value>, location: &str, import: &mut Import) -> Vec<Variable> {
    insomnia_v5::flat_variables(data)
        .into_iter()
        .map(|(name, value)| Variable {
            name,
            value: Some(template(&value, location, import)),
            description: None,
            secret: false,
            enabled: true,
            extra: Map::new(),
        })
        .collect()
}

/// Importe un export Insomnia v4 (premier espace de travail).
pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let value = crate::openapi::parse_document(&input.text())?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    Ok(import_resources(&value, Format::Insomnia, ids))
}

/// Ressources v4, ou v5 ramenées à la v4.
pub(crate) fn import_resources(value: &Value, format: Format, ids: Ids<'_>) -> Import {
    let resources: Vec<&Value> = value
        .get("resources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let workspace = resources
        .iter()
        .find(|r| r.get("_type").and_then(Value::as_str) == Some("workspace"));
    let workspace_id = workspace.and_then(|w| str_of(w, "_id")).unwrap_or_default();
    let name = workspace
        .and_then(|w| str_of(w, "name"))
        .unwrap_or_else(|| "Insomnia".to_owned());
    let mut out = Import::new(format, name, ids());
    out.root.docs = workspace
        .and_then(|w| str_of(w, "description"))
        .filter(|d| !d.is_empty());
    if let Some(workspace) = workspace {
        out.root.headers = pairs(workspace.get("headers"), "", &mut out);
        out.root.auth = workspace
            .get("authentication")
            .and_then(|a| auth(a, "", &mut out));
        out.root.scripts = scripts(workspace);
        if let Some(source) = workspace.get(insomnia_v5::SOURCE) {
            let base = insomnia_v5::root_json(&out.root, &out.name, &mut Report::default());
            put_ext(&mut out.root.extra, FORMAT, leftover(source, &base));
        }
    }
    let mut tree = Tree {
        protos: resources
            .iter()
            .filter(|r| r.get("_type").and_then(Value::as_str) == Some("proto_file"))
            .filter_map(|r| Some((str_of(r, "_id")?, proto_path(&str_of(r, "name")?))))
            .collect(),
        children: BTreeMap::new(),
    };
    for resource in &resources {
        if let Some(parent) = str_of(resource, "parentId") {
            tree.children.entry(parent).or_default().push(resource);
        }
    }
    for children in tree.children.values_mut() {
        children.sort_by(|a, b| sort_key(a).total_cmp(&sort_key(b)));
    }
    // Environnement de base → variables de collection ; sous-environnements → environnements.
    let base = resources.iter().find(|r| {
        r.get("_type").and_then(Value::as_str) == Some("environment")
            && str_of(r, "parentId").as_deref() == Some(workspace_id.as_str())
    });
    if let Some(base) = base {
        let base_id = str_of(base, "_id").unwrap_or_default();
        out.root.variables = variables(base.get("data"), &base_id, &mut out)
            .into_iter()
            .map(|v| KeyValue {
                name: v.name,
                value: v.value,
                enabled: true,
                description: None,
                extra: Map::new(),
            })
            .collect();
        for env in tree.children.get(&base_id).cloned().unwrap_or_default() {
            if env.get("_type").and_then(Value::as_str) != Some("environment") {
                continue;
            }
            let env_name = str_of(env, "name").unwrap_or_else(|| "Environment".to_owned());
            let vars = variables(env.get("data"), &env_name, &mut out);
            out.push_environment(
                Environment {
                    format: uf_model::collection::FORMAT,
                    id: ids(),
                    name: env_name.clone(),
                    color: str_of(env, "color"),
                    protected: false,
                    variables: vars,
                    extra: Map::new(),
                },
                &env_name,
            );
        }
    }
    if resources
        .iter()
        .any(|r| r.get("_type").and_then(Value::as_str) == Some("cookie_jar"))
    {
        out.report
            .ignored
            .push(Note::new("cookie_jar", "insomnia-cookies"));
    }
    // Les environnements ne sont pas des éléments de l'arbre.
    for children in tree.children.values_mut() {
        children.retain(|r| {
            !matches!(
                r.get("_type").and_then(Value::as_str),
                Some("environment" | "cookie_jar" | "api_spec")
            )
        });
    }
    out.items = build(&workspace_id, &tree, ids, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = r#"{
      "_type": "export", "__export_format": 4,
      "resources": [
        { "_id": "wrk_1", "_type": "workspace", "name": "Shop" },
        { "_id": "env_base", "_type": "environment", "parentId": "wrk_1", "name": "Base", "data": { "base": "http://x.test" } },
        { "_id": "env_prod", "_type": "environment", "parentId": "env_base", "name": "Prod", "data": { "base": "https://prod.test", "token": "abc" } },
        { "_id": "fld_1", "_type": "request_group", "parentId": "wrk_1", "name": "Users", "metaSortKey": 2 },
        { "_id": "req_2", "_type": "request", "parentId": "fld_1", "name": "List", "method": "GET",
          "url": "{{ _.base }}/users", "parameters": [ { "name": "page", "value": "1" } ], "headers": [],
          "authentication": { "type": "bearer", "token": "{{ _.token }}" }, "metaSortKey": 1 },
        { "_id": "req_1", "_type": "request", "parentId": "wrk_1", "name": "Login", "method": "POST",
          "url": "{{ _.base }}/login", "body": { "mimeType": "application/json", "text": "{\"t\": \"{% uuid 'v4' %}\"}" },
          "headers": [ { "name": "Content-Type", "value": "application/json" } ], "metaSortKey": 1 },
        { "_id": "req_3", "_type": "request", "parentId": "wrk_1", "name": "Gql", "method": "POST", "url": "{{ _.base }}/graphql",
          "body": { "mimeType": "application/graphql", "text": "{\"query\":\"{ ping }\"}" }, "metaSortKey": 3 },
        { "_id": "jar_1", "_type": "cookie_jar", "parentId": "wrk_1", "cookies": [] }
      ]
    }"#;

    #[test]
    fn imports_workspace_tree_environments_and_templates() {
        let mut n = 0;
        let mut ids = || {
            n += 1;
            format!("id{n}")
        };
        let out = import(&Input::new("i.json", EXPORT), &mut ids).unwrap();
        assert_eq!(out.name, "Shop");
        assert_eq!(out.root.variables[0].name, "base");
        assert_eq!(out.environments[0].name, "Prod");
        assert!(out.environments[0].variables[1].secret);
        assert_eq!(out.secrets[0].value, "abc");
        let ImportItem::Request { request, .. } = &out.items[0] else {
            panic!()
        };
        assert_eq!(request.url, "{{base}}/login");
        let ImportItem::Folder { children, .. } = &out.items[1] else {
            panic!()
        };
        let ImportItem::Request { request, .. } = &children[0] else {
            panic!()
        };
        assert!(
            matches!(&request.auth, Some(AuthConfig::Bearer { token, .. }) if token == "{{token}}")
        );
        assert_eq!(request.params[0].name, "page");
        assert!(matches!(out.items[2], ImportItem::Graphql(_)));
        let codes: Vec<&str> = out
            .report
            .approximations
            .iter()
            .map(|n| n.code.as_str())
            .collect();
        assert!(codes.contains(&"insomnia-tag"));
        assert_eq!(out.report.ignored[0].code, "insomnia-cookies");
    }
}
