//! OpenCollection 1.0 (plan 35), le format YAML de Bruno : un fichier autonome
//! (`bundled`) ou un dossier (`opencollection.yml`, `folder.yml`, une requête par
//! fichier, `environments/`). L'export écrit un fichier autonome.

use std::collections::BTreeMap;

use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, Example, ExampleResponse, FieldType, Folder,
    FormField, KeyValue, Request, RequestOverride, Scripts, Variable,
};
use uf_model::node::Map;
use uf_model::settings::RequestDefaults;

use crate::common::{
    AuthRule, Export, compact, dir_name, fields_body, file_body, flag, full_url, give_back,
    graphql_request, header, keep_rest, kept, list, lost, mime_of, original_auth, other_auth,
    read_auth, rule, scalar_text, separate_params, settings, soap_to_request, str_of, text_of,
    to_yaml, write_auth,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, Report, body_type_for, folder, invalid, request,
    text_body,
};
use crate::live;
use crate::openapi::parse_document;
use crate::scripts::{Dialect, convert_scripts};

const FORMAT: &str = "opencollection";
const VERSION: &str = "1.0.0";
/// Sépare le script de réponse des tests, que u-fetch exécute à la suite.
const TESTS: &str = "// --- tests ---\n";

const OAUTH2: &[crate::common::Field] = &[
    ("authorizationUrl", "authUrl", &[]),
    ("accessTokenUrl", "tokenUrl", &[]),
    ("callbackUrl", "redirectUri", &[]),
    ("credentials.clientId", "clientId", &[]),
    ("credentials.clientSecret", "clientSecret", &[]),
    (
        "credentials.placement",
        "clientAuth",
        &[("basic_auth_header", "header"), ("body", "body")],
    ),
    ("resourceOwner.username", "username", &[]),
    ("resourceOwner.password", "password", &[]),
    ("scope", "scope", &[]),
    ("tokenConfig.id", "tokenName", &[]),
    // Formes intermédiaires, voir `read_token` et `write_token`.
    ("$pkce", "pkce", &[]),
    ("$place", "addTo", &[]),
];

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
        "apikey",
        "apikey",
        &[
            ("key", "key", &[]),
            ("value", "value", &[]),
            ("placement", "in", &[]),
        ],
    ),
    rule(
        "awsv4",
        "awsv4",
        &[
            ("accessKeyId", "accessKey", &[]),
            ("secretAccessKey", "secretKey", &[]),
            ("sessionToken", "sessionToken", &[]),
            ("service", "service", &[]),
            ("region", "region", &[]),
        ],
    ),
    rule(
        "ntlm",
        "ntlm",
        &[
            ("username", "username", &[]),
            ("password", "password", &[]),
            ("domain", "domain", &[]),
        ],
    ),
    rule(
        "oauth1",
        "oauth1",
        &[
            ("consumerKey", "consumerKey", &[]),
            ("consumerSecret", "consumerSecret", &[]),
            ("accessToken", "token", &[]),
            ("accessTokenSecret", "tokenSecret", &[]),
            ("signatureMethod", "signatureMethod", &[]),
            ("realm", "realm", &[]),
            ("privateKey.value", "privateKey", &[]),
            ("placement", "addTo", &[]),
        ],
    ),
    AuthRule {
        theirs: "oauth2",
        ours: "oauth2",
        when: Some(("flow", "client_credentials", "grant", "client_credentials")),
        fields: OAUTH2,
    },
    AuthRule {
        theirs: "oauth2",
        ours: "oauth2",
        when: Some((
            "flow",
            "resource_owner_password_credentials",
            "grant",
            "password",
        )),
        fields: OAUTH2,
    },
    AuthRule {
        theirs: "oauth2",
        ours: "oauth2",
        when: Some(("flow", "authorization_code", "grant", "authorization_code")),
        fields: OAUTH2,
    },
    AuthRule {
        theirs: "oauth2",
        ours: "oauth2",
        when: Some(("flow", "implicit", "grant", "implicit")),
        fields: OAUTH2,
    },
];

pub fn detect(value: &Value) -> bool {
    value.get("opencollection").is_some()
}

fn read_auth_value(
    value: Option<&Value>,
    location: &str,
    import: &mut Import,
) -> Option<AuthConfig> {
    let value = value?;
    let kind = match value {
        // « inherit » : comme une auth absente chez nous.
        Value::String(_) => return None,
        other => str_of(other, "type")?,
    };
    if kind == "none" {
        return Some(AuthConfig::None);
    }
    read_auth(AUTHS, &kind, &read_token(value))
        .or_else(|| Some(other_auth(FORMAT, &kind, value, location, import)))
}

/// PKCE et place du jeton, écrits en objets par Bruno, en champs simples.
fn read_token(value: &Value) -> Value {
    let mut out = value.clone();
    if value.get("pkce").is_some_and(Value::is_object) {
        out["$pkce"] = json!(!flag(&value["pkce"], "disabled"));
    }
    if let Some(place) = value.pointer("/tokenConfig/placement") {
        if place.get("query").is_some() {
            out["$place"] = json!("query");
        } else if str_of(place, "header").as_deref() == Some("Authorization") {
            out["$place"] = json!("header");
        }
    }
    out
}

fn write_token(out: &mut JsonMap<String, Value>) {
    if let Some(pkce) = out.remove("$pkce") {
        out.insert("pkce".into(), json!({ "disabled": pkce != json!(true) }));
    }
    if let Some(place) = out.remove("$place") {
        let placement = if place == json!("query") {
            json!({ "query": "access_token" })
        } else {
            json!({ "header": "Authorization" })
        };
        out.entry("tokenConfig").or_insert_with(|| json!({}))["placement"] = placement;
    }
}

fn write_auth_value(auth: Option<&AuthConfig>, location: &str, report: &mut Report) -> Value {
    match auth {
        None | Some(AuthConfig::Inherit) => json!("inherit"),
        Some(AuthConfig::None) => Value::Null,
        Some(auth) => match write_auth(AUTHS, auth, location, report) {
            Some((kind, mut value)) => {
                let mut out = json!({ "type": kind });
                if let (Value::Object(out), Value::Object(value)) = (&mut out, &mut value) {
                    out.append(value);
                    write_token(out);
                }
                if auth.kind_code() == "oauth1" && out.get("privateKey").is_some() {
                    out["privateKey"]["type"] = json!("text");
                }
                out
            }
            None => original_auth(FORMAT, auth, location, report).unwrap_or(Value::Null),
        },
    }
}

fn description(value: &Value) -> Option<String> {
    match value.get("description")? {
        Value::String(text) => Some(text.clone()),
        other => str_of(other, "content"),
    }
    .filter(|t| !t.is_empty())
}

fn docs(value: &Value) -> Option<String> {
    match value.get("docs")? {
        Value::String(text) => Some(text.clone()),
        other => str_of(other, "content"),
    }
    .filter(|t| !t.is_empty())
}

/// Valeur d'une variable : texte, `{ type, data }`, ou variantes (la choisie).
fn variable_value(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Null => None,
        Value::Array(variants) => {
            let chosen = variants
                .iter()
                .find(|v| flag(v, "selected"))
                .or_else(|| variants.first())?;
            variable_value(chosen.get("value"))
        }
        Value::Object(map) => map.get("data").map(scalar_text),
        other => Some(scalar_text(other)),
    }
}

fn pair(value: &Value) -> KeyValue {
    KeyValue {
        name: str_of(value, "name").unwrap_or_default(),
        value: variable_value(value.get("value")),
        enabled: !flag(value, "disabled"),
        description: description(value),
        extra: Map::new(),
    }
}

fn pair_json(pair: &KeyValue, kind: Option<&str>) -> Value {
    compact(json!({
        "name": pair.name,
        "value": pair.value.clone().unwrap_or_default(),
        "type": kind,
        "description": pair.description,
        "disabled": (!pair.enabled).then_some(true),
    }))
}

fn pairs_json(pairs: &[KeyValue]) -> Value {
    if pairs.is_empty() {
        return Value::Null;
    }
    pairs.iter().map(|p| pair_json(p, None)).collect()
}

fn params_json(params: &[KeyValue], path_params: &[KeyValue]) -> Value {
    if params.is_empty() && path_params.is_empty() {
        return Value::Null;
    }
    params
        .iter()
        .map(|p| pair_json(p, Some("query")))
        .chain(path_params.iter().map(|p| pair_json(p, Some("path"))))
        .collect()
}

fn read_params(value: &Value) -> (Vec<KeyValue>, Vec<KeyValue>) {
    let of = |path: bool| {
        list(value, "params")
            .filter(|p| (str_of(p, "type").as_deref() == Some("path")) == path)
            .map(pair)
            .collect()
    };
    (of(false), of(true))
}

/// Variante choisie d'un body (`body: [{ title, selected, body }]`).
fn chosen_body<'a>(value: &'a Value, location: &str, import: &mut Import) -> Option<&'a Value> {
    let body = value.get("body").filter(|b| !b.is_null())?;
    let Value::Array(variants) = body else {
        return Some(body);
    };
    if variants.len() > 1 {
        import
            .report
            .ignored
            .push(Note::new(location, "body-variants"));
    }
    variants
        .iter()
        .find(|v| flag(v, "selected"))
        .or_else(|| variants.first())?
        .get("body")
}

fn read_body(
    value: &Value,
    headers: &[KeyValue],
    location: &str,
    import: &mut Import,
) -> Option<Body> {
    let kind = str_of(value, "type")?;
    Some(match kind.as_str() {
        "json" => text_body(BodyType::Json, text(value)),
        "xml" => text_body(BodyType::Xml, text(value)),
        // Bruno n'a pas de type HTML ni JavaScript : l'en-tête le dit.
        "text" => text_body(
            header(headers, "content-type").map_or(BodyType::Text, body_type_for),
            text(value),
        ),
        "form-urlencoded" | "multipart-form" => {
            let form = kind == "multipart-form";
            let fields = list(value, "data")
                .flat_map(|field| {
                    let file = str_of(field, "type").as_deref() == Some("file");
                    let values: Vec<Option<String>> = match field.get("value") {
                        Some(Value::Array(items)) => {
                            items.iter().map(|v| Some(scalar_text(v))).collect()
                        }
                        other => vec![other.map(scalar_text)],
                    };
                    values.into_iter().map(move |value| FormField {
                        name: str_of(field, "name").unwrap_or_default(),
                        kind: form.then_some(if file {
                            FieldType::File
                        } else {
                            FieldType::Text
                        }),
                        value: if file { None } else { value.clone() },
                        src: if file { value } else { None },
                        content_type: text_of(field, "contentType"),
                        enabled: !flag(field, "disabled"),
                        extra: Map::new(),
                    })
                })
                .collect();
            fields_body(
                if form {
                    BodyType::Form
                } else {
                    BodyType::Urlencoded
                },
                fields,
            )
        }
        "file" => file_body(
            list(value, "data")
                .find(|f| flag(f, "selected"))
                .or_else(|| list(value, "data").next())
                .and_then(|f| str_of(f, "filePath")),
        ),
        other => {
            import
                .report
                .ignored
                .push(Note::new(location, "body-unsupported").arg("mode", other.to_owned()));
            return None;
        }
    })
}

fn text(value: &Value) -> String {
    str_of(value, "data").unwrap_or_default()
}

fn body_json(body: &Body, headers: &[KeyValue]) -> Value {
    let content = || body.content.clone().unwrap_or_default();
    match body.kind {
        BodyType::None => Value::Null,
        BodyType::Json => json!({"type": "json", "data": content()}),
        BodyType::Xml => json!({"type": "xml", "data": content()}),
        BodyType::Text | BodyType::Html | BodyType::Javascript => {
            json!({"type": "text", "data": content()})
        }
        BodyType::Binary => json!({"type": "file", "data": [{
            "filePath": body.src.clone().unwrap_or_default(),
            "contentType": header(headers, "content-type").unwrap_or_default(),
            "selected": true,
        }]}),
        BodyType::Form | BodyType::Urlencoded => {
            let form = body.kind == BodyType::Form;
            let fields: Vec<Value> = body
                .fields
                .iter()
                .map(|f| {
                    let file = f.kind == Some(FieldType::File);
                    compact(json!({
                        "name": f.name,
                        "type": form.then_some(if file { "file" } else { "text" }),
                        "value": if file { json!([f.src.clone().unwrap_or_default()]) }
                                 else { json!(f.value.clone().unwrap_or_default()) },
                        "contentType": f.content_type,
                        "disabled": (!f.enabled).then_some(true),
                    }))
                })
                .collect();
            json!({"type": if form { "multipart-form" } else { "form-urlencoded" }, "data": fields})
        }
    }
}

/// Un body HTML ou JavaScript n'a pas de type chez Bruno : l'en-tête le porte.
fn typed_headers(headers: &[KeyValue], body: Option<&Body>) -> Vec<KeyValue> {
    let mut out = headers.to_vec();
    if let Some(body) = body
        && matches!(body.kind, BodyType::Html | BodyType::Javascript)
        && header(headers, "content-type").is_none()
    {
        out.push(crate::ir::kv("Content-Type", mime_of(body.kind)));
    }
    out
}

fn read_scripts(value: Option<&Value>, location: &str, import: &mut Import) -> Option<Scripts> {
    let mut pre: Vec<String> = Vec::new();
    let mut post: Vec<String> = Vec::new();
    let mut tests: Vec<String> = Vec::new();
    for script in value.and_then(Value::as_array).into_iter().flatten() {
        let Some(code) = text_of(script, "code") else {
            continue;
        };
        match str_of(script, "type").as_deref() {
            Some("before-request") => pre.push(code),
            Some("after-response") => post.push(code),
            Some("tests") => tests.push(code),
            other => import.report.ignored.push(
                Note::new(location, "item-unsupported").arg("type", other.unwrap_or("script")),
            ),
        }
    }
    let mut after = post.join("\n");
    if !tests.is_empty() {
        if !after.is_empty() && !after.ends_with('\n') {
            after.push('\n');
        }
        after.push_str(TESTS);
        after.push_str(&tests.join("\n"));
    }
    let some = |text: String| (!text.is_empty()).then_some(text);
    let (pre_request, post_response) = (some(pre.join("\n")), some(after));
    (pre_request.is_some() || post_response.is_some()).then(|| Scripts {
        pre_request,
        post_response,
        dialect: Some("bru".into()),
        extra: Map::new(),
    })
}

fn scripts_json(scripts: Option<&Scripts>, location: &str, report: &mut Report) -> Value {
    let Some(scripts) = scripts else {
        return Value::Null;
    };
    let scripts = convert_scripts(scripts, Dialect::Bru, location, report);
    let mut out = Vec::new();
    let mut push = |kind: &str, code: &str| {
        if !code.trim().is_empty() {
            out.push(json!({"type": kind, "code": code}));
        }
    };
    push(
        "before-request",
        scripts.pre_request.as_deref().unwrap_or(""),
    );
    let after = scripts.post_response.as_deref().unwrap_or("");
    let (after, tests) = after.split_once(TESTS).unwrap_or((after, ""));
    push("after-response", after.strip_suffix('\n').unwrap_or(after));
    push("tests", tests);
    if out.is_empty() {
        Value::Null
    } else {
        Value::Array(out)
    }
}

/// Seuls les réglages qui changent l'envoi par rapport aux défauts de Bruno.
fn read_settings(value: Option<&Value>) -> Option<RequestDefaults> {
    let value = value?;
    let number = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .filter(|n| *n > 0)
            .map(|n| n.to_string())
    };
    settings(&[
        ("timeoutMs", number("timeout")),
        (
            "followRedirects",
            (value.get("followRedirects") == Some(&json!(false))).then(|| "false".to_owned()),
        ),
    ])
}

fn settings_json(settings: Option<&RequestDefaults>) -> Value {
    let Some(settings) = settings else {
        return Value::Null;
    };
    let out = compact(json!({
        "timeout": settings.timeout_ms,
        "followRedirects": settings.follow_redirects,
    }));
    if out.as_object().is_some_and(JsonMap::is_empty) {
        Value::Null
    } else {
        out
    }
}

fn read_example(value: &Value, ids: Ids<'_>, import: &mut Import, location: &str) -> Example {
    let empty = json!({});
    let sent = value.get("request");
    let response = value.get("response").unwrap_or(&empty);
    let mut out = Example {
        format: uf_model::collection::FORMAT,
        id: ids(),
        name: text_of(value, "name").unwrap_or_else(|| "Example".to_owned()),
        order: None,
        request: sent.map(|r| {
            let headers: Vec<KeyValue> = list(r, "headers").map(pair).collect();
            RequestOverride {
                method: str_of(r, "method"),
                url: str_of(r, "url"),
                params: list(r, "params").map(pair).collect(),
                body: r
                    .get("body")
                    .and_then(|b| read_body(b, &headers, location, import)),
                headers,
                extra: Map::new(),
            }
        }),
        response: ExampleResponse {
            status: response
                .get("status")
                .and_then(Value::as_u64)
                .and_then(|s| u16::try_from(s).ok())
                .unwrap_or(200),
            headers: list(response, "headers").map(pair).collect(),
            body: response.get("body").and_then(|b| str_of(b, "data")),
            extra: Map::new(),
        },
        extra: Map::new(),
    };
    let base = example_json(&out);
    keep_rest(&mut out.extra, FORMAT, value, &base);
    out
}

fn example_json(example: &Example) -> Value {
    let kind = header(&example.response.headers, "content-type").map(body_type_for);
    let kind = match kind {
        Some(BodyType::Json) => "json",
        Some(BodyType::Xml) => "xml",
        Some(BodyType::Html) => "html",
        _ => "text",
    };
    compact(json!({
        "name": example.name,
        "request": example.request.as_ref().map(|r| compact(json!({
            "method": r.method,
            "url": r.url,
            "headers": pairs_json(&r.headers),
            "params": params_json(&r.params, &[]),
            "body": r.body.as_ref().map(|b| body_json(b, &r.headers)),
        }))),
        "response": compact(json!({
            "status": example.response.status,
            "headers": pairs_json(&example.response.headers),
            "body": example.response.body.as_ref().map(|b| json!({"type": kind, "data": b})),
        })),
    }))
}

/// Élément sans ses restes d'origine, tel que l'écrit l'export.
fn request_json(
    request: &Request,
    examples: &[Example],
    seq: usize,
    location: &str,
    report: &mut Report,
) -> Value {
    let headers = typed_headers(&request.headers, request.body.as_ref());
    let examples: Vec<Value> = examples
        .iter()
        .map(|e| {
            let mut out = example_json(e);
            give_back(&e.extra, FORMAT, &mut out);
            out
        })
        .collect();
    if request.expect.as_ref().is_some_and(|e| !e.is_empty()) {
        lost(report, location, "expect");
    }
    let scripts = scripts_json(request.scripts.as_ref(), location, report);
    compact(json!({
        "info": { "name": request.name, "type": "http", "seq": seq },
        "http": compact(json!({
            "method": request.method,
            "url": full_url(&request.url, &request.params),
            "headers": pairs_json(&headers),
            "params": params_json(&separate_params(&request.url, &request.params), &request.path_params),
            "body": request.body.as_ref().map(|b| body_json(b, &headers)),
            "auth": write_auth_value(request.auth.as_ref(), location, report),
        })),
        "runtime": if scripts.is_null() { Value::Null } else { json!({ "scripts": scripts }) },
        "settings": settings_json(request.settings.as_ref()),
        "examples": if examples.is_empty() { Value::Null } else { Value::Array(examples) },
        "docs": request.docs,
    }))
}

fn folder_request(folder: &Folder, location: &str, report: &mut Report) -> Value {
    let variables = pairs_json(&folder.variables);
    let auth = match &folder.auth {
        // Un dossier hérite sans le dire ; voir `spread_no_auth` pour `none`.
        None | Some(AuthConfig::Inherit | AuthConfig::None) => Value::Null,
        auth => write_auth_value(auth.as_ref(), location, report),
    };
    compact(json!({
        "headers": pairs_json(&folder.headers),
        "auth": auth,
        "variables": variables,
        "scripts": scripts_json(folder.scripts.as_ref(), location, report),
        "settings": match settings_json(folder.settings.as_ref()) {
            Value::Null => Value::Null,
            http => json!({ "http": http }),
        },
    }))
}

fn folder_json(folder: &Folder, seq: usize, location: &str, report: &mut Report) -> Value {
    json!({
        "info": { "name": folder.name.clone().unwrap_or_default(), "type": "folder", "seq": seq },
        "request": folder_request(folder, location, report),
        "docs": folder.docs,
    })
}

fn item_json(item: &ImportItem, seq: usize, path: &str, report: &mut Report) -> Value {
    let location = format!("{path}/{}", item.name());
    match item {
        ImportItem::Folder { folder, children } => {
            let mut out = folder_json(folder, seq, &location, report);
            give_back(&folder.extra, FORMAT, &mut out);
            out["items"] = children
                .iter()
                .enumerate()
                .map(|(i, child)| item_json(child, i + 1, &location, report))
                .collect();
            compact(out)
        }
        ImportItem::Request { request, examples } => {
            let mut out = request_json(request, examples, seq, &location, report);
            give_back(&request.extra, FORMAT, &mut out);
            out
        }
        ImportItem::Live(_) => Value::Null,
        ImportItem::Soap(soap) => {
            let mut out = request_json(&soap_to_request(soap), &[], seq, &location, report);
            give_back(&soap.extra, FORMAT, &mut out);
            out
        }
        ImportItem::Graphql(gql) => {
            let method = match gql.transport {
                uf_model::collection::GraphqlTransport::Get => "GET",
                uf_model::collection::GraphqlTransport::Post => "POST",
            };
            let scripts = scripts_json(gql.scripts.as_ref(), &location, report);
            let mut out = compact(json!({
                "info": { "name": gql.name, "type": "graphql", "seq": seq },
                "graphql": compact(json!({
                    "method": method,
                    "url": gql.url,
                    "headers": pairs_json(&gql.headers),
                    "body": compact(json!({
                        "query": gql.graphql.query,
                        "variables": gql.graphql.variables,
                    })),
                    "auth": write_auth_value(gql.auth.as_ref(), &location, report),
                })),
                "runtime": if scripts.is_null() { Value::Null } else { json!({ "scripts": scripts }) },
                "settings": settings_json(gql.settings.as_ref()),
                "docs": gql.docs,
            }));
            give_back(&gql.extra, FORMAT, &mut out);
            out
        }
    }
}

/// Messages d'une requête WebSocket ou gRPC : un texte, un objet `{type, data}`, ou
/// la liste des variantes `{title, message}`.
fn live_messages(details: &Value) -> Vec<(String, String)> {
    fn text(value: &Value) -> Option<String> {
        match value {
            Value::String(text) => Some(text.clone()),
            Value::Object(_) => str_of(value, "data").or_else(|| text(value.get("message")?)),
            _ => None,
        }
    }
    let found = details.get("message").or_else(|| details.get("messages"));
    let list: Vec<&Value> = match found {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(value) => vec![value],
        None => Vec::new(),
    };
    list.into_iter()
        .enumerate()
        .filter_map(|(at, value)| {
            let name = text_of(value, "title").or_else(|| text_of(value, "name"));
            Some((
                name.unwrap_or_else(|| format!("message-{}", at + 1)),
                text(value).filter(|t| !t.is_empty())?,
            ))
        })
        .collect()
}

fn read_live(
    value: &Value,
    kind: &str,
    name: &str,
    location: &str,
    ids: Ids<'_>,
    import: &mut Import,
) -> Option<ImportItem> {
    let empty = json!({});
    let details = value.get(kind).unwrap_or(&empty);
    let auth = match details.get("auth") {
        None => Some(AuthConfig::None),
        auth => read_auth_value(auth, location, import),
    };
    let runtime = value.get("runtime").unwrap_or(&empty);
    if list(runtime, "scripts").next().is_some() {
        crate::common::lost(&mut import.report, location, "scripts");
    }
    let messages = live_messages(details);
    let mut fields = json!({
        "url": str_of(details, "url").unwrap_or_default(),
        "auth": live::auth(auth.as_ref()),
        "docs": docs(value),
    });
    let protocol = if kind == "grpc" {
        let (service, method) = live::grpc_method(&str_of(details, "method").unwrap_or_default());
        let metadata: Vec<KeyValue> = list(details, "metadata").map(pair).collect();
        let streams = str_of(details, "methodType")
            .is_some_and(|t| t.starts_with("client") || t.starts_with("bidi"));
        fields["service"] = json!(service);
        fields["method"] = json!(method);
        fields["proto"] = json!(text_of(details, "protoFilePath"));
        fields["metadata"] = live::rows(&metadata);
        if streams {
            fields["messages"] = messages.into_iter().map(|(_, text)| text).collect();
        } else {
            fields["message"] = json!(messages.into_iter().next().map(|(_, text)| text));
        }
        live::Protocol::Grpc
    } else {
        let headers: Vec<KeyValue> = list(details, "headers").map(pair).collect();
        fields["headers"] = live::rows(&headers);
        fields["messages"] = messages
            .iter()
            .map(|(name, text)| live::message(name, text))
            .collect();
        live::Protocol::Ws
    };
    live::item(protocol, name, location, fields, ids, import)
}

/// Élément du document (ou du dossier relu en document), enfants compris.
fn read_item(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> Option<ImportItem> {
    let empty = json!({});
    let info = value.get("info").unwrap_or(&empty);
    let name = text_of(info, "name").unwrap_or_else(|| "Untitled".to_owned());
    let location = format!("{path}/{name}");
    // Le type est facultatif : la section présente le dit aussi.
    let kind = str_of(info, "type")
        .or_else(|| str_of(value, "type"))
        .or_else(|| {
            ["http", "graphql", "grpc", "websocket"]
                .into_iter()
                .find(|key| value.get(key).is_some())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "folder".to_owned());
    if kind == "folder" {
        let mut f = folder(ids(), Some(name));
        read_folder(&mut f, value, &location, import);
        let mut original = value.clone();
        if let Some(map) = original.as_object_mut() {
            map.remove("items");
        }
        let base = folder_json(&f, 1, &location, &mut Report::default());
        keep_rest(&mut f.extra, FORMAT, &original, &compact(base));
        let children = read_items(value, &location, ids, import);
        return Some(ImportItem::Folder {
            folder: f,
            children,
        });
    }
    if matches!(kind.as_str(), "websocket" | "grpc") {
        return read_live(value, &kind, &name, &location, ids, import);
    }
    if !matches!(kind.as_str(), "http" | "graphql") {
        import
            .report
            .ignored
            .push(Note::new(&location, "item-unsupported").arg("type", kind));
        return None;
    }
    import.report.imported += 1;
    let details = value.get(&kind).unwrap_or(&empty);
    let method = text_of(details, "method")
        .unwrap_or_else(|| if kind == "http" { "GET" } else { "POST" }.to_owned());
    let url = str_of(details, "url").unwrap_or_default();
    let headers: Vec<KeyValue> = list(details, "headers").map(pair).collect();
    let auth = match details.get("auth") {
        None => Some(AuthConfig::None),
        auth => read_auth_value(auth, &location, import),
    };
    let runtime = value.get("runtime").unwrap_or(&empty);
    let scripts = read_scripts(runtime.get("scripts"), &location, import);
    for key in ["variables", "assertions", "actions"] {
        if list(runtime, key).next().is_some() {
            kept(import, &location, key);
        }
    }
    let body = chosen_body(details, &location, import);
    let request_settings = read_settings(value.get("settings"));
    let docs = docs(value).or_else(|| description(info));
    let mut item = if kind == "graphql" {
        let body = body.unwrap_or(&empty);
        let mut out = graphql_request(
            ids(),
            name,
            &method,
            url,
            str_of(body, "query").unwrap_or_default(),
            str_of(body, "variables"),
        );
        out.headers = headers;
        out.auth = auth;
        out.scripts = scripts;
        out.settings = request_settings;
        out.docs = docs;
        ImportItem::Graphql(out)
    } else {
        let mut out = request(ids(), name, &method.to_uppercase(), url);
        (out.params, out.path_params) = read_params(details);
        out.url = full_url(&out.url, &out.params);
        out.body = body.and_then(|b| read_body(b, &headers, &location, import));
        out.headers = headers;
        out.auth = auth;
        out.scripts = scripts;
        out.settings = request_settings;
        out.docs = docs;
        let examples = list(value, "examples")
            .map(|e| read_example(e, ids, import, &location))
            .collect();
        ImportItem::Request {
            request: out,
            examples,
        }
    };
    let base = item_json(&item, 1, path, &mut Report::default());
    let extra = match &mut item {
        ImportItem::Request { request, .. } => &mut request.extra,
        ImportItem::Graphql(gql) => &mut gql.extra,
        _ => return Some(item),
    };
    keep_rest(extra, FORMAT, value, &base);
    Some(item)
}

fn read_items(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> Vec<ImportItem> {
    let mut items: Vec<&Value> = list(value, "items").collect();
    // Tri stable : un élément sans `seq` garde sa place à la fin.
    items.sort_by(|a, b| {
        let seq = |v: &Value| {
            v.pointer("/info/seq")
                .and_then(Value::as_f64)
                .unwrap_or(f64::MAX)
        };
        seq(a).total_cmp(&seq(b))
    });
    items
        .into_iter()
        .filter_map(|item| read_item(item, path, ids, import))
        .collect()
}

fn read_folder(folder: &mut Folder, value: &Value, location: &str, import: &mut Import) {
    let empty = json!({});
    let defaults = value.get("request").unwrap_or(&empty);
    folder.headers = list(defaults, "headers").map(pair).collect();
    folder.variables = list(defaults, "variables").map(pair).collect();
    folder.auth = read_auth_value(defaults.get("auth"), location, import);
    folder.scripts = read_scripts(defaults.get("scripts"), location, import);
    folder.settings = read_settings(defaults.pointer("/settings/http"));
    folder.docs = docs(value).or_else(|| value.get("info").and_then(description));
}

fn read_environment(value: &Value, ids: Ids<'_>, import: &mut Import) {
    let name = text_of(value, "name").unwrap_or_else(|| "Environment".to_owned());
    let variables = list(value, "variables")
        .map(|v| Variable {
            name: str_of(v, "name").unwrap_or_default(),
            value: variable_value(v.get("value")),
            description: description(v),
            secret: flag(v, "secret"),
            enabled: !flag(v, "disabled"),
            extra: Map::new(),
        })
        .collect();
    for key in ["externalSecrets", "extends", "dotEnvFilePath"] {
        if value.get(key).is_some() {
            import
                .report
                .ignored
                .push(Note::new(&name, "item-unsupported").arg("type", key));
        }
    }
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

fn environment_json(environment: &Environment) -> Value {
    let variables: Vec<Value> = environment
        .variables
        .iter()
        .map(|v| {
            compact(json!({
                "secret": v.secret.then_some(true),
                "name": v.name,
                "value": (!v.secret).then(|| v.value.clone().unwrap_or_default()),
                "description": v.description,
                "disabled": (!v.enabled).then_some(true),
            }))
        })
        .collect();
    compact(json!({ "name": environment.name, "color": environment.color, "variables": variables }))
}

/// Dossier Bruno lu en un seul document : `folder.yml` donne les réglages d'un
/// dossier, les autres fichiers ses requêtes.
fn assemble(root: Value, files: &BTreeMap<String, Vec<u8>>) -> Result<Value, CoreError> {
    fn children(dir: &str, documents: &BTreeMap<String, Value>) -> Vec<Value> {
        let mut out = Vec::new();
        let mut folders: Vec<&str> = Vec::new();
        for (path, document) in documents {
            let parent = dir_name(path);
            if parent == dir {
                if !path.ends_with("folder.yml") && !path.ends_with("folder.yaml") {
                    out.push(document.clone());
                }
                continue;
            }
            let inside = if dir.is_empty() {
                Some(parent)
            } else {
                parent.strip_prefix(dir).and_then(|p| p.strip_prefix('/'))
            };
            if let Some(name) = inside.and_then(|p| p.split('/').next())
                && folders.last() != Some(&name)
            {
                folders.push(name);
            }
        }
        for name in folders {
            let path = if dir.is_empty() {
                name.to_owned()
            } else {
                format!("{dir}/{name}")
            };
            let mut folder = [".yml", ".yaml"]
                .iter()
                .find_map(|ext| documents.get(&format!("{path}/folder{ext}")))
                .cloned()
                .unwrap_or_else(|| json!({}));
            if folder.pointer("/info/name").is_none() {
                folder["info"] = json!({ "name": name, "type": "folder" });
            }
            folder["info"]["type"] = json!("folder");
            folder["items"] = Value::Array(children(&path, documents));
            out.push(folder);
        }
        out
    }
    let mut documents = BTreeMap::new();
    let mut environments = Vec::new();
    for (path, bytes) in files {
        let lower = path.to_ascii_lowercase();
        let name = lower.rsplit('/').next().unwrap_or(&lower);
        if !(name.ends_with(".yml") || name.ends_with(".yaml"))
            || name.starts_with("opencollection.")
        {
            continue;
        }
        let text = String::from_utf8_lossy(bytes);
        let document =
            parse_document(&text).map_err(|e| invalid(FORMAT, format!("{path} : {}", e.code)))?;
        if !document.is_object() {
            continue;
        }
        if lower.starts_with("environments/") {
            environments.push(document);
        } else if document.get("info").is_some() {
            documents.insert(path.clone(), document);
        }
    }
    let mut root = root;
    root["items"] = Value::Array(children("", &documents));
    if !environments.is_empty() {
        if !root.get("config").is_some_and(Value::is_object) {
            root["config"] = json!({});
        }
        root["config"]["environments"] = Value::Array(environments);
    }
    Ok(root)
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let mut value = parse_document(&input.text())?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    if value.get("items").is_none() {
        value = assemble(value, &input.files)?;
    }
    let info = value.get("info").cloned().unwrap_or_default();
    let name = text_of(&info, "name").unwrap_or_else(|| "OpenCollection".to_owned());
    let mut out = Import::new(Format::Opencollection, name, ids());
    let mut root = out.root.clone();
    read_folder(&mut root, &value, "", &mut out);
    out.root = root;
    for environment in value
        .pointer("/config/environments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        read_environment(environment, ids, &mut out);
    }
    for key in ["proxy", "protobuf", "clientCertificates"] {
        if value.pointer(&format!("/config/{key}")).is_some() {
            kept(&mut out, "config", key);
        }
    }
    out.items = read_items(&value, "", ids, &mut out);
    let mut base = root_json(&out, &mut Report::default());
    base["items"] = json!([]);
    base["bundled"] = json!(true);
    // Les environnements vivent dans leurs fichiers.
    base["config"] = json!({ "environments": [] });
    let base = compact(base);
    keep_rest(&mut out.root.extra, FORMAT, &value, &base);
    Ok(out)
}

fn root_json(import: &Import, report: &mut Report) -> Value {
    let environments: Vec<Value> = import.environments.iter().map(environment_json).collect();
    json!({
        "opencollection": VERSION,
        "info": { "name": import.name },
        "config": { "environments": environments },
        "request": folder_request(&import.root, "", report),
        "docs": import.root.docs,
        "bundled": true,
    })
}

/// Bruno n'a pas de dossier « sans auth » : le réglage descend sur les requêtes
/// qui en héritent, sinon elles enverraient l'auth d'au-dessus.
fn spread_no_auth(items: &mut [ImportItem], none: bool) {
    let own = |auth: &mut Option<AuthConfig>| {
        if none && auth.as_ref().is_none_or(AuthConfig::is_inherit) {
            *auth = Some(AuthConfig::None);
        }
    };
    for item in items {
        match item {
            ImportItem::Folder { folder, children } => {
                let none = match &folder.auth {
                    None | Some(AuthConfig::Inherit) => none,
                    Some(auth) => auth.is_none(),
                };
                spread_no_auth(children, none);
            }
            ImportItem::Request { request, .. } => own(&mut request.auth),
            ImportItem::Graphql(gql) => own(&mut gql.auth),
            ImportItem::Soap(_) | ImportItem::Live(_) => {}
        }
    }
}

/// Fichier `<nom>.opencollection.yml`, que Bruno importe tel quel.
pub fn export(import: &Import) -> Export {
    let mut report = Report::default();
    let mut out = root_json(import, &mut report);
    give_back(&import.root.extra, FORMAT, &mut out);
    let mut items = import.items.clone();
    spread_no_auth(&mut items, false);
    out["items"] = items
        .iter()
        .enumerate()
        .map(|(i, item)| item_json(item, i + 1, "", &mut report))
        .collect();
    let mut out = compact(out);
    // Les sections sans contenu n'apportent rien.
    if let Value::Object(map) = &mut out {
        map.retain(|key, value| {
            !(matches!(key.as_str(), "config" | "request")
                && value
                    .as_object()
                    .is_some_and(|m| m.values().all(|v| v.as_array().is_some_and(Vec::is_empty))))
        });
    }
    let name = uf_model::slug::slugify(&import.name);
    Export {
        files: vec![(format!("{name}.opencollection.yml"), to_yaml(&out))],
        report,
    }
}
