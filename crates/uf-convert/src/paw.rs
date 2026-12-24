//! Paw / RapidAPI for Mac (plan 35, lot P5), import seul : export JSON d'un
//! projet (groupes de requetes, requetes, environnements, variables, auth,
//! parametres, en-tetes, body et reponses enregistrees).
//!
//! Le format n'est pas normalise. Le lecteur accepte un objet de collection,
//! un espace de travail qui en contient plusieurs (`collections`), ou l'un des
//! deux sous une cle `paw`. Un groupe imbrique ses requetes et ses groupes, ou
//! les cite par identifiant ; un parametre peut etre une chaine, un tableau de
//! composantes dynamiques de Paw (`identifier` + `data`) ou un objet
//! `components`.

use std::collections::BTreeMap;

use serde_json::Value;
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, Example, ExampleResponse, FieldType, FormField,
    KeyValue, Variable,
};
use uf_model::node::{Map, Node};

use crate::common::{
    AuthRule, fields_body, full_url, header, other_auth, read_auth, rule, scalar_text, str_of,
    text_of,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, body_type_for, folder, invalid, kv, request,
    text_body,
};

const FORMAT: &str = "paw";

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
            ("in", "in", &[]),
        ],
    ),
    rule(
        "oauth2",
        "oauth2",
        &[
            ("grant", "grant", &[]),
            ("authUrl", "authUrl", &[]),
            ("tokenUrl", "tokenUrl", &[]),
            ("clientId", "clientId", &[]),
            ("clientSecret", "clientSecret", &[]),
            ("scope", "scope", &[]),
            ("username", "username", &[]),
            ("password", "password", &[]),
            ("redirectUri", "redirectUri", &[]),
            ("audience", "audience", &[]),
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
            ("realm", "realm", &[]),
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
];

fn looks_like_collection(value: &Value) -> bool {
    value.is_object()
        && (value.get("requests").is_some()
            || value.get("groups").is_some()
            || value.get("folders").is_some())
        && (value.get("name").is_some() || value.get("title").is_some())
}

/// Detection : enveloppe `paw`, marqueur de format, espace de travail ou
/// collection qui porte des requetes / groupes / environnements.
pub fn detect(value: &Value) -> bool {
    if let Some(paw) = value.get("paw") {
        let wrapped = value.get("collections").is_some()
            || value.get("requests").is_some()
            || value.get("groups").is_some()
            || paw.get("collections").is_some()
            || paw.get("requests").is_some()
            || paw.get("groups").is_some()
            || paw.get("collection").is_some();
        if wrapped && (paw.is_object() || paw.is_string() || paw.is_number() || paw.is_boolean()) {
            return true;
        }
    }
    if value
        .get("format")
        .and_then(Value::as_str)
        .is_some_and(|f| matches!(f.to_ascii_lowercase().as_str(), "paw" | "rapidapi"))
    {
        return true;
    }
    if value
        .get("collections")
        .and_then(Value::as_array)
        .is_some_and(|collections| collections.iter().any(looks_like_collection))
    {
        return true;
    }
    looks_like_collection(value) && value.get("environments").is_some()
        || looks_like_collection(value) && value.get("groups").is_some()
}

/// Collections d'un document : la liste `collections`, l'objet `collection`,
/// ou le document lui-meme (sous `paw` au besoin).
fn collections(value: &Value) -> Vec<&Value> {
    let mut candidates: Vec<&Value> = Vec::new();
    if let Some(paw) = value.get("paw").filter(|paw| paw.is_object()) {
        candidates.push(paw);
    }
    candidates.push(value);
    for candidate in candidates {
        if let Some(list) = candidate.get("collections").and_then(Value::as_array) {
            return list.iter().filter(|c| looks_like_collection(c)).collect();
        }
        if let Some(single) = candidate
            .get("collection")
            .filter(|c| looks_like_collection(c))
        {
            return vec![single];
        }
        if looks_like_collection(candidate) {
            return vec![candidate];
        }
    }
    Vec::new()
}

/// Importe toutes les collections d'un document Paw.
pub fn import_all(input: &Input, ids: Ids<'_>) -> Result<Vec<Import>, CoreError> {
    let value: Value =
        serde_json::from_str(&input.text()).map_err(|e| invalid(FORMAT, e.to_string()))?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    let found = collections(&value);
    if found.is_empty() {
        return Err(invalid(FORMAT, "aucune collection"));
    }
    let mut out = Vec::new();
    for (index, collection) in found.into_iter().enumerate() {
        out.push(import_collection(collection, &value, index, ids));
    }
    Ok(out)
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let mut all = import_all(input, ids)?;
    if all.len() != 1 {
        let count = u32::try_from(all.len()).unwrap_or(u32::MAX);
        return Err(CoreError::new("import-several").arg("count", count));
    }
    Ok(all.remove(0))
}

fn import_collection(collection: &Value, root: &Value, index: usize, ids: Ids<'_>) -> Import {
    let name = text_of(collection, "name")
        .or_else(|| text_of(root, "name"))
        .unwrap_or_else(|| format!("Paw {}", index + 1));
    let mut out = Import::new(Format::Paw, name, ids());
    out.root.docs = text_of(collection, "description").or_else(|| text_of(root, "description"));

    let mut var_names: BTreeMap<String, String> = BTreeMap::new();
    let mut environments = read_environments(collection, &mut var_names, ids);
    if !std::ptr::eq(collection, root) {
        environments.extend(read_environments(root, &mut var_names, ids));
    }
    let mut seen_names: Vec<String> = Vec::new();
    for environment in environments {
        if seen_names.contains(&environment.name) {
            continue;
        }
        seen_names.push(environment.name.clone());
        let location = environment.name.clone();
        out.push_environment(environment, &location);
    }

    if let Some(auth) = collection
        .get("auth")
        .or_else(|| collection.get("defaultAuth"))
        .filter(|auth| !auth.is_null())
    {
        out.root.auth = auth_value(auth, "collection", &mut out);
    }

    let mut requests_by_id: BTreeMap<String, Value> = BTreeMap::new();
    index_requests(collection, &mut requests_by_id);
    if !std::ptr::eq(collection, root) {
        index_requests(root, &mut requests_by_id);
    }
    let mut consumed: Vec<String> = Vec::new();
    let mut items: Vec<ImportItem> = Vec::new();
    for group in collection
        .get("groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .chain(
            collection
                .get("folders")
                .and_then(Value::as_array)
                .into_iter()
                .flatten(),
        )
    {
        items.push(read_group(
            group,
            "",
            &requests_by_id,
            &var_names,
            ids,
            &mut out,
            &mut consumed,
        ));
    }
    for entry in collection
        .get("requests")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match entry {
            Value::String(id) => {
                if consumed.contains(id) {
                    continue;
                }
                if let Some(value) = requests_by_id.get(id) {
                    consumed.push(id.clone());
                    items.push(read_request(value, "", &var_names, ids, &mut out));
                }
            }
            Value::Object(map) if map.get("method").is_some() => {
                if let Some(id) = map.get("id").and_then(Value::as_str)
                    && consumed.iter().any(|seen| seen == id)
                {
                    continue;
                }
                items.push(read_request(entry, "", &var_names, ids, &mut out));
            }
            _ => {}
        }
    }
    out.items = items;
    out
}

fn index_requests(value: &Value, into: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            if let Some(id) = map.get("id").and_then(Value::as_str)
                && map.get("method").is_some()
            {
                into.entry(id.to_owned())
                    .or_insert_with(|| Value::Object(map.clone()));
            }
            for child in map.values() {
                index_requests(child, into);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| index_requests(item, into)),
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn read_group(
    group: &Value,
    path: &str,
    requests: &BTreeMap<String, Value>,
    var_names: &BTreeMap<String, String>,
    ids: Ids<'_>,
    out: &mut Import,
    consumed: &mut Vec<String>,
) -> ImportItem {
    let name = text_of(group, "name").unwrap_or_else(|| "Groupe".to_owned());
    let location = if path.is_empty() {
        name.clone()
    } else {
        format!("{path}/{name}")
    };
    let mut item_folder = folder(ids(), Some(name));
    item_folder.docs = text_of(group, "description");
    let mut children: Vec<ImportItem> = Vec::new();
    for child in group
        .get("requests")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match child {
            Value::String(id) => {
                if let Some(value) = requests.get(id) {
                    consumed.push(id.clone());
                    children.push(read_request(value, &location, var_names, ids, out));
                } else {
                    out.report
                        .ignored
                        .push(Note::new(&location, "paw-unsupported").arg("type", id.clone()));
                }
            }
            Value::Object(map) if map.get("method").is_some() => {
                if let Some(id) = map.get("id").and_then(Value::as_str) {
                    consumed.push(id.to_owned());
                }
                children.push(read_request(child, &location, var_names, ids, out));
            }
            Value::Object(map) => {
                if let Some(id) = map.get("id").and_then(Value::as_str)
                    && let Some(value) = requests.get(id)
                {
                    consumed.push(id.to_owned());
                    children.push(read_request(value, &location, var_names, ids, out));
                }
            }
            _ => {}
        }
    }
    for key in ["groups", "folders"] {
        for child in group
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            children.push(read_group(
                child, &location, requests, var_names, ids, out, consumed,
            ));
        }
    }
    for child in group
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match child {
            Value::String(id) => {
                if let Some(value) = requests.get(id) {
                    consumed.push(id.clone());
                    children.push(read_request(value, &location, var_names, ids, out));
                }
            }
            Value::Object(map) if map.get("method").is_some() => {
                if let Some(id) = map.get("id").and_then(Value::as_str) {
                    consumed.push(id.to_owned());
                }
                children.push(read_request(child, &location, var_names, ids, out));
            }
            Value::Object(_) => children.push(read_group(
                child, &location, requests, var_names, ids, out, consumed,
            )),
            _ => {}
        }
    }
    ImportItem::Folder {
        folder: item_folder,
        children,
    }
}

fn pair(item: &Value) -> Option<KeyValue> {
    let map = item.as_object()?;
    let name = text_of(item, "name").or_else(|| text_of(item, "key"))?;
    let enabled = match map.get("enabled").and_then(Value::as_bool) {
        Some(enabled) => enabled,
        None => !map
            .get("disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    Some(KeyValue {
        name,
        value: Some(item.get("value").map(scalar_text).unwrap_or_default()),
        enabled,
        description: text_of(item, "description"),
        extra: Map::new(),
    })
}

fn pairs(value: Option<&Value>) -> Vec<KeyValue> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(pair).collect(),
        Some(Value::Object(map)) => map
            .iter()
            .map(|(name, value)| kv(name.clone(), scalar_text(value)))
            .collect(),
        _ => Vec::new(),
    }
}

fn header_text(value: &Value, name: &str) -> Option<String> {
    let headers = pairs(value.get("headers"));
    header(&headers, name).map(str::to_owned)
}

fn read_request(
    value: &Value,
    path: &str,
    var_names: &BTreeMap<String, String>,
    ids: Ids<'_>,
    import: &mut Import,
) -> ImportItem {
    import.report.imported += 1;
    let name = text_of(value, "name").unwrap_or_else(|| "Sans nom".to_owned());
    let location = if path.is_empty() {
        name.clone()
    } else {
        format!("{path}/{name}")
    };
    let plain = dynamize(value, var_names, &location, import);

    let method = text_of(&plain, "method")
        .unwrap_or_else(|| "GET".to_owned())
        .to_ascii_uppercase();
    let base = text_of(&plain, "urlBase").unwrap_or_default();
    let path_part = text_of(&plain, "url").unwrap_or_default();
    let mut url = join_url(&base, &path_part);
    if let Some(query) = text_of(&plain, "urlQuery").filter(|q| !q.is_empty())
        && !url.contains('?')
    {
        url.push('?');
        url.push_str(query.strip_prefix('?').unwrap_or(&query));
    }

    let params = pairs(plain.get("urlParameters").or_else(|| plain.get("params")));
    let headers = pairs(plain.get("headers"));
    let url = full_url(&url, &params);

    let mut out = request(ids(), name, &method, url);
    out.params = params;
    out.headers = headers;
    out.body = read_body(&plain);
    out.auth = request_auth(&plain, &location, import);
    out.docs = text_of(&plain, "description");

    if plain
        .get("options")
        .and_then(Value::as_object)
        .is_some_and(|options| !options.is_empty())
    {
        import
            .report
            .approximations
            .push(Note::new(&location, "paw-options"));
    }
    for variable in plain
        .get("variables")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = text_of(variable, "name").unwrap_or_default();
        import
            .report
            .approximations
            .push(Note::new(&location, "paw-request-variable").arg(
                "name",
                if name.is_empty() {
                    "?".to_owned()
                } else {
                    name
                },
            ));
    }
    let examples = read_examples(&plain, ids);
    ImportItem::Request {
        request: out,
        examples,
    }
}

fn join_url(base: &str, url: &str) -> String {
    if base.is_empty() {
        return url.to_owned();
    }
    if url.is_empty() {
        return base.to_owned();
    }
    let absolute = url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("{{")
        || url.starts_with("//");
    if absolute {
        return url.to_owned();
    }
    if url.starts_with(['/', '?', '#']) {
        format!("{}{}", base.trim_end_matches('/'), url)
    } else {
        format!("{}/{}", base.trim_end_matches('/'), url)
    }
}

fn looks_json(text: &str) -> bool {
    let trimmed = text.trim_start();
    (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<Value>(trimmed).is_ok()
}

fn read_body(value: &Value) -> Option<Body> {
    if let Some(json_body) = value.get("jsonBody").filter(|v| !v.is_null()) {
        return Some(text_body(BodyType::Json, body_text(json_body)));
    }
    if let Some(form) = value.get("urlEncodedBody").filter(|v| !v.is_null()) {
        return Some(fields_body(BodyType::Urlencoded, form_fields(form, false)));
    }
    if let Some(form) = value.get("multipartBody").filter(|v| !v.is_null()) {
        return Some(fields_body(BodyType::Form, form_fields(form, true)));
    }
    let body = value.get("body")?;
    if body.is_null() {
        return None;
    }
    match body {
        Value::String(text) => {
            if text.is_empty() {
                return None;
            }
            let kind = header_text(value, "content-type").map_or_else(
                || {
                    if looks_json(text) {
                        BodyType::Json
                    } else {
                        BodyType::Text
                    }
                },
                |content_type| body_type_for(&content_type),
            );
            Some(text_body(kind, text))
        }
        Value::Object(map) => {
            let mode = text_of(body, "mode")
                .or_else(|| text_of(body, "type"))
                .unwrap_or_default();
            let content = map
                .get("content")
                .or_else(|| map.get("text"))
                .or_else(|| map.get("raw"))
                .or_else(|| map.get("value"));
            let text = content
                .map(|v| match v {
                    Value::String(text) => text.clone(),
                    other => body_text(other),
                })
                .unwrap_or_default();
            match mode.to_ascii_lowercase().as_str() {
                "json" => Some(text_body(BodyType::Json, text)),
                "urlencoded" | "form" | "formurlencoded" => Some(fields_body(
                    BodyType::Urlencoded,
                    form_fields(content.unwrap_or(&Value::Null), false),
                )),
                "formdata" | "multipart" => Some(fields_body(
                    BodyType::Form,
                    form_fields(content.unwrap_or(&Value::Null), true),
                )),
                "none" => None,
                _ => Some(text_body(
                    if looks_json(&text) {
                        BodyType::Json
                    } else {
                        BodyType::Text
                    },
                    text,
                )),
            }
        }
        _ => None,
    }
}

fn form_fields(value: &Value, multipart: bool) -> Vec<FormField> {
    let entries: Vec<(String, Value, bool)> = match value {
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                let name = text_of(item, "name").or_else(|| text_of(item, "key"))?;
                let enabled = match item.get("enabled").and_then(Value::as_bool) {
                    Some(enabled) => enabled,
                    None => !item
                        .get("disabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                };
                Some((
                    name,
                    item.get("value").cloned().unwrap_or(Value::Null),
                    enabled,
                ))
            })
            .collect(),
        Value::Object(map) => map
            .iter()
            .map(|(name, value)| (name.clone(), value.clone(), true))
            .collect(),
        _ => Vec::new(),
    };
    entries
        .into_iter()
        .map(|(name, value, enabled)| FormField {
            name,
            kind: multipart.then_some(FieldType::Text),
            value: Some(scalar_text(&value)),
            src: None,
            content_type: None,
            enabled,
            extra: Map::new(),
        })
        .collect()
}

fn read_examples(value: &Value, ids: Ids<'_>) -> Vec<Example> {
    let mut entries: Vec<(Option<String>, &Value)> = Vec::new();
    for key in ["examples", "responses", "exchanges"] {
        match value.get(key) {
            Some(Value::Array(items)) => {
                entries.extend(items.iter().map(|item| (None, item)));
            }
            Some(Value::Object(map)) => {
                entries.extend(map.iter().map(|(name, item)| (Some(name.clone()), item)));
            }
            _ => {}
        }
        if !entries.is_empty() {
            break;
        }
    }
    let mut out = Vec::new();
    for (index, (key_name, entry)) in entries.into_iter().enumerate() {
        if !entry.is_object() {
            continue;
        }
        let response = entry
            .get("response")
            .filter(|response| response.is_object())
            .unwrap_or(entry);
        let status = response
            .get("status")
            .or_else(|| response.get("statusCode"))
            .and_then(Value::as_u64)
            .and_then(|status| u16::try_from(status).ok());
        let body = response
            .get("body")
            .or_else(|| response.get("responseBody"));
        if status.is_none() && body.is_none() {
            continue;
        }
        let name = text_of(entry, "name")
            .or_else(|| key_name.clone())
            .unwrap_or_else(|| format!("Exemple {}", index + 1));
        let headers = pairs(response.get("headers"));
        let body = body.and_then(|body| match body {
            Value::Null => None,
            Value::String(text) => Some(text.clone()),
            other => Some(body_text(other)),
        });
        out.push(Example {
            format: uf_model::collection::FORMAT,
            id: ids(),
            name,
            order: None,
            request: None,
            response: ExampleResponse {
                status: status.unwrap_or(200),
                headers,
                body,
                extra: Map::new(),
            },
            extra: Map::new(),
        });
    }
    out
}

fn body_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

fn auth_value(value: &Value, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let kind = text_of(value, "type")?;
    match kind.as_str() {
        "none" => Some(AuthConfig::None),
        "inherit" => None,
        _ => Some(
            read_auth(AUTHS, &kind, value)
                .unwrap_or_else(|| other_auth(FORMAT, &kind, value, location, import)),
        ),
    }
}

fn request_auth(value: &Value, location: &str, import: &mut Import) -> Option<AuthConfig> {
    if let Some(auth) = value.get("auth").filter(|auth| !auth.is_null()) {
        let resolved = auth_value(auth, location, import);
        if resolved.is_some() || text_of(auth, "type").as_deref() == Some("inherit") {
            return resolved;
        }
    }
    if let Some(basic) = value.get("httpBasicAuth").filter(|v| v.is_object()) {
        return Some(AuthConfig::Basic {
            username: basic.get("username").map(scalar_text).unwrap_or_default(),
            password: basic.get("password").map(scalar_text).unwrap_or_default(),
        });
    }
    if let Some(oauth2) = value.get("oauth2").filter(|v| v.is_object()) {
        return Some(oauth2_auth(oauth2));
    }
    if let Some(oauth1) = value.get("oauth1").filter(|v| v.is_object()) {
        return Some(oauth1_auth(oauth1));
    }
    None
}

fn push_text(map: &mut Map, key: &str, value: Option<&Value>) {
    if let Some(value) = value {
        let text = scalar_text(value);
        if !text.is_empty() {
            map.push(key.to_owned(), Node::string(text));
        }
    }
}

fn oauth2_auth(value: &Value) -> AuthConfig {
    let mut map = Map::new();
    map.push("type", Node::string("oauth2"));
    let grant = str_of(value, "grant_type")
        .or_else(|| str_of(value, "grant"))
        .unwrap_or_else(|| "authorization_code".to_owned());
    map.push(
        "grant",
        Node::string(match grant.as_str() {
            "authorization code" | "access_code" => "authorization_code",
            "client credentials" => "client_credentials",
            other => other,
        }),
    );
    push_text(
        &mut map,
        "authUrl",
        value
            .get("authorization_uri")
            .or_else(|| value.get("authUrl")),
    );
    push_text(
        &mut map,
        "tokenUrl",
        value
            .get("access_token_uri")
            .or_else(|| value.get("tokenUrl")),
    );
    push_text(
        &mut map,
        "clientId",
        value.get("client_id").or_else(|| value.get("clientId")),
    );
    push_text(
        &mut map,
        "clientSecret",
        value
            .get("client_secret")
            .or_else(|| value.get("clientSecret")),
    );
    if let Some(scope) = value.get("scope").or_else(|| value.get("scopes")) {
        let text = match scope {
            Value::Array(items) => items.iter().map(scalar_text).collect::<Vec<_>>().join(" "),
            other => scalar_text(other),
        };
        if !text.is_empty() {
            map.push("scope", Node::string(text));
        }
    }
    push_text(
        &mut map,
        "redirectUri",
        value
            .get("redirect_uri")
            .or_else(|| value.get("redirectUri")),
    );
    push_text(
        &mut map,
        "accessToken",
        value.get("token").or_else(|| value.get("accessToken")),
    );
    AuthConfig::OAuth2(map)
}

fn oauth1_auth(value: &Value) -> AuthConfig {
    let mut map = Map::new();
    map.push("type", Node::string("oauth1"));
    for (ours, theirs) in [
        ("consumerKey", "consumer_key"),
        ("consumerSecret", "consumer_secret"),
        ("token", "token"),
        ("tokenSecret", "token_secret"),
        ("signatureMethod", "signatureMethod"),
        ("realm", "realm"),
    ] {
        let found = value.get(theirs).or_else(|| value.get(ours));
        if let Some(found) = found {
            let text = scalar_text(found);
            if !text.is_empty() {
                map.push(ours.to_owned(), Node::string(text));
            }
        }
    }
    AuthConfig::OAuth1(map)
}

fn is_dynamic_array(items: &[Value]) -> bool {
    items.iter().any(|item| {
        item.as_object().is_some_and(|object| {
            object.get("identifier").is_some() || object.get("components").is_some()
        })
    })
}

/// Convertit les valeurs dynamiques de Paw en texte (variables `{{nom}}`,
/// aides `{{$guid}}`, `{{$timestamp}}`), partout dans la requete.
fn dynamize(
    value: &Value,
    vars: &BTreeMap<String, String>,
    location: &str,
    import: &mut Import,
) -> Value {
    match value {
        Value::Array(items) if is_dynamic_array(items) => {
            Value::String(dynamic_text(value, vars, location, import))
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| dynamize(item, vars, location, import))
                .collect(),
        ),
        Value::Object(map) => {
            if map.get("identifier").is_some_and(Value::is_string)
                || map.get("components").is_some_and(Value::is_array)
            {
                return Value::String(dynamic_text(value, vars, location, import));
            }
            Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), dynamize(value, vars, location, import)))
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

fn dynamic_text(
    value: &Value,
    vars: &BTreeMap<String, String>,
    location: &str,
    import: &mut Import,
) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| dynamic_text(item, vars, location, import))
            .collect(),
        Value::Object(map) => {
            if let Some(components) = map.get("components").and_then(Value::as_array) {
                return components
                    .iter()
                    .map(|component| dynamic_text(component, vars, location, import))
                    .collect();
            }
            let Some(identifier) = map.get("identifier").and_then(Value::as_str) else {
                return scalar_text(value);
            };
            let data = map.get("data").cloned().unwrap_or(Value::Null);
            if identifier.ends_with("EnvironmentVariableDynamicValue") {
                let id = data
                    .get("environmentVariable")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some(name) = vars.get(id) {
                    return format!("{{{{{name}}}}}");
                }
                import
                    .report
                    .approximations
                    .push(Note::new(location, "paw-dynamic").arg("name", identifier));
                return "{{paw_variable}}".to_owned();
            }
            let lower = identifier.to_ascii_lowercase();
            if lower.contains("uuid") {
                return "{{$guid}}".to_owned();
            }
            if lower.contains("timestamp") {
                return "{{$timestamp}}".to_owned();
            }
            import
                .report
                .approximations
                .push(Note::new(location, "paw-dynamic").arg("name", identifier));
            format!("{{{{paw_{}}}}}", short_identifier(identifier))
        }
        other => scalar_text(other),
    }
}

fn short_identifier(identifier: &str) -> String {
    identifier
        .rsplit('.')
        .next()
        .unwrap_or("dynamic")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn read_environments(
    source: &Value,
    var_names: &mut BTreeMap<String, String>,
    ids: Ids<'_>,
) -> Vec<Environment> {
    let mut out = Vec::new();
    match source.get("environments") {
        Some(Value::Array(items)) => {
            for item in items {
                if let Some(environment) = environment(item, None, var_names, ids) {
                    out.push(environment);
                }
            }
        }
        Some(Value::Object(map)) => {
            for (name, item) in map {
                if let Some(environment) = environment(item, Some(name), var_names, ids) {
                    out.push(environment);
                }
            }
        }
        _ => {}
    }
    if let Some(domains) = source.get("environmentDomains").and_then(Value::as_array) {
        for domain in domains {
            out.extend(domain_environments(domain, var_names, ids));
        }
    }
    out
}

fn environment(
    value: &Value,
    name_hint: Option<&str>,
    var_names: &mut BTreeMap<String, String>,
    ids: Ids<'_>,
) -> Option<Environment> {
    let name = text_of(value, "name")
        .or_else(|| name_hint.map(str::to_owned))
        .unwrap_or_else(|| "Environnement".to_owned());
    let mut variables = Vec::new();
    match value {
        Value::Array(items) => {
            for item in items {
                push_variable(item, &mut variables, var_names);
            }
        }
        Value::Object(map) => {
            if let Some(list) = map.get("variables") {
                match list {
                    Value::Array(items) => {
                        for item in items {
                            push_variable(item, &mut variables, var_names);
                        }
                    }
                    Value::Object(values) => {
                        for (name, value) in values {
                            variables.push(Variable {
                                name: name.clone(),
                                value: Some(scalar_text(value)),
                                description: None,
                                secret: false,
                                enabled: true,
                                extra: Map::new(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            if variables.is_empty()
                && let Some(Value::Object(values)) = map.get("values")
            {
                for (name, value) in values {
                    variables.push(Variable {
                        name: name.clone(),
                        value: Some(scalar_text(value)),
                        description: None,
                        secret: false,
                        enabled: true,
                        extra: Map::new(),
                    });
                }
            }
        }
        _ => return None,
    }
    Some(Environment {
        format: uf_model::collection::FORMAT,
        id: ids(),
        name,
        color: None,
        protected: false,
        variables,
        extra: Map::new(),
    })
}

fn push_variable(
    value: &Value,
    variables: &mut Vec<Variable>,
    var_names: &mut BTreeMap<String, String>,
) {
    let Some(name) = text_of(value, "name").or_else(|| text_of(value, "key")) else {
        return;
    };
    if let Some(id) = text_of(value, "id").or_else(|| text_of(value, "environmentVariable")) {
        var_names.insert(id, name.clone());
    }
    let enabled = match value.get("enabled").and_then(Value::as_bool) {
        Some(enabled) => enabled,
        None => !value
            .get("disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    variables.push(Variable {
        name,
        value: value.get("value").map(scalar_text),
        description: text_of(value, "description"),
        secret: value
            .get("secret")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        enabled,
        extra: Map::new(),
    });
}

fn domain_environments(
    domain: &Value,
    var_names: &mut BTreeMap<String, String>,
    ids: Ids<'_>,
) -> Vec<Environment> {
    let mut out = Vec::new();
    let declarations = domain.get("variables").and_then(Value::as_array);
    let mut names: Vec<(String, String)> = Vec::new();
    for variable in declarations.into_iter().flatten() {
        if let Some(name) = text_of(variable, "name")
            && let Some(id) = text_of(variable, "id")
        {
            var_names.insert(id.clone(), name.clone());
            names.push((id, name));
        }
    }
    for environment in domain
        .get("environments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = text_of(environment, "name").unwrap_or_else(|| "Environnement".to_owned());
        let values = environment.get("values").and_then(Value::as_object);
        let variables = names
            .iter()
            .map(|(id, name)| {
                let value = values
                    .and_then(|values| values.get(id))
                    .map(|value| match value {
                        Value::Object(map) => map
                            .get("value")
                            .map(scalar_text)
                            .unwrap_or_else(|| scalar_text(value)),
                        other => scalar_text(other),
                    });
                Variable {
                    name: name.clone(),
                    value,
                    description: None,
                    secret: false,
                    enabled: true,
                    extra: Map::new(),
                }
            })
            .collect();
        out.push(Environment {
            format: uf_model::collection::FORMAT,
            id: ids(),
            name,
            color: None,
            protected: false,
            variables,
            extra: Map::new(),
        });
    }
    out
}
