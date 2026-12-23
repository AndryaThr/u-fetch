//! Hoppscotch (plan 35) : collections REST et GraphQL (versions 1 à 12) et
//! environnements. `<<var>>` devient `{{var}}`, et inversement à l'export.

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, Example, ExampleResponse, FieldType, FormField,
    KeyValue, RequestOverride, Scripts, Variable,
};
use uf_model::node::Map;

use crate::common::{
    AuthRule, Export, Field, bare_url, compact, fields_body, file_body, flag, give_back,
    graphql_request, header, inline_path_params, keep_rest, kept, list, lost, map_strings, mime_of,
    original_auth, other_auth, read_auth, replace_tags, rule, scalar_text, separate_params,
    soap_to_request, str_of, text_of, write_auth,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, Report, body_type_for, folder, invalid, kv,
    request, text_body,
};
use crate::scripts::{Dialect, convert_scripts};

const FORMAT: &str = "hoppscotch";
/// Textes libres, où `<<…>>` n'est pas une variable.
const RAW: &[&str] = &["preRequestScript", "testScript", "description", "name"];

const PLACE: &[(&str, &str)] = &[("HEADERS", "header"), ("QUERY_PARAMS", "query")];
const OAUTH2_CODE: &[Field] = &[
    ("grantTypeInfo.authEndpoint", "authUrl", &[]),
    ("grantTypeInfo.tokenEndpoint", "tokenUrl", &[]),
    ("grantTypeInfo.clientID", "clientId", &[]),
    ("grantTypeInfo.clientSecret", "clientSecret", &[]),
    ("grantTypeInfo.scopes", "scope", &[]),
    ("grantTypeInfo.isPKCE", "pkce", &[]),
    ("addTo", "addTo", PLACE),
];
/// Sans page d'autorisation, `authEndpoint` est l'adresse des jetons.
const OAUTH2_DIRECT: &[Field] = &[
    ("grantTypeInfo.authEndpoint", "tokenUrl", &[]),
    ("grantTypeInfo.clientID", "clientId", &[]),
    ("grantTypeInfo.clientSecret", "clientSecret", &[]),
    ("grantTypeInfo.scopes", "scope", &[]),
    ("grantTypeInfo.username", "username", &[]),
    ("grantTypeInfo.password", "password", &[]),
    (
        "grantTypeInfo.clientAuthentication",
        "clientAuth",
        &[("AS_BASIC_AUTH_HEADERS", "header"), ("IN_BODY", "body")],
    ),
    ("addTo", "addTo", PLACE),
];

const fn oauth2(flow: &'static str, grant: &'static str, fields: &'static [Field]) -> AuthRule {
    AuthRule {
        theirs: "oauth-2",
        ours: "oauth2",
        when: Some(("grantTypeInfo.grantType", flow, "grant", grant)),
        fields,
    }
}

const AUTHS: &[AuthRule] = &[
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
    rule("bearer", "bearer", &[("token", "token", &[])]),
    rule(
        "api-key",
        "apikey",
        &[
            ("key", "key", &[]),
            ("value", "value", &[]),
            (
                "addTo",
                "in",
                &[
                    ("HEADERS", "header"),
                    ("QUERY_PARAMS", "query"),
                    ("Headers", "header"),
                    ("Query params", "query"),
                ],
            ),
        ],
    ),
    rule(
        "aws-signature",
        "awsv4",
        &[
            ("accessKey", "accessKey", &[]),
            ("secretKey", "secretKey", &[]),
            ("serviceToken", "sessionToken", &[]),
            ("region", "region", &[]),
            ("serviceName", "service", &[]),
        ],
    ),
    rule(
        "hawk",
        "hawk",
        &[
            ("authId", "id", &[]),
            ("authKey", "key", &[]),
            ("algorithm", "algorithm", &[]),
            ("ext", "ext", &[]),
            ("app", "app", &[]),
            ("dlg", "dlg", &[]),
        ],
    ),
    rule(
        "akamai-eg",
        "edgegrid",
        &[
            ("accessToken", "accessToken", &[]),
            ("clientToken", "clientToken", &[]),
            ("clientSecret", "clientSecret", &[]),
            ("baseURL", "baseUrl", &[]),
            ("headersToSign", "headersToSign", &[]),
        ],
    ),
    rule(
        "jwt",
        "jwt",
        &[
            ("secret", "secret", &[]),
            ("privateKey", "privateKey", &[]),
            ("algorithm", "algorithm", &[]),
            ("payload", "payload", &[]),
            ("headerPrefix", "headerPrefix", &[]),
            ("addTo", "addTo", PLACE),
        ],
    ),
    oauth2("AUTHORIZATION_CODE", "authorization_code", OAUTH2_CODE),
    oauth2("IMPLICIT", "implicit", OAUTH2_CODE),
    oauth2("CLIENT_CREDENTIALS", "client_credentials", OAUTH2_DIRECT),
    oauth2("PASSWORD", "password", OAUTH2_DIRECT),
];

fn is_collection(value: &Value) -> bool {
    value.get("name").is_some()
        && value.get("folders").is_some_and(Value::is_array)
        && value.get("requests").is_some_and(Value::is_array)
        // Thunder Client et Postman v1 ont aussi `folders` et `requests`.
        && value.get("order").is_none()
        && value.get("collectionName").is_none()
}

fn is_environment(value: &Value) -> bool {
    value.get("name").is_some()
        && value.get("variables").is_some_and(Value::is_array)
        && value.get("requests").is_none()
        && (value.get("v").is_some() || list(value, "variables").any(|v| v.get("key").is_some()))
}

fn documents(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    }
}

pub fn detect(value: &Value) -> bool {
    let items = documents(value);
    !items.is_empty()
        && (items.iter().all(|v| is_collection(v)) || items.iter().all(|v| is_environment(v)))
}

fn from_theirs(text: &str) -> String {
    replace_tags(text, "<<", ">>", &|name| {
        let valid = !name.is_empty() && !name.contains(['<', '>', ' ', '\n', '"', '=']);
        valid.then(|| format!("{{{{{name}}}}}"))
    })
}

fn to_theirs(mut value: Value) -> Value {
    map_strings(&mut value, RAW, &|text| {
        replace_tags(text, "{{", "}}", &|name| {
            let name = name.trim();
            (!name.is_empty() && !name.contains(['{', ' ', '\n'])).then(|| format!("<<{name}>>"))
        })
    });
    value
}

fn pair(value: &Value) -> KeyValue {
    KeyValue {
        enabled: value.get("active").and_then(Value::as_bool).unwrap_or(true),
        description: text_of(value, "description"),
        ..kv(
            str_of(value, "key").unwrap_or_default(),
            value.get("value").map(scalar_text).unwrap_or_default(),
        )
    }
}

fn pairs_json(pairs: &[KeyValue]) -> Value {
    pairs
        .iter()
        .map(|p| {
            json!({
                "key": p.name,
                "value": p.value.clone().unwrap_or_default(),
                "active": p.enabled,
                "description": p.description.clone().unwrap_or_default(),
            })
        })
        .collect()
}

fn auth(value: Option<&Value>, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let value = value.filter(|v| v.is_object())?;
    let kind = str_of(value, "authType")?;
    if kind == "inherit" {
        return None;
    }
    if kind == "none" || value.get("authActive") == Some(&json!(false)) {
        return Some(AuthConfig::None);
    }
    read_auth(AUTHS, &kind, value)
        .or_else(|| Some(other_auth(FORMAT, &kind, value, location, import)))
}

fn auth_json(auth: Option<&AuthConfig>, location: &str, report: &mut Report) -> Value {
    let (kind, mut value) = match auth {
        None | Some(AuthConfig::Inherit) => ("inherit", json!({})),
        Some(AuthConfig::None) => ("none", json!({})),
        Some(auth) => match write_auth(AUTHS, auth, location, report) {
            Some(found) => found,
            None => match original_auth(FORMAT, auth, location, report) {
                Some(original) => return original,
                None => ("none", json!({})),
            },
        },
    };
    value["authType"] = json!(kind);
    value["authActive"] = json!(true);
    if kind == "oauth-2" {
        // Champs que Hoppscotch exige.
        let info = &mut value["grantTypeInfo"];
        for key in ["authEndpoint", "clientID", "token"] {
            if info.get(key).is_none() {
                info[key] = json!("");
            }
        }
        if info["grantType"] == json!("AUTHORIZATION_CODE") {
            for (key, default) in [("tokenEndpoint", json!("")), ("isPKCE", json!(false))] {
                if info.get(key).is_none() {
                    info[key] = default;
                }
            }
        }
    }
    value
}

/// Scripts écrits pour `pm`. Ceux de l'API `pw`/`hopp` restent dans `ext`.
fn scripts(value: &Value, location: &str, import: &mut Import) -> Option<Scripts> {
    let own = |code: &str| code.contains("pw.") || code.contains("hopp.");
    let codes = [
        text_of(value, "preRequestScript"),
        text_of(value, "testScript"),
    ];
    if codes.iter().flatten().any(|code| own(code)) {
        import
            .report
            .approximations
            .push(Note::new(location, "scripts-kept"));
    }
    let [pre_request, post_response] = codes.map(|c| c.filter(|c| !own(c)));
    (pre_request.is_some() || post_response.is_some()).then(|| Scripts {
        pre_request,
        post_response,
        dialect: None,
        extra: Map::new(),
    })
}

fn put_scripts(out: &mut Value, scripts: Option<&Scripts>, location: &str, report: &mut Report) {
    let Some(scripts) = scripts else { return };
    let scripts = convert_scripts(scripts, Dialect::Pm, location, report);
    if let Some(code) = scripts.pre_request {
        out["preRequestScript"] = json!(code);
    }
    if let Some(code) = scripts.post_response {
        out["testScript"] = json!(code);
    }
}

fn body(value: &Value) -> Option<Body> {
    let mime = str_of(value, "contentType")?;
    let content = value.get("body").unwrap_or(&Value::Null);
    Some(match mime.as_str() {
        "multipart/form-data" => fields_body(
            BodyType::Form,
            content
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| {
                    let file = flag(f, "isFile");
                    FormField {
                        name: str_of(f, "key").unwrap_or_default(),
                        kind: Some(if file {
                            FieldType::File
                        } else {
                            FieldType::Text
                        }),
                        value: (!file).then(|| str_of(f, "value").unwrap_or_default()),
                        // Le contenu du fichier n'est pas dans l'export.
                        src: None,
                        content_type: text_of(f, "contentType"),
                        enabled: f.get("active").and_then(Value::as_bool).unwrap_or(true),
                        extra: Map::new(),
                    }
                })
                .collect(),
        ),
        // Une ligne `clé: valeur` par champ ; `#` la désactive.
        "application/x-www-form-urlencoded" => fields_body(
            BodyType::Urlencoded,
            content
                .as_str()
                .unwrap_or("")
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|line| {
                    let line = line.trim_start();
                    let (enabled, line) = match line.strip_prefix('#') {
                        Some(rest) => (false, rest.trim_start()),
                        None => (true, line),
                    };
                    let (name, value) = line.split_once(':').unwrap_or((line, ""));
                    FormField {
                        name: name.trim().to_owned(),
                        kind: None,
                        value: Some(value.trim().to_owned()),
                        src: None,
                        content_type: None,
                        enabled,
                        extra: Map::new(),
                    }
                })
                .collect(),
        ),
        "application/octet-stream" | "binary" => file_body(None),
        other => text_body(body_type_for(other), content.as_str().unwrap_or("")),
    })
}

fn body_json(
    body: Option<&Body>,
    headers: &[KeyValue],
    location: &str,
    report: &mut Report,
) -> Value {
    let Some(body) = body.filter(|b| b.kind != BodyType::None) else {
        return json!({ "contentType": null, "body": null });
    };
    let declared = header(headers, "content-type")
        .map(|m| m.split(';').next().unwrap_or(m).trim())
        .filter(|m| {
            matches!(
                *m,
                "application/json"
                    | "application/ld+json"
                    | "application/hal+json"
                    | "application/vnd.api+json"
                    | "application/xml"
                    | "text/xml"
                    | "text/html"
                    | "text/plain"
            )
        });
    if body.src.is_some() || body.fields.iter().any(|f| f.src.is_some()) {
        lost(report, location, "files");
    }
    match body.kind {
        BodyType::Binary => json!({ "contentType": "application/octet-stream", "body": null }),
        BodyType::Form => json!({
            "contentType": "multipart/form-data",
            "body": body.fields.iter().map(|f| {
                let file = f.kind == Some(FieldType::File);
                compact(json!({
                    "key": f.name,
                    "value": if file { json!([null]) } else { json!(f.value.clone().unwrap_or_default()) },
                    "isFile": file,
                    "active": f.enabled,
                    "contentType": f.content_type,
                }))
            }).collect::<Vec<_>>(),
        }),
        BodyType::Urlencoded => json!({
            "contentType": "application/x-www-form-urlencoded",
            "body": body.fields.iter().map(|f| {
                let off = if f.enabled { "" } else { "# " };
                format!("{off}{}: {}", f.name, f.value.clone().unwrap_or_default())
            }).collect::<Vec<_>>().join("\n"),
        }),
        kind => json!({
            "contentType": declared.unwrap_or(match kind {
                BodyType::Json | BodyType::Xml | BodyType::Html => mime_of(kind),
                _ => "text/plain",
            }),
            "body": body.content.clone().unwrap_or_default(),
        }),
    }
}

fn examples(value: &Value, ids: Ids<'_>) -> Vec<Example> {
    let responses = value.get("responses").and_then(Value::as_object);
    responses
        .into_iter()
        .flatten()
        .map(|(key, r)| {
            let sent = r.get("originalRequest");
            let mut out = Example {
                format: uf_model::collection::FORMAT,
                id: ids(),
                name: text_of(r, "name").unwrap_or_else(|| key.clone()),
                order: None,
                request: sent.map(|s| RequestOverride {
                    method: str_of(s, "method"),
                    url: str_of(s, "endpoint"),
                    params: list(s, "params").map(pair).collect(),
                    headers: list(s, "headers").map(pair).collect(),
                    body: s.get("body").and_then(body),
                    extra: Map::new(),
                }),
                response: ExampleResponse {
                    status: r
                        .get("code")
                        .and_then(Value::as_u64)
                        .and_then(|c| u16::try_from(c).ok())
                        .unwrap_or(200),
                    headers: list(r, "headers").map(pair).collect(),
                    body: str_of(r, "body"),
                    extra: Map::new(),
                },
                extra: Map::new(),
            };
            let base = example_json(&out);
            keep_rest(&mut out.extra, FORMAT, r, &base);
            out
        })
        .collect()
}

fn example_json(example: &Example) -> Value {
    let sent = example.request.as_ref();
    let headers = sent.map_or(&[][..], |r| &r.headers);
    json!({
        "name": example.name,
        "originalRequest": {
            "v": "6",
            "method": sent.and_then(|r| r.method.clone()).unwrap_or_else(|| "GET".to_owned()),
            "endpoint": sent.and_then(|r| r.url.clone()).unwrap_or_default(),
            "params": pairs_json(sent.map_or(&[][..], |r| &r.params)),
            "headers": pairs_json(headers),
            "body": body_json(sent.and_then(|r| r.body.as_ref()), headers, "", &mut Report::default()),
        },
        "code": example.response.status,
        "headers": example.response.headers.iter().map(|h| json!({
            "key": h.name, "value": h.value.clone().unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "body": example.response.body.clone().unwrap_or_default(),
    })
}

/// Élément écrit depuis l'IR, sans ses restes ni ses enfants.
fn node(item: &ImportItem, location: &str, report: &mut Report) -> Value {
    let mut out = match item {
        ImportItem::Folder { folder, .. } => json!({
            "v": 12,
            "name": folder.name.clone().unwrap_or_default(),
            "auth": auth_json(folder.auth.as_ref(), location, report),
            "headers": pairs_json(&folder.headers),
            "variables": folder.variables.iter().filter(|v| v.enabled).map(|v| {
                let value = v.value.clone().unwrap_or_default();
                json!({ "key": v.name, "initialValue": value, "currentValue": value, "secret": false })
            }).collect::<Vec<_>>(),
            "description": folder.docs,
        }),
        ImportItem::Request { request, examples } => {
            if request.expect.as_ref().is_some_and(|e| !e.is_empty()) {
                lost(report, location, "expect");
            }
            let responses: serde_json::Map<String, Value> = examples
                .iter()
                .map(|e| {
                    let mut out = example_json(e);
                    give_back(&e.extra, FORMAT, &mut out);
                    // Champs exigés par le schéma.
                    for (at, key, value) in [
                        ("", "status", json!("")),
                        ("/originalRequest", "name", json!(request.name)),
                        (
                            "/originalRequest",
                            "auth",
                            json!({"authType": "inherit", "authActive": true}),
                        ),
                        ("/originalRequest", "requestVariables", json!([])),
                    ] {
                        if let Some(Value::Object(map)) = out.pointer_mut(at) {
                            map.entry(key).or_insert(value);
                        }
                    }
                    (e.name.clone(), out)
                })
                .collect();
            let url = inline_path_params(&request.url, &request.path_params);
            json!({
                "v": "17",
                "name": request.name,
                "method": request.method,
                "endpoint": bare_url(&url, &request.params),
                "params": pairs_json(&separate_params(&url, &request.params)),
                "headers": pairs_json(&request.headers),
                "auth": auth_json(request.auth.as_ref(), location, report),
                "body": body_json(request.body.as_ref(), &request.headers, location, report),
                "description": request.docs,
                "responses": responses,
            })
        }
        ImportItem::Soap(soap) => {
            let request = soap_to_request(soap);
            return node(
                &ImportItem::Request {
                    request,
                    examples: Vec::new(),
                },
                location,
                report,
            );
        }
        ImportItem::Live(_) => Value::Null,
        ImportItem::Graphql(gql) => json!({
            "v": 10,
            "name": gql.name,
            "url": gql.url,
            "headers": pairs_json(&gql.headers),
            "query": gql.graphql.query,
            "variables": gql.graphql.variables.clone().unwrap_or_default(),
            "auth": auth_json(gql.auth.as_ref(), location, report),
            "description": gql.docs,
        }),
    };
    let scripts = match item {
        ImportItem::Folder { folder, .. } => folder.scripts.as_ref(),
        ImportItem::Request { request, .. } => request.scripts.as_ref(),
        ImportItem::Graphql(gql) => gql.scripts.as_ref(),
        ImportItem::Soap(_) | ImportItem::Live(_) => None,
    };
    put_scripts(&mut out, scripts, location, report);
    out
}

fn collection(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> ImportItem {
    let name = text_of(value, "name").unwrap_or_else(|| "Untitled".to_owned());
    let location = format!("{path}/{name}");
    let mut out = folder(ids(), Some(name));
    out.docs = text_of(value, "description");
    out.headers = list(value, "headers").map(pair).collect();
    out.auth = auth(value.get("auth"), &location, import);
    out.scripts = scripts(value, &location, import);
    out.variables = list(value, "variables")
        .map(|v| kv(str_of(v, "key").unwrap_or_default(), variable_value(v)))
        .collect();
    let mut children: Vec<ImportItem> = list(value, "folders")
        .map(|f| collection(f, &location, ids, import))
        .collect();
    children.extend(list(value, "requests").map(|r| read_request(r, &location, ids, import)));
    let mut original = value.clone();
    if let Value::Object(map) = &mut original {
        map.remove("folders");
        map.remove("requests");
        map.remove("v");
    }
    let mut item = ImportItem::Folder {
        folder: out,
        children: Vec::new(),
    };
    let base = node(&item, &location, &mut Report::default());
    if let ImportItem::Folder {
        folder,
        children: slot,
    } = &mut item
    {
        keep_rest(&mut folder.extra, FORMAT, &original, &base);
        *slot = children;
    }
    item
}

fn read_request(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> ImportItem {
    import.report.imported += 1;
    let name = text_of(value, "name").unwrap_or_else(|| "Untitled".to_owned());
    let location = format!("{path}/{name}");
    let headers: Vec<KeyValue> = list(value, "headers").map(pair).collect();
    let docs = text_of(value, "description");
    let mut item = if value.get("query").is_some() && value.get("endpoint").is_none() {
        let mut out = graphql_request(
            ids(),
            name,
            "POST",
            str_of(value, "url").unwrap_or_default(),
            str_of(value, "query").unwrap_or_default(),
            str_of(value, "variables"),
        );
        out.headers = headers;
        out.auth = auth(value.get("auth"), &location, import);
        out.scripts = scripts(value, &location, import);
        out.docs = docs;
        ImportItem::Graphql(out)
    } else {
        // Version 0 : adresse en deux morceaux.
        let url = str_of(value, "endpoint").unwrap_or_else(|| {
            str_of(value, "url").unwrap_or_default() + &str_of(value, "path").unwrap_or_default()
        });
        let method = text_of(value, "method").unwrap_or_else(|| "GET".to_owned());
        let mut out = request(ids(), name, &method.to_uppercase(), url);
        out.params = list(value, "params").map(pair).collect();
        out.auth = match value.get("auth") {
            Some(Value::String(kind)) => old_auth(value, kind),
            other => auth(other, &location, import),
        };
        out.body = match value.get("body") {
            Some(Value::String(_)) => {
                text_of(value, "rawParams").map(|raw| text_body(BodyType::Json, raw))
            }
            other => other.and_then(body),
        };
        out.headers = headers;
        out.scripts = scripts(value, &location, import);
        out.docs = docs;
        if list(value, "requestVariables").next().is_some() {
            kept(import, &location, "requestVariables");
        }
        ImportItem::Request {
            request: out,
            examples: examples(value, ids),
        }
    };
    let mut original = value.clone();
    if let Value::Object(map) = &mut original {
        map.remove("v");
    }
    let base = node(&item, &location, &mut Report::default());
    let extra = match &mut item {
        ImportItem::Request { request, .. } => &mut request.extra,
        ImportItem::Graphql(gql) => &mut gql.extra,
        _ => return item,
    };
    keep_rest(extra, FORMAT, &original, &base);
    item
}

/// Auth d'une requête de version 0.
fn old_auth(value: &Value, kind: &str) -> Option<AuthConfig> {
    let get = |key: &str| str_of(value, key).unwrap_or_default();
    match kind {
        "Basic Auth" => Some(AuthConfig::Basic {
            username: get("httpUser"),
            password: get("httpPassword"),
        }),
        "Bearer Token" => Some(AuthConfig::Bearer {
            token: get("bearerToken"),
            prefix: None,
        }),
        _ => Some(AuthConfig::None),
    }
}

fn variable_value(value: &Value) -> String {
    ["initialValue", "value", "currentValue"]
        .iter()
        .find_map(|key| text_of(value, key))
        .unwrap_or_default()
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let mut value: Value =
        serde_json::from_str(&input.text()).map_err(|e| invalid(FORMAT, e.to_string()))?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    map_strings(&mut value, RAW, &from_theirs);
    let items = documents(&value);
    if items.iter().all(|v| is_environment(v)) {
        let name = text_of(items[0], "name").unwrap_or_else(|| "Hoppscotch".to_owned());
        let mut out = Import::new(Format::Hoppscotch, name, ids());
        for item in items {
            let name = text_of(item, "name").unwrap_or_else(|| "Environment".to_owned());
            let variables = list(item, "variables")
                .map(|v| Variable {
                    name: str_of(v, "key").unwrap_or_default(),
                    value: Some(variable_value(v)),
                    description: None,
                    secret: flag(v, "secret"),
                    enabled: true,
                    extra: Map::new(),
                })
                .collect();
            out.push_environment(
                Environment {
                    format: uf_model::collection::FORMAT,
                    id: ids(),
                    name: name.clone(),
                    color: None,
                    protected: false,
                    variables,
                    extra: Map::new(),
                },
                &name,
            );
        }
        return Ok(out);
    }
    if let [only] = items.as_slice() {
        let name = text_of(only, "name").unwrap_or_else(|| "Hoppscotch".to_owned());
        let mut out = Import::new(Format::Hoppscotch, name, String::new());
        if let ImportItem::Folder { folder, children } = collection(only, "", ids, &mut out) {
            out.root = folder;
            out.root.name = None;
            out.items = children;
        }
        return Ok(out);
    }
    let mut out = Import::new(Format::Hoppscotch, "Hoppscotch", ids());
    out.items = items
        .into_iter()
        .map(|c| collection(c, "", ids, &mut out))
        .collect();
    Ok(out)
}

fn export_item(item: &ImportItem, path: &str, report: &mut Report) -> Value {
    let location = format!("{path}/{}", item.name());
    let mut out = to_theirs(node(item, &location, report));
    match item {
        ImportItem::Folder { folder, children } => {
            restore_raw(&mut out, &folder.extra);
            put_children(&mut out, children, &location, report);
        }
        ImportItem::Request { request, .. } => restore_raw(&mut out, &request.extra),
        ImportItem::Graphql(gql) => restore_raw(&mut out, &gql.extra),
        ImportItem::Soap(soap) => restore_raw(&mut out, &soap.extra),
        ImportItem::Live(_) => {}
    }
    // Champs exigés par le schéma, même vides.
    for key in ["preRequestScript", "testScript"] {
        if out.get(key).is_none() {
            out[key] = json!("");
        }
    }
    if matches!(item, ImportItem::Request { .. } | ImportItem::Soap(_))
        && out.get("requestVariables").is_none()
    {
        out["requestVariables"] = json!([]);
    }
    if matches!(item, ImportItem::Graphql(_)) && out.get("responses").is_none() {
        out["responses"] = json!({});
    }
    out
}

/// Remet les restes d'origine, dont les variables avaient été traduites.
fn restore_raw(out: &mut Value, extra: &Map) {
    if let Some(rest) = crate::ir::get_ext(extra, FORMAT) {
        crate::common::restore(out, &to_theirs(rest));
    }
}

/// Hoppscotch range les dossiers avant les requêtes.
fn put_children(out: &mut Value, children: &[ImportItem], path: &str, report: &mut Report) {
    let (folders, requests): (Vec<&ImportItem>, Vec<&ImportItem>) = children
        .iter()
        .partition(|c| matches!(c, ImportItem::Folder { .. }));
    out["folders"] = folders
        .into_iter()
        .map(|c| export_item(c, path, report))
        .collect();
    out["requests"] = requests
        .into_iter()
        .map(|c| export_item(c, path, report))
        .collect();
}

pub fn export(import: &Import) -> Export {
    let mut report = Report::default();
    let mut root = import.root.clone();
    root.name = Some(import.name.clone());
    let mut out = export_item(
        &ImportItem::Folder {
            folder: root,
            children: Vec::new(),
        },
        "",
        &mut report,
    );
    put_children(&mut out, &import.items, "", &mut report);
    let name = uf_model::slug::slugify(&import.name);
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let mut files = vec![(
        format!("{name}.hoppscotch.json"),
        pretty(&Value::Array(vec![out])),
    )];
    if !import.environments.is_empty() {
        let environments: Value = import
            .environments
            .iter()
            .map(|env| {
                if env.variables.iter().any(|v| !v.enabled) {
                    lost(&mut report, &env.name, "disabled");
                }
                json!({
                    "v": 2,
                    "id": env.id,
                    "name": env.name,
                    "variables": env.variables.iter().filter(|v| v.enabled).map(|v| {
                        let value = if v.secret { String::new() } else { v.value.clone().unwrap_or_default() };
                        json!({ "key": v.name, "initialValue": value, "currentValue": value, "secret": v.secret })
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        files.push((
            format!("{name}.hoppscotch-environments.json"),
            pretty(&to_theirs(environments)),
        ));
    }
    Export { files, report }
}
