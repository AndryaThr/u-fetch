//! RAML 1.0 (plan 35, lot P5), import seul : titre, version, baseUri, ressources
//! imbriquees, methodes, traits, resourceTypes, types, parametres (uri, query,
//! en-tetes), corps JSON / urlencoded / multipart, reponses avec exemples et
//! securitySchemes.

use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    ApiKeyIn, AuthConfig, Body, BodyType, Example, ExampleResponse, FieldType, FormField, KeyValue,
};
use uf_model::node::{Map, Node};

use crate::common::{fields_body, full_url, mime_of, scalar_text, str_of, text_of};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, body_type_for, folder, invalid, kv, request,
    text_body,
};

const FORMAT: &str = "raml";
const METHODS: &[&str] = &[
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

/// Premiere ligne `#%RAML 1.0` (l'en-tete obligatoire d'un document RAML).
pub fn detect(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.lines()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim_start().starts_with("#%RAML 1.0"))
}

struct Spec {
    traits: Value,
    resource_types: Value,
    types: Value,
    schemes: Value,
    base: String,
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let text = input.text();
    if !detect(&text) {
        return Err(crate::ir::unknown_format(input));
    }
    let (text, included) = without_includes(&text);
    let root = crate::openapi::parse_document(&text)?;
    if !root.is_object() {
        return Err(invalid(FORMAT, "RAML sans objet racine"));
    }
    let name = text_of(&root, "title").unwrap_or_else(|| "RAML".to_owned());
    let mut out = Import::new(Format::Raml, name, ids());
    out.root.docs = text_of(&root, "description");

    let mut types = root.get("types").cloned().unwrap_or_else(|| json!({}));
    merge_types(&mut types, root.get("schemas"));
    let mut spec = Spec {
        traits: root.get("traits").cloned().unwrap_or_else(|| json!({})),
        resource_types: root
            .get("resourceTypes")
            .cloned()
            .unwrap_or_else(|| json!({})),
        types,
        schemes: root
            .get("securitySchemes")
            .cloned()
            .unwrap_or_else(|| json!({})),
        base: String::new(),
    };

    base_uri(&root, &mut out, &mut spec.base);

    if let Some(secured) = root.get("securedBy") {
        out.root.auth = security(&spec, secured, "securedBy", &mut out);
    }
    for name in root
        .get("uses")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(JsonMap::keys)
    {
        out.report
            .approximations
            .push(Note::new("uses", "raml-uses").arg("name", name.clone()));
    }
    for file in included {
        out.report
            .approximations
            .push(Note::new("include", "raml-include").arg("name", file));
    }
    out.items = resources(&root, "", &[], &spec, ids, &mut out);
    Ok(out)
}

/// Texte sans ses `!include` (la valeur devient vide), et les fichiers cites.
fn without_includes(text: &str) -> (String, Vec<String>) {
    let mut files = Vec::new();
    let lines: Vec<&str> = text
        .lines()
        .map(|line| match line.split_once("!include ") {
            Some((before, file)) if !line.trim_start().starts_with('#') => {
                files.push(file.trim().to_owned());
                before
            }
            _ => line,
        })
        .collect();
    (lines.join("\n"), files)
}

/// RAML 0.8 portait ses schemas nommes dans `schemas` (une liste de paires).
fn merge_types(types: &mut Value, schemas: Option<&Value>) {
    let Some(schemas) = schemas else { return };
    let Some(types) = types.as_object_mut() else {
        return;
    };
    if let Some(map) = schemas.as_object() {
        for (name, value) in map {
            types.entry(name.clone()).or_insert_with(|| value.clone());
        }
    } else if let Some(list) = schemas.as_array() {
        for entry in list {
            for (name, value) in entry.as_object().into_iter().flatten() {
                types.entry(name.clone()).or_insert_with(|| value.clone());
            }
        }
    }
}

fn base_uri(root: &Value, out: &mut Import, base: &mut String) {
    let Some(uri) = text_of(root, "baseUri") else {
        return;
    };
    *base = "{{baseUrl}}".to_owned();
    out.root.variables.push(kv(
        "baseUrl",
        crate::openapi::server_template(uri.trim_end_matches('/')),
    ));
    let props = root.get("baseUriParameters");
    for name in template_names(&uri) {
        if out.root.variables.iter().any(|v| v.name == name) {
            continue;
        }
        let prop = props.and_then(|p| p.get(&name));
        let value = if name == "version" {
            root.get("version").map(scalar_text).unwrap_or_default()
        } else {
            prop.map(param_sample).unwrap_or_default()
        };
        let description = prop
            .and_then(|p| p.get("description"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        out.root.variables.push(KeyValue {
            description,
            ..kv(name, value)
        });
    }
    if let Some(version) = root
        .get("version")
        .map(scalar_text)
        .filter(|v| !v.is_empty())
        && !out.root.variables.iter().any(|v| v.name == "version")
    {
        out.root.variables.push(kv("version", version));
    }
}

fn template_names(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else { break };
        out.push(after[..end].to_owned());
        rest = &after[end + 1..];
    }
    out
}

/// `{var}` du chemin → `:var`, la forme des parametres de chemin du modele.
fn path_template(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        out.push(':');
        out.push_str(&after[..end]);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn resources(
    node: &Value,
    parent: &str,
    inherited: &[KeyValue],
    spec: &Spec,
    ids: Ids<'_>,
    out: &mut Import,
) -> Vec<ImportItem> {
    node.as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| key.starts_with('/'))
        .map(|(key, raw)| resource(key, raw, parent, inherited, spec, ids, out))
        .collect()
}

fn resource(
    rel: &str,
    raw: &Value,
    parent: &str,
    inherited: &[KeyValue],
    spec: &Spec,
    ids: Ids<'_>,
    out: &mut Import,
) -> ImportItem {
    let path = format!("{parent}{rel}");
    let location = format!("resource {path}");

    let mut node = if raw.is_object() {
        raw.clone()
    } else {
        json!({})
    };
    let reserved = reserved_params(&path, None);
    if let Some(ty) = node.get("type").cloned() {
        apply_resource_types(&mut node, &ty, spec, &reserved, 0, out, &location);
    }
    if let Some(is) = node.get("is").cloned() {
        let mut merged = node.clone();
        apply_traits(&mut merged, &is, spec, &reserved, 0, out, &location);
        node = merged;
    }

    let name = text_of(&node, "displayName").unwrap_or_else(|| {
        let last = rel.trim_matches('/').rsplit('/').next().unwrap_or(rel);
        if last.is_empty() {
            rel.trim_matches('/').to_owned()
        } else {
            last.to_owned()
        }
    });
    let mut item_folder = folder(ids(), Some(name));
    item_folder.docs = text_of(&node, "description");

    let mut path_params: Vec<KeyValue> = inherited.to_vec();
    for name in template_names(rel) {
        let prop = node.get("uriParameters").and_then(|p| p.get(&name));
        let entry = KeyValue {
            name: name.clone(),
            value: Some(prop.map(param_sample).unwrap_or_default()),
            enabled: true,
            description: prop
                .and_then(|p| p.get("description"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            extra: Map::new(),
        };
        match path_params.iter_mut().find(|p| p.name == name) {
            Some(existing) => *existing = entry,
            None => path_params.push(entry),
        }
    }
    for name in template_names(&path) {
        if !path_params.iter().any(|p| p.name == name) {
            path_params.push(KeyValue {
                name,
                value: Some(String::new()),
                enabled: true,
                description: None,
                extra: Map::new(),
            });
        }
    }

    let shared = shared_props(&node);
    let mut children = Vec::new();
    for (key, raw) in node.as_object().into_iter().flatten() {
        if METHODS.contains(&key.as_str()) {
            children.push(method(
                key,
                raw,
                &path,
                &path_params,
                &shared,
                spec,
                ids,
                out,
            ));
        } else if key.starts_with('/') {
            children.push(resource(key, raw, &path, &path_params, spec, ids, out));
        }
    }
    ImportItem::Folder {
        folder: item_folder,
        children,
    }
}

/// Proprietes de methode qu'un trait pose au niveau de la ressource (et qui
/// valent pour toutes ses methodes).
const SHARED: &[&str] = &[
    "queryParameters",
    "headers",
    "body",
    "responses",
    "securedBy",
    "protocols",
];

fn shared_props(node: &Value) -> Value {
    let mut map = JsonMap::new();
    for key in SHARED {
        if let Some(value) = node.get(*key) {
            map.insert((*key).to_owned(), value.clone());
        }
    }
    Value::Object(map)
}

#[allow(clippy::too_many_arguments)]
fn method(
    method: &str,
    raw: &Value,
    path: &str,
    path_params: &[KeyValue],
    shared: &Value,
    spec: &Spec,
    ids: Ids<'_>,
    out: &mut Import,
) -> ImportItem {
    out.report.imported += 1;
    let location = format!("{path} {method}");
    let mut merged = shared.clone();
    let op = if raw.is_object() {
        raw.clone()
    } else {
        json!({})
    };
    merge(&mut merged, &op);
    let reserved = reserved_params(path, Some(method));
    if let Some(is) = merged.get("is").cloned() {
        apply_traits(&mut merged, &is, spec, &reserved, 0, out, &location);
    }

    let requirements = merged.get("securedBy");
    let auth = requirements.and_then(|r| security(spec, r, &location, out));
    let mut skip_headers = Vec::new();
    let mut skip_params = Vec::new();
    if let Some(r) = requirements
        && let Some(scheme) = chosen_scheme(spec, r)
        && let Some(described) = scheme.get("describedBy")
    {
        skip_headers.extend(
            described
                .get("headers")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(JsonMap::keys)
                .cloned(),
        );
        skip_params.extend(
            described
                .get("queryParameters")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(JsonMap::keys)
                .cloned(),
        );
    }

    let mut headers = Vec::new();
    for (name, prop) in merged
        .get("headers")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if skip_headers.iter().any(|h| h.eq_ignore_ascii_case(name)) {
            continue;
        }
        headers.push(KeyValue {
            name: name.clone(),
            value: Some(param_sample(prop)),
            enabled: true,
            description: description_of(prop),
            extra: Map::new(),
        });
    }
    let mut params = Vec::new();
    for (name, prop) in merged
        .get("queryParameters")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if skip_params.iter().any(|p| p == name) {
            continue;
        }
        let required = prop
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        params.push(KeyValue {
            name: name.clone(),
            value: Some(param_sample(prop)),
            enabled: required,
            description: description_of(prop),
            extra: Map::new(),
        });
    }

    let mut body = None;
    if let Some(declared) = merged.get("body")
        && let Some((read, media_type)) = read_body(declared, spec, out, &location)
    {
        let default_mime = mime_of(read.kind);
        if !media_type.eq_ignore_ascii_case(default_mime)
            && !media_type.to_ascii_lowercase().starts_with("multipart/")
            && !headers
                .iter()
                .any(|h| h.name.eq_ignore_ascii_case("content-type"))
        {
            headers.push(kv("Content-Type", media_type));
        }
        body = Some(read);
    }

    let name = text_of(&merged, "displayName")
        .unwrap_or_else(|| format!("{} {}", method.to_ascii_uppercase(), path));
    let mut url = format!("{}{}", spec.base, path_template(path));
    url = full_url(&url, &params);
    let mut out_request = request(ids(), name, &method.to_ascii_uppercase(), url);
    out_request.path_params = path_params.to_vec();
    out_request.params = params;
    out_request.headers = headers;
    out_request.body = body;
    out_request.auth = auth;
    out_request.docs = text_of(&merged, "description");
    let examples = merged
        .get("responses")
        .map(|responses| response_examples(responses, spec, ids, out, &location))
        .unwrap_or_default();
    ImportItem::Request {
        request: out_request,
        examples,
    }
}

fn chosen_scheme<'a>(spec: &'a Spec, requirements: &Value) -> Option<&'a Value> {
    named(requirements)
        .iter()
        .find_map(|(name, _)| spec.schemes.get(name))
}

fn security(
    spec: &Spec,
    requirements: &Value,
    location: &str,
    out: &mut Import,
) -> Option<AuthConfig> {
    let list = requirements.as_array()?;
    if list.is_empty() || list.iter().any(Value::is_null) {
        return Some(AuthConfig::None);
    }
    for (name, _) in named(requirements) {
        if let Some(scheme) = spec.schemes.get(&name) {
            let scopes = first_scopes(list, &name);
            return Some(security_auth(&name, scheme, &scopes, location, out));
        }
        out.report.approximations.push(
            Note::new(location, "raml-missing")
                .arg("kind", "securityScheme")
                .arg("name", name),
        );
    }
    None
}

fn first_scopes(list: &[Value], name: &str) -> Vec<String> {
    for requirement in list {
        if let Some(entry) = requirement.get(name) {
            return entry
                .get("scopes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
        }
    }
    Vec::new()
}

fn security_auth(
    name: &str,
    scheme: &Value,
    scopes: &[String],
    location: &str,
    out: &mut Import,
) -> AuthConfig {
    let kind = str_of(scheme, "type").unwrap_or_default();
    match kind.as_str() {
        "Basic Authentication" => AuthConfig::Basic {
            username: "{{username}}".to_owned(),
            password: "{{password}}".to_owned(),
        },
        "Digest Authentication" => AuthConfig::Digest {
            username: "{{username}}".to_owned(),
            password: "{{password}}".to_owned(),
        },
        "OAuth 2.0" => oauth2(scheme, scopes),
        "OAuth 1.0" => {
            let mut map = Map::new();
            map.push("type", Node::string("oauth1"));
            map.push("consumerKey", Node::string("{{consumerKey}}"));
            map.push("consumerSecret", Node::string("{{consumerSecret}}"));
            map.push("token", Node::string("{{token}}"));
            map.push("tokenSecret", Node::string("{{tokenSecret}}"));
            map.push("signatureMethod", Node::string("HMAC-SHA1"));
            AuthConfig::OAuth1(map)
        }
        "Pass Through" => pass_through(scheme, name),
        _ => crate::common::other_auth(FORMAT, &kind, scheme, location, out),
    }
}

fn oauth2(scheme: &Value, scopes: &[String]) -> AuthConfig {
    let settings = scheme.get("settings").cloned().unwrap_or_default();
    let grants: Vec<&str> = settings
        .get("authorizationGrants")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let grant = grants
        .first()
        .copied()
        .unwrap_or("authorization_code")
        .to_owned();
    let mut map = Map::new();
    let mut put = |key: &str, value: String| {
        if !value.is_empty() {
            map.push(key.to_owned(), Node::string(value));
        }
    };
    put("type", "oauth2".into());
    put("grant", grant.clone());
    put(
        "authUrl",
        str_of(&settings, "authorizationUri").unwrap_or_default(),
    );
    put(
        "tokenUrl",
        str_of(&settings, "accessTokenUri").unwrap_or_default(),
    );
    put("clientId", "{{clientId}}".into());
    if grant != "implicit" {
        put("clientSecret", "{{clientSecret}}".into());
    }
    if grant == "password" {
        put("username", "{{username}}".into());
        put("password", "{{password}}".into());
    }
    let scope = if scopes.is_empty() {
        settings
            .get("scopes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        scopes.join(" ")
    };
    put("scope", scope);
    put(
        "redirectUri",
        str_of(&settings, "redirectUri").unwrap_or_default(),
    );
    AuthConfig::OAuth2(map)
}

fn pass_through(scheme: &Value, name: &str) -> AuthConfig {
    let described = scheme.get("describedBy");
    if let Some(header_name) = described
        .and_then(|d| d.get("headers"))
        .and_then(Value::as_object)
        .and_then(|headers| headers.keys().next())
    {
        if header_name.eq_ignore_ascii_case("authorization") {
            return AuthConfig::Bearer {
                token: "{{token}}".to_owned(),
                prefix: None,
            };
        }
        return AuthConfig::ApiKey {
            key: header_name.clone(),
            value: "{{apiKey}}".to_owned(),
            place: ApiKeyIn::Header,
        };
    }
    if let Some(query_name) = described
        .and_then(|d| d.get("queryParameters"))
        .and_then(Value::as_object)
        .and_then(|query| query.keys().next())
    {
        return AuthConfig::ApiKey {
            key: query_name.clone(),
            value: "{{apiKey}}".to_owned(),
            place: ApiKeyIn::Query,
        };
    }
    AuthConfig::ApiKey {
        key: name.to_owned(),
        value: "{{apiKey}}".to_owned(),
        place: ApiKeyIn::Header,
    }
}

/// Fusion RAML : les objets se fusionnent, la surcouche l'emporte sur le reste.
fn merge(base: &mut Value, overlay: &Value) {
    if let (Some(base), Some(overlay)) = (base.as_object_mut(), overlay.as_object()) {
        for (key, value) in overlay {
            match base.get_mut(key) {
                Some(existing) if existing.is_object() && value.is_object() => {
                    merge(existing, value);
                }
                _ => {
                    base.insert(key.clone(), value.clone());
                }
            }
        }
    } else {
        *base = overlay.clone();
    }
}

/// `is: [trait, {autre: {param: valeur}}]` → liste de (nom, parametres).
fn named(value: &Value) -> Vec<(String, Value)> {
    match value {
        Value::String(name) => vec![(name.clone(), Value::Null)],
        Value::Array(items) => items.iter().flat_map(named).collect(),
        Value::Object(map) => map
            .iter()
            .map(|(name, params)| (name.clone(), params.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

fn apply_traits(
    target: &mut Value,
    is: &Value,
    spec: &Spec,
    reserved: &JsonMap<String, Value>,
    depth: usize,
    out: &mut Import,
    location: &str,
) {
    if depth > 8 {
        return;
    }
    for (name, params) in named(is) {
        let Some(definition) = spec.traits.get(&name) else {
            out.report.approximations.push(
                Note::new(location, "raml-missing")
                    .arg("kind", "trait")
                    .arg("name", name),
            );
            continue;
        };
        let mut values = params.as_object().cloned().unwrap_or_default();
        for (key, value) in reserved {
            values.insert(key.clone(), value.clone());
        }
        let mut missing = Vec::new();
        let mut trait_value = substitute(definition, &values, &mut missing);
        note_missing(out, location, &missing);
        if let Some(inner) = trait_value.get("is").cloned() {
            apply_traits(
                &mut trait_value,
                &inner,
                spec,
                reserved,
                depth + 1,
                out,
                location,
            );
        }
        let mut merged = trait_value;
        merge(&mut merged, target);
        *target = merged;
    }
}

fn apply_resource_types(
    resource: &mut Value,
    ty: &Value,
    spec: &Spec,
    reserved: &JsonMap<String, Value>,
    depth: usize,
    out: &mut Import,
    location: &str,
) {
    if depth > 8 {
        return;
    }
    for (name, params) in named(ty) {
        let Some(definition) = spec.resource_types.get(&name) else {
            out.report.approximations.push(
                Note::new(location, "raml-missing")
                    .arg("kind", "resourceType")
                    .arg("name", name),
            );
            continue;
        };
        let mut values = params.as_object().cloned().unwrap_or_default();
        for (key, value) in reserved {
            values.insert(key.clone(), value.clone());
        }
        let mut missing = Vec::new();
        let mut body = substitute(definition, &values, &mut missing);
        note_missing(out, location, &missing);
        if let Some(parent) = body.get("type").cloned() {
            apply_resource_types(&mut body, &parent, spec, reserved, depth + 1, out, location);
        }
        let mut merged = body;
        merge(&mut merged, resource);
        *resource = merged;
    }
}

fn note_missing(out: &mut Import, location: &str, missing: &[String]) {
    let mut seen: Vec<&str> = Vec::new();
    for name in missing {
        if seen.contains(&name.as_str()) {
            continue;
        }
        seen.push(name);
        out.report
            .approximations
            .push(Note::new(location, "raml-template").arg("name", name.clone()));
    }
}

fn reserved_params(path: &str, method: Option<&str>) -> JsonMap<String, Value> {
    let mut map = JsonMap::new();
    map.insert("resourcePath".into(), json!(path));
    map.insert("resourcePathName".into(), json!(resource_path_name(path)));
    if let Some(method) = method {
        map.insert("methodName".into(), json!(method));
    }
    map
}

fn resource_path_name(path: &str) -> String {
    for segment in path.rsplit('/') {
        if segment.is_empty() {
            continue;
        }
        let name = strip_templates(segment);
        if !name.is_empty() {
            return name;
        }
    }
    String::new()
}

fn strip_templates(segment: &str) -> String {
    let mut out = String::new();
    let mut rest = segment;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            return out;
        };
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn substitute(value: &Value, params: &JsonMap<String, Value>, missing: &mut Vec<String>) -> Value {
    match value {
        Value::String(text) => {
            let trimmed = text.trim();
            if let Some(name) = trimmed
                .strip_prefix("<<")
                .and_then(|rest| rest.strip_suffix(">>"))
                .filter(|name| !name.contains("<<"))
            {
                if let Some(found) = params.get(name.trim()) {
                    return found.clone();
                }
                missing.push(name.trim().to_owned());
                return value.clone();
            }
            if !text.contains("<<") {
                return value.clone();
            }
            let mut out = text.clone();
            for (key, value) in params {
                let token = format!("<<{key}>>");
                if out.contains(&token) {
                    out = out.replace(&token, &scalar_text(value));
                }
            }
            let mut rest = out.as_str();
            while let Some(start) = rest.find("<<") {
                let after = &rest[start + 2..];
                let Some(end) = after.find(">>") else { break };
                missing.push(after[..end].to_owned());
                rest = &after[end + 2..];
            }
            Value::String(out)
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| substitute(item, params, missing))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), substitute(value, params, missing)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn param_sample(prop: &Value) -> String {
    let Some(object) = prop.as_object() else {
        return scalar_text(prop);
    };
    for key in ["example", "default"] {
        if let Some(value) = object.get(key) {
            return scalar_text(value);
        }
    }
    if let Some(first) = object
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|values| values.first())
    {
        return scalar_text(first);
    }
    match object.get("type") {
        Some(Value::String(kind)) => scalar_sample(kind),
        Some(other) => scalar_text(other),
        None => "string".to_owned(),
    }
}

fn scalar_sample(kind: &str) -> String {
    match kind.trim() {
        "integer" | "int" | "int8" | "int16" | "int32" | "int64" => "0".to_owned(),
        "number" | "float" | "double" | "decimal" => "0".to_owned(),
        "boolean" | "bool" => "true".to_owned(),
        "datetime" => "2024-01-01T00:00:00Z".to_owned(),
        "date-only" => "2024-01-01".to_owned(),
        "time-only" => "00:00:00".to_owned(),
        "datetime-only" => "2024-01-01T00:00:00".to_owned(),
        _ => "string".to_owned(),
    }
}

fn description_of(value: &Value) -> Option<String> {
    text_of(value, "description")
}

fn read_body(
    declared: &Value,
    spec: &Spec,
    out: &mut Import,
    location: &str,
) -> Option<(Body, String)> {
    let bodies = declared.as_object()?;
    let pick = bodies
        .keys()
        .find(|key| key.to_ascii_lowercase().contains("json"))
        .or_else(|| {
            bodies
                .keys()
                .find(|key| key.to_ascii_lowercase().contains("x-www-form-urlencoded"))
        })
        .or_else(|| {
            bodies
                .keys()
                .find(|key| key.to_ascii_lowercase().starts_with("multipart/"))
        })
        .or_else(|| bodies.keys().next())?
        .clone();
    if bodies.len() > 1 {
        out.report
            .approximations
            .push(Note::new(location, "body-variants"));
    }
    let media = bodies.get(&pick)?;
    let lower = pick.to_ascii_lowercase();
    if lower.contains("x-www-form-urlencoded") {
        let fields = form_fields(media, spec, false);
        return Some((fields_body(BodyType::Urlencoded, fields), pick));
    }
    if lower.starts_with("multipart/") {
        let fields = form_fields(media, spec, true);
        return Some((fields_body(BodyType::Form, fields), pick));
    }
    let kind = body_type_for(&pick);
    let value = media_values(media, spec)
        .into_iter()
        .next()
        .map(|(_, value)| value);
    let content = value.as_ref().map(body_text).unwrap_or_default();
    Some((text_body(kind, content), pick))
}

fn media_values(media: &Value, spec: &Spec) -> Vec<(Option<String>, Value)> {
    let Some(object) = media.as_object() else {
        return Vec::new();
    };
    if let Some(examples) = object.get("examples").and_then(Value::as_object) {
        let named: Vec<(Option<String>, Value)> = examples
            .iter()
            .map(|(name, example)| {
                let value = example.get("value").unwrap_or(example);
                (Some(name.clone()), value.clone())
            })
            .collect();
        if !named.is_empty() {
            return named;
        }
    }
    if let Some(example) = object.get("example") {
        return vec![(None, example.clone())];
    }
    if object.get("type").is_some()
        || object.get("properties").is_some()
        || object.get("schema").is_some()
    {
        let value = sample_type(media, spec, 0);
        if !value.is_null() {
            return vec![(None, value)];
        }
    }
    Vec::new()
}

fn body_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

fn form_fields(media: &Value, spec: &Spec, multipart: bool) -> Vec<FormField> {
    let example = media.get("example").and_then(Value::as_object);
    let mut fields = Vec::new();
    if let Some(properties) = properties_of(media, spec, 0) {
        for (name, prop) in properties {
            let file = multipart && is_file_type(prop, spec, 0);
            let value = example
                .and_then(|example| example.get(name))
                .map(scalar_text)
                .unwrap_or_else(|| scalar_text(&sample_type(prop, spec, 0)));
            fields.push(FormField {
                name: name.clone(),
                kind: multipart.then_some(if file {
                    FieldType::File
                } else {
                    FieldType::Text
                }),
                value: if file { None } else { Some(value) },
                src: None,
                content_type: None,
                enabled: true,
                extra: Map::new(),
            });
        }
    } else if let Some(example) = example {
        for (name, value) in example {
            fields.push(FormField {
                name: name.clone(),
                kind: multipart.then_some(FieldType::Text),
                value: Some(scalar_text(value)),
                src: None,
                content_type: None,
                enabled: true,
                extra: Map::new(),
            });
        }
    }
    fields
}

fn properties_of<'a>(
    ty: &'a Value,
    spec: &'a Spec,
    depth: usize,
) -> Option<&'a JsonMap<String, Value>> {
    if depth > 8 {
        return None;
    }
    if let Some(properties) = ty.get("properties").and_then(Value::as_object) {
        return Some(properties);
    }
    let name = ty.get("type").and_then(Value::as_str)?;
    let defined = spec.types.get(name)?;
    properties_of(defined, spec, depth + 1)
}

fn is_file_type(ty: &Value, spec: &Spec, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    if ty.get("fileTypes").is_some() {
        return true;
    }
    match ty.get("type") {
        Some(Value::String(name)) if name == "file" => true,
        Some(Value::String(name)) => spec
            .types
            .get(name)
            .is_some_and(|defined| is_file_type(defined, spec, depth + 1)),
        Some(Value::Array(items)) => items.iter().any(|item| is_file_type(item, spec, depth + 1)),
        _ => ty.as_str() == Some("file"),
    }
}

fn sample_type(ty: &Value, spec: &Spec, depth: usize) -> Value {
    if depth > 8 {
        return Value::Null;
    }
    if let Some(object) = ty.as_object() {
        for key in ["example", "default", "const"] {
            if let Some(value) = object.get(key) {
                return value.clone();
            }
        }
        if let Some(first) = object
            .get("enum")
            .and_then(Value::as_array)
            .and_then(|values| values.first())
        {
            return first.clone();
        }
        if let Some(properties) = object.get("properties").and_then(Value::as_object) {
            let mut map = JsonMap::new();
            for (name, property) in properties {
                map.insert(name.clone(), sample_type(property, spec, depth + 1));
            }
            return Value::Object(map);
        }
        if let Some(items) = object.get("items") {
            return Value::Array(vec![sample_type(items, spec, depth + 1)]);
        }
        if let Some(inner) = object.get("type") {
            return sample_type(inner, spec, depth + 1);
        }
        if let Some(schema) = object.get("schema") {
            return sample_schema(schema);
        }
        return Value::Null;
    }
    let Some(name) = ty.as_str() else {
        return Value::Null;
    };
    let name = name.trim();
    if let Some(base) = name.strip_suffix("[]") {
        return Value::Array(vec![sample_type(
            &Value::String(base.to_owned()),
            spec,
            depth + 1,
        )]);
    }
    if name.contains('|') {
        for part in name.split('|').map(str::trim) {
            if part != "nil" {
                return sample_type(&Value::String(part.to_owned()), spec, depth + 1);
            }
        }
        return Value::Null;
    }
    if let Some(defined) = spec.types.get(name) {
        return sample_type(defined, spec, depth + 1);
    }
    scalar_sample_value(name)
}

fn scalar_sample_value(kind: &str) -> Value {
    match kind {
        "string" => json!("string"),
        "integer" | "int" | "int8" | "int16" | "int32" | "int64" => json!(0),
        "number" | "float" | "double" | "decimal" => json!(0),
        "boolean" | "bool" => json!(true),
        "object" => json!({}),
        "array" => json!([]),
        "datetime" => json!("2024-01-01T00:00:00Z"),
        "date-only" => json!("2024-01-01"),
        "time-only" => json!("00:00:00"),
        "datetime-only" => json!("2024-01-01T00:00:00"),
        "file" => json!(""),
        _ => Value::Null,
    }
}

fn sample_schema(schema: &Value) -> Value {
    match schema {
        Value::String(text) => serde_json::from_str::<Value>(text)
            .ok()
            .map(|value| crate::openapi::sample_schema(&value))
            .unwrap_or(Value::Null),
        Value::Object(_) => crate::openapi::sample_schema(schema),
        _ => Value::Null,
    }
}

fn response_examples(
    responses: &Value,
    spec: &Spec,
    ids: Ids<'_>,
    out: &mut Import,
    location: &str,
) -> Vec<Example> {
    let mut out_examples = Vec::new();
    for (code, response) in responses.as_object().into_iter().flatten() {
        let Ok(status) = code.parse::<u16>() else {
            if code != "default" {
                out.report
                    .approximations
                    .push(Note::new(location, "raml-response").arg("code", code.clone()));
            }
            continue;
        };
        let description = text_of(response, "description");
        let response_headers: Vec<KeyValue> = response
            .get("headers")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(name, prop)| kv(name.clone(), param_sample(prop)))
            .collect();
        let Some(bodies) = response.get("body").and_then(Value::as_object) else {
            continue;
        };
        let Some(media_type) = bodies
            .keys()
            .find(|key| key.to_ascii_lowercase().contains("json"))
            .or_else(|| bodies.keys().next())
            .cloned()
        else {
            continue;
        };
        let Some(media) = bodies.get(&media_type) else {
            continue;
        };
        let values = media_values(media, spec);
        if values.is_empty() {
            continue;
        }
        let default_name = description
            .as_deref()
            .filter(|d| !d.is_empty() && d.chars().count() <= 64)
            .map(str::to_owned)
            .unwrap_or_else(|| code.clone());
        for (name, value) in values {
            let mut headers = response_headers.clone();
            if !headers
                .iter()
                .any(|h| h.name.eq_ignore_ascii_case("content-type"))
            {
                headers.push(kv("Content-Type", media_type.clone()));
            }
            out_examples.push(Example {
                format: uf_model::collection::FORMAT,
                id: ids(),
                name: name.unwrap_or_else(|| default_name.clone()),
                order: None,
                request: None,
                response: ExampleResponse {
                    status,
                    headers,
                    body: Some(body_text(&value)),
                    extra: Map::new(),
                },
                extra: Map::new(),
            });
        }
    }
    out_examples
}
