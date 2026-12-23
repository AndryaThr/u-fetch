//! Postman (plan 22) : collections v2.0/v2.1, environnements et globales → IR ;
//! IR → collection v2.1. Ce que l'IR ne représente pas (scripts, ids, réglages
//! Postman, auth sans équivalent) reste sous `ext.postman` et revient à l'export.

use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, Example, ExampleResponse, FieldType, FormField,
    GraphqlBody, GraphqlRequest, GraphqlTransport, KeyValue, RequestOverride, Scripts, Variable,
};
use uf_model::node::Map;

use crate::common::{
    AuthRule, Export, full_url, header as header_value, listed_params, lost, other_auth, read_auth,
    rule, scalar_text, soap_to_request, url_following, write_auth,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, Report, body_type_for, folder, get_ext, invalid,
    put_ext, request, text_body,
};
use crate::scripts::{Dialect, convert_scripts};

const FORMAT: &str = "postman";
pub const SCHEMA_V21: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";

/// Détection : schéma v2.x, ou `info._postman_id` avec `item`.
pub fn detect(value: &Value) -> bool {
    let schema = value
        .pointer("/info/schema")
        .and_then(Value::as_str)
        .unwrap_or("");
    schema.contains("schema.getpostman.com")
        || value.pointer("/info/_postman_id").is_some() && value.get("item").is_some()
}

/// Détection d'un environnement ou de globales exportés.
pub fn detect_environment(value: &Value) -> bool {
    value.get("_postman_variable_scope").is_some() && value.get("values").is_some()
}

fn text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn str_of(value: &Value, key: &str) -> Option<String> {
    text(value.get(key))
}

/// Description : chaîne, ou `{ content, type }`.
fn description(value: &Value) -> Option<String> {
    match value.get("description")? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Object(map) => text(map.get("content")).filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// Copie de l'objet sans les clés connues : ce qui reste part dans `ext.postman`.
fn rest(value: &Value, known: &[&str]) -> JsonMap<String, Value> {
    value
        .as_object()
        .map(|map| {
            map.iter()
                .filter(|(k, _)| !known.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn disabled(value: &Value) -> bool {
    value
        .get("disabled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn pairs(values: Option<&Value>) -> Vec<KeyValue> {
    values
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| v.is_object())
        .map(|v| KeyValue {
            name: str_of(v, "key").unwrap_or_default(),
            value: str_of(v, "value"),
            enabled: !disabled(v),
            description: description(v),
            extra: Map::new(),
        })
        .collect()
}

const USER: &[crate::common::Field] =
    &[("username", "username", &[]), ("password", "password", &[])];
const AUTHS: &[AuthRule] = &[
    rule("basic", "basic", USER),
    rule("digest", "digest", USER),
    rule("bearer", "bearer", &[("token", "token", &[])]),
    rule(
        "apikey",
        "apikey",
        &[
            ("key", "key", &[]),
            ("value", "value", &[]),
            ("in", "in", &[("header", "header")]),
        ],
    ),
    rule(
        "oauth2",
        "oauth2",
        &[
            (
                "grant_type",
                "grant",
                &[("password_credentials", "password")],
            ),
            ("pkce", "pkce", &[]),
            ("authUrl", "authUrl", &[]),
            ("accessTokenUrl", "tokenUrl", &[]),
            ("clientId", "clientId", &[]),
            ("clientSecret", "clientSecret", &[]),
            ("scope", "scope", &[]),
            ("audience", "audience", &[]),
            ("username", "username", &[]),
            ("password", "password", &[]),
            ("redirect_uri", "redirectUri", &[]),
            ("tokenName", "tokenName", &[]),
            ("accessToken", "accessToken", &[]),
            ("refreshToken", "refreshToken", &[]),
            ("addTokenTo", "addTo", &[("queryParams", "query")]),
            ("client_authentication", "clientAuth", &[]),
        ],
    ),
    rule(
        "oauth1",
        "oauth1",
        &[
            ("consumerKey", "consumerKey", &[]),
            ("consumerSecret", "consumerSecret", &[]),
            ("token", "token", &[]),
            ("tokenSecret", "tokenSecret", &[]),
            ("signatureMethod", "signatureMethod", &[]),
            ("privateKey", "privateKey", &[]),
            ("realm", "realm", &[]),
            (
                "addParamsToHeader",
                "addTo",
                &[("true", "header"), ("false", "query")],
            ),
        ],
    ),
    rule(
        "awsv4",
        "awsv4",
        &[
            ("accessKey", "accessKey", &[]),
            ("secretKey", "secretKey", &[]),
            ("sessionToken", "sessionToken", &[]),
            ("region", "region", &[]),
            ("service", "service", &[]),
        ],
    ),
    rule(
        "ntlm",
        "ntlm",
        &[
            ("username", "username", &[]),
            ("password", "password", &[]),
            ("domain", "domain", &[]),
            ("workstation", "workstation", &[]),
        ],
    ),
    rule(
        "hawk",
        "hawk",
        &[
            ("authId", "id", &[]),
            ("authKey", "key", &[]),
            ("algorithm", "algorithm", &[]),
            ("extraData", "ext", &[]),
            ("app", "app", &[]),
            ("delegation", "dlg", &[]),
        ],
    ),
    rule(
        "edgegrid",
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
        "asap",
        "asap",
        &[
            ("alg", "algorithm", &[]),
            ("iss", "issuer", &[]),
            ("aud", "audience", &[]),
            ("kid", "keyId", &[]),
            ("privateKey", "privateKey", &[]),
        ],
    ),
    rule(
        "jwt",
        "jwt",
        &[
            ("algorithm", "algorithm", &[]),
            ("secret", "secret", &[]),
            ("isSecretBase64Encoded", "secretBase64", &[]),
            ("privateKey", "privateKey", &[]),
            ("payload", "payload", &[]),
            ("headerPrefix", "headerPrefix", &[]),
            ("addTokenTo", "addTo", &[("queryParam", "query")]),
        ],
    ),
];
/// Flux OAuth 2 où Postman mêle le PKCE au type.
const PKCE_GRANT: &str = "authorization_code_with_pkce";
/// Paramètres d'auth sans équivalent, rendus à l'export.
const AUTH_REST: &str = "$rest";

/// Paramètres d'auth en objet : `[{key, value}]` (v2.1) ou `{key: value}` (v2.0).
fn auth_params(params: Option<&Value>) -> JsonMap<String, Value> {
    match params {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|p| Some((str_of(p, "key")?, p.get("value")?.clone())))
            .collect(),
        Some(Value::Object(map)) => map.clone(),
        _ => JsonMap::new(),
    }
}

/// Paramètres écrits pour une auth du modèle.
fn auth_written(
    auth: &AuthConfig,
    location: &str,
    report: &mut Report,
) -> Option<(&'static str, JsonMap<String, Value>)> {
    let (kind, value) = write_auth(AUTHS, auth, location, report)?;
    let Value::Object(mut params) = value else {
        return None;
    };
    if params.remove("pkce") == Some(json!(true))
        && params
            .get("grant_type")
            .is_none_or(|g| g == "authorization_code")
    {
        params.insert("grant_type".into(), json!(PKCE_GRANT));
    }
    if kind == "oauth1"
        && let Some(place) = params.get_mut("addParamsToHeader")
    {
        *place = json!(*place == json!("true") || *place == json!("header"));
    }
    Some((kind, params))
}

/// Auth Postman → modèle, et ce que le modèle n'en représente pas. Un type sans
/// équivalent garde l'objet d'origine.
fn auth(value: &Value, location: &str, import: &mut Import) -> (Option<AuthConfig>, Option<Value>) {
    let kind = value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("noauth");
    if kind == "noauth" {
        return (Some(AuthConfig::None), None);
    }
    let params = auth_params(value.get(kind));
    let mut read = params.clone();
    if kind == "oauth2" {
        if read.get("grant_type").and_then(Value::as_str) == Some(PKCE_GRANT) {
            read.insert("grant_type".into(), json!("authorization_code"));
            read.insert("pkce".into(), json!(true));
        }
        // Postman envoie par défaut le client dans l'en-tête.
        read.entry("client_authentication")
            .or_insert_with(|| json!("header"));
    }
    if read
        .get("addParamsToHeader")
        .is_some_and(|v| !matches!(scalar_text(v).as_str(), "true" | "false"))
    {
        read.remove("addParamsToHeader");
    }
    let Some(config) = read_auth(AUTHS, kind, &Value::Object(read)) else {
        let mut config = other_auth(FORMAT, kind, value, location, import);
        if let AuthConfig::Other(map) = &mut config {
            map.take("ext");
        }
        return (Some(config), Some(value.clone()));
    };
    let written = auth_written(&config, "", &mut Report::default())
        .map(|(_, p)| p)
        .unwrap_or_default();
    let rest: Vec<Value> = params
        .iter()
        .filter(|(key, value)| {
            written
                .get(*key)
                .is_none_or(|new| scalar_text(new) != scalar_text(value))
        })
        .map(|(key, value)| json!({ "key": key, "value": value }))
        .collect();
    (
        Some(config),
        (!rest.is_empty()).then(|| json!({ AUTH_REST: rest })),
    )
}

fn auth_to_json(
    auth: &AuthConfig,
    original: Option<Value>,
    location: &str,
    report: &mut Report,
) -> Option<Value> {
    match auth {
        AuthConfig::Inherit => return None,
        AuthConfig::None => return Some(json!({"type": "noauth"})),
        _ => {}
    }
    let whole = |v: &Value| v.get("type").and_then(Value::as_str) == Some(auth.kind_code());
    let Some((kind, mut params)) = auth_written(auth, location, report) else {
        if let Some(original) = original.filter(whole) {
            return Some(original);
        }
        report
            .ignored
            .push(Note::new(location, "lost-auth").arg("type", auth.kind_code().to_owned()));
        return Some(json!({"type": "noauth"}));
    };
    // Collections importées avant que ces types soient lus : tout est dans `ext`.
    if original.as_ref().is_some_and(whole) && params.is_empty() {
        return original;
    }
    if let Some(Value::Array(rest)) = original.as_ref().and_then(|o| o.get(AUTH_REST)) {
        for entry in rest {
            if let (Some(key), Some(value)) = (str_of(entry, "key"), entry.get("value")) {
                params.entry(key).or_insert_with(|| value.clone());
            }
        }
    }
    let params: Vec<Value> = params
        .into_iter()
        .map(|(key, value)| {
            let kind = match &value {
                Value::Bool(_) => "boolean",
                Value::String(_) => "string",
                _ => "any",
            };
            json!({ "key": key, "value": value, "type": kind })
        })
        .collect();
    Some(json!({ "type": kind, kind: params }))
}

/// URL : `raw`, ou reconstruite depuis `protocol/host/port/path/query`.
fn url_raw(url: Option<&Value>) -> String {
    match url {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(map)) => {
            if let Some(raw) = text(map.get("raw")) {
                return raw;
            }
            let join = |key: &str, sep: &str| match map.get(key) {
                Some(Value::Array(parts)) => parts
                    .iter()
                    .filter_map(|p| text(Some(p)).or_else(|| str_of(p, "value")))
                    .collect::<Vec<_>>()
                    .join(sep),
                Some(other) => text(Some(other)).unwrap_or_default(),
                None => String::new(),
            };
            let mut out = String::new();
            if let Some(protocol) = text(map.get("protocol")) {
                out.push_str(&protocol);
                out.push_str("://");
            }
            out.push_str(&join("host", "."));
            if let Some(port) = text(map.get("port")) {
                out.push(':');
                out.push_str(&port);
            }
            let path = join("path", "/");
            if !path.is_empty() {
                out.push('/');
                out.push_str(&path);
            }
            let query: Vec<String> = pairs(map.get("query"))
                .into_iter()
                .filter(|q| q.enabled)
                .map(|q| match q.value {
                    Some(v) => format!("{}={v}", q.name),
                    None => q.name,
                })
                .collect();
            if !query.is_empty() {
                out.push('?');
                out.push_str(&query.join("&"));
            }
            out
        }
        _ => String::new(),
    }
}

/// URL Postman décomposée, telle que l'écrit Postman.
fn url_to_json(raw: &str, params: &[KeyValue], path_params: &[KeyValue]) -> Value {
    let params = &listed_params(raw, params);
    let raw = &full_url(raw, params);
    let mut url = JsonMap::new();
    url.insert("raw".into(), json!(raw));
    let before_query = raw.split(['?', '#']).next().unwrap_or("");
    let (protocol, rest) = match before_query.split_once("://") {
        Some((p, r)) => (Some(p), r),
        None => (None, before_query),
    };
    if let Some(protocol) = protocol {
        url.insert("protocol".into(), json!(protocol));
    }
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) => (a, Some(p)),
        None => (rest, None),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (h, Some(p)),
        _ => (authority, None),
    };
    if !host.is_empty() {
        url.insert(
            "host".into(),
            Value::Array(host.split('.').map(|h| json!(h)).collect()),
        );
    }
    if let Some(port) = port {
        url.insert("port".into(), json!(port));
    }
    if let Some(path) = path {
        url.insert(
            "path".into(),
            Value::Array(path.split('/').map(|p| json!(p)).collect()),
        );
    }
    let entries = |items: &[KeyValue]| -> Value {
        Value::Array(
            items
                .iter()
                .map(|p| {
                    let mut out = JsonMap::new();
                    out.insert("key".into(), json!(p.name));
                    out.insert(
                        "value".into(),
                        p.value.clone().map_or(Value::Null, Value::String),
                    );
                    if let Some(d) = &p.description {
                        out.insert("description".into(), json!(d));
                    }
                    if !p.enabled {
                        out.insert("disabled".into(), json!(true));
                    }
                    Value::Object(out)
                })
                .collect(),
        )
    };
    if !params.is_empty() {
        url.insert("query".into(), entries(params));
    }
    if !path_params.is_empty() {
        url.insert("variable".into(), entries(path_params));
    }
    Value::Object(url)
}

fn language_type(language: &str) -> Option<BodyType> {
    Some(match language {
        "json" => BodyType::Json,
        "xml" => BodyType::Xml,
        "html" => BodyType::Html,
        "javascript" => BodyType::Javascript,
        "text" => BodyType::Text,
        _ => return None,
    })
}

fn body(value: &Value, headers: &[KeyValue], location: &str, import: &mut Import) -> Option<Body> {
    let mode = value.get("mode").and_then(Value::as_str)?;
    Some(match mode {
        "raw" => {
            let raw = str_of(value, "raw").unwrap_or_default();
            let language = value
                .pointer("/options/raw/language")
                .and_then(Value::as_str)
                .and_then(language_type);
            let kind = language.unwrap_or_else(|| {
                header_value(headers, "content-type").map_or(BodyType::Text, body_type_for)
            });
            text_body(kind, raw)
        }
        "urlencoded" | "formdata" => {
            let fields = value
                .get(mode)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|field| {
                    let file = field.get("type").and_then(Value::as_str) == Some("file");
                    let src = match field.get("src") {
                        Some(Value::Array(list)) => list.first().and_then(|v| text(Some(v))),
                        other => text(other),
                    };
                    FormField {
                        name: str_of(field, "key").unwrap_or_default(),
                        kind: (mode == "formdata").then_some(if file {
                            FieldType::File
                        } else {
                            FieldType::Text
                        }),
                        value: if file { None } else { str_of(field, "value") },
                        src: if file { src } else { None },
                        content_type: str_of(field, "contentType"),
                        enabled: !disabled(field),
                        extra: Map::new(),
                    }
                })
                .collect();
            Body {
                kind: if mode == "formdata" {
                    BodyType::Form
                } else {
                    BodyType::Urlencoded
                },
                content: None,
                src: None,
                fields,
                extra: Map::new(),
            }
        }
        "file" => Body {
            kind: BodyType::Binary,
            content: None,
            src: value.pointer("/file/src").and_then(|v| text(Some(v))),
            fields: Vec::new(),
            extra: Map::new(),
        },
        other => {
            import
                .report
                .ignored
                .push(Note::new(location, "body-unsupported").arg("mode", other.to_owned()));
            return None;
        }
    })
}

fn body_to_json(body: &Body) -> Option<Value> {
    let language = |kind: BodyType| match kind {
        BodyType::Json => Some("json"),
        BodyType::Xml => Some("xml"),
        BodyType::Html => Some("html"),
        BodyType::Javascript => Some("javascript"),
        BodyType::Text => Some("text"),
        _ => None,
    };
    Some(match body.kind {
        BodyType::None => return None,
        BodyType::Binary => json!({"mode": "file", "file": {"src": body.src}}),
        BodyType::Form | BodyType::Urlencoded => {
            let form = body.kind == BodyType::Form;
            let fields: Vec<Value> = body
                .fields
                .iter()
                .map(|f| {
                    let mut out = JsonMap::new();
                    out.insert("key".into(), json!(f.name));
                    let file = f.kind == Some(FieldType::File);
                    if file {
                        out.insert("src".into(), json!(f.src));
                    } else if let Some(value) = &f.value {
                        out.insert("value".into(), json!(value));
                    }
                    if form {
                        out.insert("type".into(), json!(if file { "file" } else { "text" }));
                    }
                    if let Some(ct) = &f.content_type {
                        out.insert("contentType".into(), json!(ct));
                    }
                    if !f.enabled {
                        out.insert("disabled".into(), json!(true));
                    }
                    Value::Object(out)
                })
                .collect();
            let mode = if form { "formdata" } else { "urlencoded" };
            json!({"mode": mode, mode: fields})
        }
        kind => {
            let mut out = json!({"mode": "raw", "raw": body.content.clone().unwrap_or_default()});
            if let Some(language) = language(kind).filter(|l| *l != "text") {
                out["options"] = json!({"raw": {"language": language}});
            }
            out
        }
    })
}

/// Champs d'un `item` Postman que l'IR représente. Sous `ext.postman`, les clés
/// `$request`, `$body` et `$auth` portent le reste de ces objets (jamais une clé
/// Postman : elles ne commencent pas par `$`).
const ITEM_KNOWN: &[&str] = &["name", "request", "response", "item", "description", "auth"];
const REQUEST_KNOWN: &[&str] = &["method", "header", "url", "body", "auth", "description"];
const BODY_KNOWN: &[&str] = &["mode", "raw", "urlencoded", "formdata", "file", "graphql"];
const RESPONSE_KNOWN: &[&str] = &["name", "code", "header", "body"];

fn example(value: &Value, ids: Ids<'_>) -> Example {
    let mut extra = Map::new();
    let original = value.get("originalRequest");
    let request = original.map(|r| RequestOverride {
        method: str_of(r, "method"),
        url: Some(url_raw(r.get("url"))),
        params: Vec::new(),
        headers: Vec::new(),
        body: None,
        extra: Map::new(),
    });
    put_ext(
        &mut extra,
        FORMAT,
        Value::Object(rest(value, RESPONSE_KNOWN)),
    );
    Example {
        format: uf_model::collection::FORMAT,
        id: ids(),
        name: str_of(value, "name").unwrap_or_else(|| "Example".to_owned()),
        order: None,
        request,
        response: ExampleResponse {
            status: value
                .get("code")
                .and_then(Value::as_u64)
                .and_then(|c| u16::try_from(c).ok())
                .unwrap_or(200),
            headers: pairs(value.get("header")),
            body: str_of(value, "body"),
            extra: Map::new(),
        },
        extra,
    }
}

/// Scripts Postman d'un objet (`event`) : `prerequest` → `preRequest`, `test` →
/// `postResponse`. L'entrée reprise reste dans `ext` sans `exec` (ses autres
/// champs reviennent à l'export) ; une entrée illisible reste entière.
fn take_scripts(ext: &mut JsonMap<String, Value>) -> Option<Scripts> {
    let Some(Value::Array(events)) = ext.get_mut("event") else {
        return None;
    };
    let mut pre = None;
    let mut post = None;
    for event in events.iter_mut() {
        let slot = match event.get("listen").and_then(Value::as_str) {
            Some("prerequest") => &mut pre,
            Some("test") => &mut post,
            _ => continue,
        };
        let Some(script) = event.get_mut("script").and_then(Value::as_object_mut) else {
            continue;
        };
        if script.contains_key(SCRIPT_TEXT) || slot.is_some() && script.contains_key("exec") {
            continue;
        }
        let code = match script.get("exec") {
            Some(Value::Array(lines))
                if !lines.is_empty()
                    && lines
                        .iter()
                        .all(|l| l.as_str().is_some_and(|s| !s.contains('\n'))) =>
            {
                lines
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            Some(Value::String(text)) => {
                let text = text.clone();
                script.insert(SCRIPT_TEXT.into(), json!(true));
                text
            }
            None => {
                script.insert(SCRIPT_NONE.into(), json!(true));
                continue;
            }
            _ => continue,
        };
        script.remove("exec");
        *slot = Some(code);
    }
    (pre.is_some() || post.is_some()).then(|| Scripts {
        pre_request: pre,
        post_response: post,
        dialect: None,
        extra: Map::new(),
    })
}

/// Marque un `exec` d'origine écrit en une seule chaîne (et non en lignes).
const SCRIPT_TEXT: &str = "$text";

/// Marque une entrée sans code d'origine : son absence n'est pas une suppression.
const SCRIPT_NONE: &str = "$none";

/// Inverse de [`take_scripts`] : remet le code dans les entrées `event` (ou en crée).
fn put_scripts(
    ext: &mut JsonMap<String, Value>,
    scripts: Option<&Scripts>,
    location: &str,
    report: &mut Report,
) {
    let scripts = scripts.map(|s| convert_scripts(s, Dialect::Pm, location, report));
    let had = ext.contains_key("event");
    let mut events = match ext.remove("event") {
        Some(Value::Array(events)) => events,
        Some(other) => {
            ext.insert("event".into(), other);
            return;
        }
        None => Vec::new(),
    };
    let mut pending = [
        (
            "prerequest",
            scripts.as_ref().and_then(|s| s.pre_request.clone()),
        ),
        (
            "test",
            scripts.as_ref().and_then(|s| s.post_response.clone()),
        ),
    ];
    let mut placed = [false, false];
    events.retain_mut(|event| {
        let Some(index) = (match event.get("listen").and_then(Value::as_str) {
            Some("prerequest") => Some(0),
            Some("test") => Some(1),
            _ => None,
        }) else {
            return true;
        };
        let Some(script) = event.get_mut("script").and_then(Value::as_object_mut) else {
            return true;
        };
        if script.remove(SCRIPT_NONE).is_some() || script.contains_key("exec") || placed[index] {
            return true;
        }
        placed[index] = true;
        match pending[index].1.take() {
            Some(code) => {
                let exec = if script.remove(SCRIPT_TEXT).is_some() {
                    json!(code)
                } else {
                    json!(code.split('\n').collect::<Vec<_>>())
                };
                script.insert("exec".into(), exec);
                true
            }
            // Script retiré dans u-fetch : l'entrée disparaît.
            None => false,
        }
    });
    for (listen, code) in pending {
        if let Some(code) = code {
            events.push(json!({
                "listen": listen,
                "script": { "type": "text/javascript", "exec": code.split('\n').collect::<Vec<_>>() },
            }));
        }
    }
    if had || !events.is_empty() {
        ext.insert("event".into(), Value::Array(events));
    }
}

/// Note `scripts-kept` s'il reste dans `event` un script non repris (autre
/// phase, format inconnu, requête SOAP) : gardé pour l'export, jamais exécuté.
fn note_scripts(ext: &JsonMap<String, Value>, location: &str, import: &mut Import) {
    let left = ext
        .get("event")
        .and_then(Value::as_array)
        .is_some_and(|events| {
            events
                .iter()
                .any(|e| e.get("script").and_then(|s| s.get("exec")).is_some())
        });
    if left {
        import
            .report
            .approximations
            .push(Note::new(location, "scripts-kept"));
    }
}

fn item(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> ImportItem {
    let name = str_of(value, "name").unwrap_or_else(|| "Untitled".to_owned());
    let location = format!("{path}/{name}");
    let mut ext = rest(value, ITEM_KNOWN);
    if let Some(children) = value.get("item").and_then(Value::as_array) {
        let mut folder = folder(ids(), Some(name));
        folder.docs = description(value);
        if let Some(a) = value.get("auth") {
            let (config, original) = auth(a, &location, import);
            folder.auth = config;
            if let Some(original) = original {
                ext.insert("$auth".into(), original);
            }
        }
        folder.scripts = take_scripts(&mut ext);
        note_scripts(&ext, &location, import);
        put_ext(&mut folder.extra, FORMAT, Value::Object(ext));
        let children = children
            .iter()
            .map(|child| item(child, &location, ids, import))
            .collect();
        return ImportItem::Folder { folder, children };
    }
    import.report.imported += 1;
    let empty = Value::Object(JsonMap::new());
    let req = match value.get("request") {
        Some(Value::String(url)) => &json!({"method": "GET", "url": url}),
        Some(r) => r,
        None => &empty,
    };
    let method = str_of(req, "method")
        .unwrap_or_else(|| "GET".to_owned())
        .to_uppercase();
    let url = url_raw(req.get("url"));
    let url_object = req.get("url").filter(|u| u.is_object());
    let headers = pairs(req.get("header"));
    let docs = description(value).or_else(|| description(req));
    let (auth_config, original_auth) = match req.get("auth") {
        Some(a) => auth(a, &location, import),
        None => (None, None),
    };
    if let Some(original) = original_auth {
        ext.insert("$auth".into(), original);
    }
    let request_rest = rest(req, REQUEST_KNOWN);
    if !request_rest.is_empty() {
        ext.insert("$request".into(), Value::Object(request_rest));
    }
    let body_value = req.get("body").filter(|b| b.is_object());
    if let Some(body_rest) = body_value.map(|b| {
        let mut r = rest(b, BODY_KNOWN);
        // La langue du body raw est portée par le type de body.
        if let Some(Value::Object(options)) = r.get_mut("options") {
            if let Some(Value::Object(raw)) = options.get_mut("raw") {
                raw.remove("language");
                if raw.is_empty() {
                    options.remove("raw");
                }
            }
            if options.is_empty() {
                r.remove("options");
            }
        }
        r
    }) && !body_rest.is_empty()
    {
        ext.insert("$body".into(), Value::Object(body_rest));
    }
    if body_value
        .and_then(|b| b.get("mode"))
        .and_then(Value::as_str)
        == Some("graphql")
    {
        let gql = body_value
            .and_then(|b| b.get("graphql"))
            .cloned()
            .unwrap_or_default();
        let scripts = take_scripts(&mut ext);
        note_scripts(&ext, &location, import);
        let mut extra = Map::new();
        put_ext(&mut extra, FORMAT, Value::Object(ext));
        return ImportItem::Graphql(GraphqlRequest {
            format: uf_model::collection::FORMAT,
            id: ids(),
            name,
            order: None,
            url,
            schema: None,
            transport: if method == "GET" {
                GraphqlTransport::Get
            } else {
                GraphqlTransport::Post
            },
            operation_name: None,
            graphql: GraphqlBody::new(
                str_of(&gql, "query").unwrap_or_default(),
                str_of(&gql, "variables").filter(|v| !v.trim().is_empty()),
            ),
            headers,
            auth: auth_config,
            scripts,
            settings: None,
            expect: None,
            docs,
            extra,
        });
    }

    let body = body_value.and_then(|b| body(b, &headers, &location, import));
    if body.is_none()
        && let Some(original) = body_value
    {
        // Mode inconnu : le body d'origine revient tel quel à l'export.
        ext.insert("$body".into(), original.clone());
    }
    // Postman n'envoie que la liste, quand il y en a une : l'URL la suit.
    let query = url_object
        .and_then(|u| u.get("query"))
        .filter(|q| q.is_array());
    let params = pairs(query);
    let url = match query {
        Some(_) => url_following(&url, &params),
        None => url,
    };
    let params = listed_params(&url, &params);
    let mut out = request(ids(), name, &method, url);
    out.params = params;
    out.path_params = pairs(url_object.and_then(|u| u.get("variable")));
    out.headers = headers;
    out.body = body;
    out.auth = auth_config;
    out.docs = docs;
    out.scripts = take_scripts(&mut ext);
    note_scripts(&ext, &location, import);
    put_ext(&mut out.extra, FORMAT, Value::Object(ext));
    let examples = value
        .get("response")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|r| example(r, ids))
        .collect();
    ImportItem::Request {
        request: out,
        examples,
    }
}

fn variables(values: Option<&Value>) -> Vec<KeyValue> {
    pairs(values)
}

pub(crate) fn environment(value: &Value, ids: Ids<'_>, import: &mut Import) {
    let variables = value
        .get("values")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| Variable {
            name: str_of(v, "key").unwrap_or_default(),
            value: str_of(v, "value"),
            description: description(v),
            secret: v.get("type").and_then(Value::as_str) == Some("secret"),
            enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            extra: Map::new(),
        })
        .collect();
    let name = str_of(value, "name").unwrap_or_else(|| "Postman".to_owned());
    import.push_environment(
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

fn parse_json(input: &Input) -> Result<Value, CoreError> {
    serde_json::from_str(&input.text()).map_err(|error| invalid(FORMAT, error.to_string()))
}

/// Importe une collection, un environnement ou des globales Postman.
pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let value = parse_json(input)?;
    if detect_environment(&value) {
        let name = str_of(&value, "name").unwrap_or_else(|| "Postman".to_owned());
        let mut out = Import::new(Format::PostmanEnvironment, name, ids());
        environment(&value, ids, &mut out);
        return Ok(out);
    }
    if crate::postman_v1::detect(&value) {
        return Ok(read(&crate::postman_v1::to_v21(&value), ids));
    }
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    Ok(read(&value, ids))
}

/// Collection v2.x déjà reconnue.
pub(crate) fn read(value: &Value, ids: Ids<'_>) -> Import {
    let info = value.get("info").cloned().unwrap_or_default();
    let name = str_of(&info, "name").unwrap_or_else(|| "Postman".to_owned());
    let mut out = Import::new(Format::Postman, name, ids());
    out.root.docs = description(&info);
    out.root.variables = variables(value.get("variable"));
    let mut root_ext = rest(value, &["info", "item", "variable", "auth"]);
    if let Some(a) = value.get("auth") {
        let (config, original) = auth(a, "", &mut out);
        out.root.auth = config;
        if let Some(original) = original {
            root_ext.insert("$auth".into(), original);
        }
    }
    let info_rest = rest(&info, &["name", "description", "schema"]);
    if !info_rest.is_empty() {
        root_ext.insert("info".into(), Value::Object(info_rest));
    }
    out.root.scripts = take_scripts(&mut root_ext);
    note_scripts(&root_ext, "", &mut out);
    put_ext(&mut out.root.extra, FORMAT, Value::Object(root_ext));
    let items = value
        .get("item")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    out.items = items.iter().map(|i| item(i, "", ids, &mut out)).collect();
    out
}

fn ext_object(extra: &Map) -> JsonMap<String, Value> {
    match get_ext(extra, FORMAT) {
        Some(Value::Object(map)) => map,
        _ => JsonMap::new(),
    }
}

fn header_json(headers: &[KeyValue]) -> Value {
    Value::Array(
        headers
            .iter()
            .map(|h| {
                let mut out = JsonMap::new();
                out.insert("key".into(), json!(h.name));
                out.insert(
                    "value".into(),
                    h.value.clone().map_or(Value::Null, Value::String),
                );
                if let Some(d) = &h.description {
                    out.insert("description".into(), json!(d));
                }
                if !h.enabled {
                    out.insert("disabled".into(), json!(true));
                }
                Value::Object(out)
            })
            .collect(),
    )
}

fn insert_some(map: &mut JsonMap<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        map.insert(key.to_owned(), value);
    }
}

fn request_json(
    method: &str,
    url: Value,
    headers: Value,
    body: Option<Value>,
    auth: Option<Value>,
    request_ext: Option<Value>,
) -> Value {
    let mut out = JsonMap::new();
    insert_some(&mut out, "auth", auth);
    out.insert("method".into(), json!(method));
    out.insert("header".into(), headers);
    insert_some(&mut out, "body", body);
    out.insert("url".into(), url);
    if let Some(Value::Object(rest)) = request_ext {
        out.extend(rest);
    }
    Value::Object(out)
}

fn merge_body(body: Option<Value>, ext: Option<Value>) -> Option<Value> {
    match (body, ext) {
        (Some(Value::Object(mut body)), Some(Value::Object(ext))) => {
            for (key, value) in ext {
                if key == "options"
                    && let (Some(Value::Object(current)), Value::Object(extra)) =
                        (body.get_mut("options"), &value)
                {
                    current.extend(extra.clone());
                    continue;
                }
                body.insert(key, value);
            }
            Some(Value::Object(body))
        }
        // Body sans mode reconnu : rendu tel qu'importé.
        (None, Some(ext)) => Some(ext),
        (body, _) => body,
    }
}

fn export_item(item: &ImportItem, path: &str, report: &mut Report) -> Value {
    let location = &format!("{path}/{}", item.name());
    let mut out = JsonMap::new();
    out.insert("name".into(), json!(item.name()));
    match item {
        ImportItem::Folder { folder, children } => {
            let mut ext = ext_object(&folder.extra);
            put_scripts(&mut ext, folder.scripts.as_ref(), location, report);
            if !folder.headers.is_empty() || !folder.variables.is_empty() {
                lost(report, location, "folder");
            }
            insert_some(
                &mut out,
                "description",
                folder.docs.clone().map(Value::String),
            );
            out.insert(
                "item".into(),
                Value::Array(
                    children
                        .iter()
                        .map(|c| export_item(c, location, report))
                        .collect(),
                ),
            );
            insert_some(
                &mut out,
                "auth",
                folder
                    .auth
                    .as_ref()
                    .and_then(|a| auth_to_json(a, ext.remove("$auth"), location, report)),
            );
            out.extend(ext);
        }
        ImportItem::Request { request, examples } => {
            let mut ext = ext_object(&request.extra);
            put_scripts(&mut ext, request.scripts.as_ref(), location, report);
            if request.expect.as_ref().is_some_and(|e| !e.is_empty()) {
                lost(report, location, "expect");
            }
            let body = merge_body(
                request.body.as_ref().and_then(body_to_json),
                ext.remove("$body"),
            );
            let auth = request
                .auth
                .as_ref()
                .and_then(|a| auth_to_json(a, ext.remove("$auth"), location, report));
            out.insert(
                "request".into(),
                request_json(
                    &request.method,
                    url_to_json(&request.url, &request.params, &request.path_params),
                    header_json(&request.headers),
                    body,
                    auth,
                    ext.remove("$request"),
                ),
            );
            insert_some(
                &mut out,
                "description",
                request.docs.clone().map(Value::String),
            );
            out.insert(
                "response".into(),
                Value::Array(examples.iter().map(export_example).collect()),
            );
            out.extend(ext);
        }
        ImportItem::Graphql(gql) => {
            let mut ext = ext_object(&gql.extra);
            put_scripts(&mut ext, gql.scripts.as_ref(), location, report);
            let body = json!({"mode": "graphql", "graphql": {
                "query": gql.graphql.query,
                "variables": gql.graphql.variables.clone().unwrap_or_default(),
            }});
            let body = merge_body(Some(body), ext.remove("$body"));
            let auth = gql
                .auth
                .as_ref()
                .and_then(|a| auth_to_json(a, ext.remove("$auth"), location, report));
            let method = match gql.transport {
                GraphqlTransport::Get => "GET",
                _ => "POST",
            };
            out.insert(
                "request".into(),
                request_json(
                    method,
                    url_to_json(&gql.url, &[], &[]),
                    header_json(&gql.headers),
                    body,
                    auth,
                    ext.remove("$request"),
                ),
            );
            insert_some(&mut out, "description", gql.docs.clone().map(Value::String));
            out.insert("response".into(), json!([]));
            out.extend(ext);
        }
        ImportItem::Live(_) => {}
        ImportItem::Soap(soap) => {
            let mut ext = ext_object(&soap.extra);
            put_scripts(&mut ext, soap.scripts.as_ref(), location, report);
            let auth = soap
                .auth
                .as_ref()
                .and_then(|a| auth_to_json(a, ext.remove("$auth"), location, report));
            let headers = soap_to_request(soap).headers;
            let body = json!({"mode": "raw", "raw": soap.envelope, "options": {"raw": {"language": "xml"}}});
            let body = merge_body(Some(body), ext.remove("$body"));
            out.insert(
                "request".into(),
                request_json(
                    "POST",
                    url_to_json(&soap.url, &[], &[]),
                    header_json(&headers),
                    body,
                    auth,
                    ext.remove("$request"),
                ),
            );
            insert_some(
                &mut out,
                "description",
                soap.docs.clone().map(Value::String),
            );
            out.insert("response".into(), json!([]));
            out.extend(ext);
        }
    }
    Value::Object(out)
}

fn export_example(example: &Example) -> Value {
    let mut out = JsonMap::new();
    out.insert("name".into(), json!(example.name));
    let mut ext = ext_object(&example.extra);
    if !ext.contains_key("originalRequest")
        && let Some(request) = &example.request
    {
        out.insert(
            "originalRequest".into(),
            json!({
                "method": request.method.clone().unwrap_or_else(|| "GET".to_owned()),
                "header": [],
                "url": url_to_json(request.url.as_deref().unwrap_or(""), &[], &[]),
            }),
        );
    }
    out.insert("code".into(), json!(example.response.status));
    out.insert("header".into(), header_json(&example.response.headers));
    out.insert(
        "body".into(),
        example
            .response
            .body
            .clone()
            .map_or(Value::Null, Value::String),
    );
    out.append(&mut ext);
    Value::Object(out)
}

/// Collection Postman v2.1 (JSON indenté), puis un fichier par environnement.
pub fn export(import: &Import) -> Export {
    let mut report = Report::default();
    let mut root_ext = ext_object(&import.root.extra);
    put_scripts(&mut root_ext, import.root.scripts.as_ref(), "", &mut report);
    if !import.root.headers.is_empty() {
        lost(&mut report, "", "folder");
    }
    let mut info = JsonMap::new();
    if let Some(Value::Object(rest)) = root_ext.remove("info") {
        info.extend(rest);
    }
    info.insert("name".into(), json!(import.name));
    insert_some(
        &mut info,
        "description",
        import.root.docs.clone().map(Value::String),
    );
    info.insert("schema".into(), json!(SCHEMA_V21));
    let mut out = JsonMap::new();
    out.insert("info".into(), Value::Object(info));
    out.insert(
        "item".into(),
        Value::Array(
            import
                .items
                .iter()
                .map(|i| export_item(i, "", &mut report))
                .collect(),
        ),
    );
    insert_some(
        &mut out,
        "auth",
        import
            .root
            .auth
            .as_ref()
            .and_then(|a| auth_to_json(a, root_ext.remove("$auth"), "", &mut report)),
    );
    if !import.root.variables.is_empty() {
        out.insert(
            "variable".into(),
            Value::Array(
                import
                    .root
                    .variables
                    .iter()
                    .map(|v| {
                        let mut entry = JsonMap::new();
                        entry.insert("key".into(), json!(v.name));
                        entry.insert(
                            "value".into(),
                            v.value.clone().map_or(Value::Null, Value::String),
                        );
                        if !v.enabled {
                            entry.insert("disabled".into(), json!(true));
                        }
                        if let Some(d) = &v.description {
                            entry.insert("description".into(), json!(d));
                        }
                        Value::Object(entry)
                    })
                    .collect(),
            ),
        );
    }
    out.extend(root_ext);
    let name = uf_model::slug::slugify(&import.name);
    let mut files = vec![(
        format!("{name}.postman_collection.json"),
        serde_json::to_string_pretty(&Value::Object(out)).unwrap_or_default(),
    )];
    for environment in &import.environments {
        files.push((
            format!(
                "{}.postman_environment.json",
                uf_model::slug::slugify(&environment.name)
            ),
            export_environment(environment),
        ));
    }
    Export { files, report }
}

/// Environnement Postman (les secrets sont exportés vides).
pub fn export_environment(environment: &Environment) -> String {
    let values: Vec<Value> = environment
        .variables
        .iter()
        .map(|v| {
            json!({
                "key": v.name,
                "value": if v.secret { String::new() } else { v.value.clone().unwrap_or_default() },
                "type": if v.secret { "secret" } else { "default" },
                "enabled": v.enabled,
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "name": environment.name,
        "values": values,
        "_postman_variable_scope": "environment",
    }))
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counter() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("id{n}")
        }
    }

    const SAMPLE: &str = r#"{
      "info": { "name": "Catalogue", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json", "_postman_id": "x" },
      "item": [
        { "name": "Users", "item": [
          { "name": "Get user", "request": {
              "method": "GET",
              "header": [ { "key": "Accept", "value": "application/json" }, { "key": "X-Off", "value": "1", "disabled": true } ],
              "url": { "raw": "{{baseUrl}}/users/:id?q=1", "host": ["{{baseUrl}}"], "path": ["users", ":id"],
                       "query": [ { "key": "q", "value": "1" } ], "variable": [ { "key": "id", "value": "7" } ] }
          } },
          { "name": "Create", "event": [ { "listen": "test", "script": { "exec": ["pm.test()"] } } ], "request": {
              "method": "POST",
              "auth": { "type": "oauth2", "oauth2": [ { "key": "grant_type", "value": "client_credentials" } ] },
              "body": { "mode": "raw", "raw": "{\"name\":\"Ada\"}", "options": { "raw": { "language": "json" } } },
              "url": "{{baseUrl}}/users"
          }, "response": [ { "name": "ok", "code": 201, "header": [], "body": "{}" } ] }
        ] },
        { "name": "Form", "request": { "method": "POST", "url": "https://example.test/f", "auth": { "type": "basic", "basic": { "username": "u", "password": "p" } },
          "body": { "mode": "formdata", "formdata": [ { "key": "a", "value": "1", "type": "text" }, { "key": "f", "src": "/tmp/x.bin", "type": "file" } ] } } },
        { "name": "Gql", "request": { "method": "POST", "url": "{{baseUrl}}/graphql", "body": { "mode": "graphql", "graphql": { "query": "{ ping }", "variables": "" } } } }
      ],
      "variable": [ { "key": "baseUrl", "value": "http://localhost" } ]
    }"#;

    #[test]
    fn imports_folders_auth_bodies_and_graphql() {
        let mut ids = counter();
        let out = import(&Input::new("c.json", SAMPLE), &mut ids).unwrap();
        assert_eq!(out.name, "Catalogue");
        assert_eq!(out.requests(), 4);
        assert_eq!(out.root.variables[0].name, "baseUrl");
        let ImportItem::Folder { children, .. } = &out.items[0] else {
            panic!()
        };
        let ImportItem::Request { request, .. } = &children[0] else {
            panic!()
        };
        assert_eq!(request.url, "{{baseUrl}}/users/:id?q=1");
        assert_eq!(request.path_params[0].value.as_deref(), Some("7"));
        assert!(!request.headers[1].enabled);
        let ImportItem::Request { request, examples } = &children[1] else {
            panic!()
        };
        assert_eq!(request.body.as_ref().unwrap().kind, BodyType::Json);
        assert_eq!(examples[0].response.status, 201);
        let Some(AuthConfig::OAuth2(oauth)) = &request.auth else {
            panic!()
        };
        assert_eq!(
            oauth.get("grant"),
            Some(&uf_model::node::Node::string("client_credentials"))
        );
        let ImportItem::Request { request, .. } = &out.items[1] else {
            panic!()
        };
        assert!(matches!(request.auth, Some(AuthConfig::Basic { .. })));
        assert_eq!(
            request.body.as_ref().unwrap().fields[1].src.as_deref(),
            Some("/tmp/x.bin")
        );
        assert!(matches!(out.items[2], ImportItem::Graphql(_)));
        let codes: Vec<&str> = out
            .report
            .approximations
            .iter()
            .map(|n| n.code.as_str())
            .collect();
        assert!(!codes.contains(&"auth-unsupported"));
        // Les scripts `test` deviennent des scripts post-response exécutables.
        assert!(!codes.contains(&"scripts-kept"));
        let ImportItem::Folder { children, .. } = &out.items[0] else {
            panic!()
        };
        let ImportItem::Request { request, .. } = &children[1] else {
            panic!()
        };
        let scripts = request.scripts.as_ref().unwrap();
        assert_eq!(scripts.post_response.as_deref(), Some("pm.test()"));
        assert_eq!(scripts.pre_request, None);
        assert!(import(&Input::new("x.json", "{\"pas\":\"postman\"}"), &mut ids).is_err());
    }

    #[test]
    fn export_then_import_is_lossless() {
        let first = import(&Input::new("c.json", SAMPLE), &mut counter()).unwrap();
        let exported = export(&first).files.remove(0).1;
        let second = import(&Input::new("c.json", exported.as_str()), &mut counter()).unwrap();
        assert_eq!(first.items, second.items);
        assert_eq!(first.root, second.root);
        // Les scripts et l'auth OAuth 2 reviennent tels quels.
        let value: Value = serde_json::from_str(&exported).unwrap();
        let create = &value["item"][0]["item"][1];
        let grant = create["request"]["auth"]["oauth2"]
            .as_array()
            .and_then(|p| p.iter().find(|p| p["key"] == "grant_type"))
            .unwrap();
        assert_eq!(create["event"][0]["script"]["exec"][0], "pm.test()");
        assert_eq!(grant["value"], "client_credentials");
        assert_eq!(value["info"]["_postman_id"], "x");
    }

    #[test]
    fn environments_keep_secrets_out_of_files() {
        let text = r#"{"name":"Prod","values":[{"key":"host","value":"h","enabled":true},
            {"key":"pw","value":"s3","type":"secret","enabled":true},
            {"key":"apiToken","value":"t","enabled":true}],"_postman_variable_scope":"environment"}"#;
        let out = import(&Input::new("e.json", text), &mut counter()).unwrap();
        assert_eq!(out.format, Format::PostmanEnvironment);
        let vars = &out.environments[0].variables;
        assert_eq!(vars[0].value.as_deref(), Some("h"));
        assert!(vars[1].secret && vars[1].value.is_none());
        assert!(vars[2].secret && vars[2].value.is_none());
        assert_eq!(out.secrets.len(), 2);
        assert_eq!(out.report.approximations[0].code, "secret-suggested");
        let back: Value = serde_json::from_str(&export_environment(&out.environments[0])).unwrap();
        assert_eq!(back["values"][1]["value"], "");
    }
}
