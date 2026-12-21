//! Insomnia v4 (JSON ou YAML) → IR (plan 22). `{{ _.var }}` devient `{{var}}` ;
//! les balises `{% … %}` restent telles quelles, signalées dans le rapport.

use std::collections::BTreeMap;

use serde_json::Value;
use uf_model::CoreError;
use uf_model::collection::{
    ApiKeyIn, AuthConfig, Body, BodyType, Environment, FieldType, FormField, GraphqlBody,
    GraphqlRequest, GraphqlTransport, KeyValue, Scripts, Variable,
};
use uf_model::node::{Map, Node};

use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, body_type_for, folder, put_ext, request,
    text_body,
};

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

fn str_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// `{{ _.var }}` / `{{_['var']}}` → `{{var}}` ; signale les balises `{% %}`.
fn template(text: &str, location: &str, import: &mut Import) -> String {
    if text.contains("{%") {
        import
            .report
            .approximations
            .push(Note::new(location, "insomnia-tag"));
    }
    let mut out = String::new();
    let mut rest = text;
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

fn pairs(values: Option<&Value>, location: &str, import: &mut Import) -> Vec<KeyValue> {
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

fn auth(value: &Value, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let kind = value.get("type").and_then(Value::as_str)?;
    if disabled(value) {
        return Some(AuthConfig::None);
    }
    let mut get = |key: &str| {
        let text = str_of(value, key).unwrap_or_default();
        template(&text, location, import)
    };
    Some(match kind {
        "none" => AuthConfig::None,
        "basic" => AuthConfig::Basic {
            username: get("username"),
            password: get("password"),
        },
        "digest" => AuthConfig::Digest {
            username: get("username"),
            password: get("password"),
        },
        "bearer" => {
            let token = get("token");
            let prefix = get("prefix");
            AuthConfig::Bearer {
                token,
                prefix: (!prefix.is_empty()).then_some(prefix),
            }
        }
        "apikey" => {
            let key = get("key");
            let value_text = get("value");
            AuthConfig::ApiKey {
                key,
                value: value_text,
                place: if str_of(value, "addTo").as_deref() == Some("queryParams") {
                    ApiKeyIn::Query
                } else {
                    ApiKeyIn::Header
                },
            }
        }
        other => {
            import
                .report
                .approximations
                .push(Note::new(location, "auth-unsupported").arg("type", other.to_owned()));
            let mut map = Map::new();
            map.push("type", Node::string(other));
            put_ext(&mut map, FORMAT, value.clone());
            AuthConfig::Other(map)
        }
    })
}

fn sort_key(value: &Value) -> f64 {
    value
        .get("metaSortKey")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

struct Tree<'a> {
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
        let mut ext = serde_json::Map::new();
        ext.insert("_id".into(), Value::String(id.clone()));
        match resource.get("_type").and_then(Value::as_str) {
            Some("request_group") => {
                let mut f = folder(ids(), Some(name));
                f.docs = str_of(resource, "description").filter(|d| !d.is_empty());
                f.headers = pairs(resource.get("headers"), &location, import);
                if let Some(a) = resource.get("authentication") {
                    f.auth = auth(a, &location, import);
                }
                f.scripts = scripts(resource);
                if let Some(Value::Object(env)) = resource.get("environment") {
                    f.variables = env
                        .iter()
                        .map(|(k, v)| KeyValue {
                            name: k.clone(),
                            value: Some(match v {
                                Value::String(s) => template(s, &location, import),
                                other => other.to_string(),
                            }),
                            enabled: true,
                            description: None,
                            extra: Map::new(),
                        })
                        .collect();
                }
                put_ext(&mut f.extra, FORMAT, Value::Object(ext));
                let children = build(&id, tree, ids, import);
                out.push(ImportItem::Folder {
                    folder: f,
                    children,
                });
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
                    let mut extra = Map::new();
                    put_ext(&mut extra, FORMAT, Value::Object(ext));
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
                        extra,
                    }));
                    continue;
                }
                let mut req = request(ids(), name, &method.to_uppercase(), url);
                req.params = pairs(resource.get("parameters"), &location, import);
                req.headers = headers;
                req.auth = auth_config;
                req.docs = docs;
                req.scripts = scripts(resource);
                req.body = if let Some(Value::Array(params)) = body.get("params") {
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
                                        template(
                                            &str_of(p, "value").unwrap_or_default(),
                                            &location,
                                            import,
                                        )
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
                } else if let Some(file) = str_of(&body, "fileName") {
                    Some(Body {
                        kind: BodyType::Binary,
                        content: None,
                        src: Some(file),
                        fields: Vec::new(),
                        extra: Map::new(),
                    })
                } else {
                    str_of(&body, "text")
                        .map(|t| text_body(body_type_for(&mime), template(&t, &location, import)))
                };
                put_ext(&mut req.extra, FORMAT, Value::Object(ext));
                out.push(ImportItem::Request {
                    request: req,
                    examples: Vec::new(),
                });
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
    data.and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(k, v)| Variable {
            name: k.clone(),
            value: Some(match v {
                Value::String(s) => template(s, location, import),
                other => other.to_string(),
            }),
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
    let mut out = Import::new(Format::Insomnia, name, ids());
    out.root.docs = workspace
        .and_then(|w| str_of(w, "description"))
        .filter(|d| !d.is_empty());
    let mut tree = Tree {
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
    Ok(out)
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
