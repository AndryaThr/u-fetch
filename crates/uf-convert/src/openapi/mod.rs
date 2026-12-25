//! OpenAPI 3.0/3.1/3.2 et Swagger 2.0 → IR (plan 22). JSON ou YAML ; `$ref`
//! internes, et externes fournis par [`Input::files`]. Un dossier par tag ;
//! serveur → variable `baseUrl` ; schémas de sécurité → auth ; exemples tirés
//! de `example(s)` ou générés depuis le schéma.

pub mod check;
mod export;
mod grammar;
pub mod sync;

use std::collections::BTreeMap;

use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    ApiKeyIn, AuthConfig, Body, BodyType, Example, ExampleResponse, FieldType, FormField, KeyValue,
    Request,
};
use uf_model::node::{Map, Node};
use uf_model::slug::slugify;

pub use export::{export, update, write_like};

use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, body_type_for, folder, invalid, kv, put_ext,
    request, text_body,
};

const FORMAT: &str = "openapi";
const METHODS: &[&str] = &[
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];
/// Profondeur maximale des `$ref` et des exemples générés (schémas récursifs).
const MAX_DEPTH: usize = 12;

/// Détection : clé `openapi: 3.x` ou `swagger: 2.0` à la racine.
pub fn detect(value: &Value) -> bool {
    value
        .get("openapi")
        .and_then(Value::as_str)
        .is_some_and(|v| v.starts_with('3'))
        || value.get("swagger").and_then(Value::as_str) == Some("2.0")
}

/// Lecture JSON, sinon YAML (sous-ensemble du format de collection).
pub fn parse_document(text: &str) -> Result<Value, CoreError> {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with('{') {
        return serde_json::from_str(trimmed).map_err(|e| invalid(FORMAT, e.to_string()));
    }
    let doc = uf_store::yaml::parse(text)?;
    Ok(crate::ir::node_to_json(&doc.root))
}

pub(crate) struct Spec<'a> {
    pub root: Value,
    pub files: &'a BTreeMap<String, Vec<u8>>,
    pub external: BTreeMap<String, Value>,
}

impl Spec<'_> {
    /// Cible d'un `$ref` (`#/a/b`, `fichier.yaml#/a`, `fichier.json`).
    fn target(&mut self, reference: &str) -> Option<Value> {
        let (file, pointer) = reference.split_once('#').unwrap_or((reference, ""));
        let pointer = pointer.replace("~1", "/").replace("~0", "~");
        let document = if file.is_empty() {
            &self.root
        } else {
            if !self.external.contains_key(file) {
                let bytes = self.files.get(file.trim_start_matches("./"))?;
                let value = parse_document(&String::from_utf8_lossy(bytes)).ok()?;
                self.external.insert(file.to_owned(), value);
            }
            self.external.get(file)?
        };
        if pointer.is_empty() {
            Some(document.clone())
        } else {
            document.pointer(&pointer).cloned()
        }
    }

    /// Valeur avec ses `$ref` remplacées (profondeur bornée).
    pub(crate) fn resolve(&mut self, value: &Value, depth: usize) -> Value {
        if depth > MAX_DEPTH {
            return Value::Null;
        }
        match value {
            Value::Object(map) => {
                if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
                    let target = self.target(reference).unwrap_or(Value::Null);
                    return self.resolve(&target, depth + 1);
                }
                Value::Object(
                    map.iter()
                        .map(|(k, v)| (k.clone(), self.resolve(v, depth + 1)))
                        .collect(),
                )
            }
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.resolve(v, depth + 1)).collect())
            }
            other => other.clone(),
        }
    }
}

fn str_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Exemple d'après un schéma (déjà résolu).
pub(crate) fn sample(schema: &Value, depth: usize) -> Value {
    if depth > MAX_DEPTH {
        return Value::Null;
    }
    for key in ["example", "default", "const"] {
        if let Some(v) = schema.get(key) {
            return v.clone();
        }
    }
    if let Some(Value::Array(examples)) = schema.get("examples")
        && let Some(first) = examples.first()
    {
        return first.clone();
    }
    if let Some(Value::Array(values)) = schema.get("enum")
        && let Some(first) = values.first()
    {
        return first.clone();
    }
    if let Some(Value::Array(parts)) = schema.get("allOf") {
        let mut merged = JsonMap::new();
        for part in parts {
            if let Value::Object(map) = sample(part, depth + 1) {
                merged.extend(map);
            }
        }
        return Value::Object(merged);
    }
    for key in ["oneOf", "anyOf"] {
        if let Some(Value::Array(parts)) = schema.get(key)
            && let Some(first) = parts.first()
        {
            return sample(first, depth + 1);
        }
    }
    let kind = match schema.get("type") {
        Some(Value::String(t)) => t.as_str(),
        Some(Value::Array(types)) => types
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null")
            .unwrap_or("null"),
        _ if schema.get("properties").is_some() => "object",
        _ if schema.get("items").is_some() => "array",
        _ => "",
    };
    match kind {
        "object" => Value::Object(
            schema
                .get("properties")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter(|(_, p)| p.get("readOnly").and_then(Value::as_bool) != Some(true))
                .map(|(k, p)| (k.clone(), sample(p, depth + 1)))
                .collect(),
        ),
        "array" => Value::Array(
            schema
                .get("items")
                .map(|items| vec![sample(items, depth + 1)])
                .unwrap_or_default(),
        ),
        "integer" => json!(schema.get("minimum").and_then(Value::as_i64).unwrap_or(0)),
        "number" => json!(schema.get("minimum").and_then(Value::as_f64).unwrap_or(0.0)),
        "boolean" => json!(true),
        "string" => json!(match schema.get("format").and_then(Value::as_str) {
            Some("date-time") => "2024-01-01T00:00:00Z",
            Some("date") => "2024-01-01",
            Some("email") => "user@example.com",
            Some("uuid") => "00000000-0000-4000-8000-000000000000",
            Some("uri" | "url") => "https://example.com",
            Some("byte") => "",
            _ => "string",
        }),
        _ => Value::Null,
    }
}

/// Exemple de valeur pour un schéma JSON déjà résolu (sans `$ref`) : `example`,
/// `examples`, `default` et `enum` d'abord, sinon une valeur par type et format.
pub fn sample_schema(schema: &Value) -> Value {
    sample(schema, 0)
}

/// Exemple d'un objet `MediaType`/`Parameter` : `example`, `examples`, sinon le schéma.
fn media_example(media: &Value) -> Option<Value> {
    if let Some(v) = media.get("example") {
        return Some(v.clone());
    }
    if let Some(Value::Object(examples)) = media.get("examples")
        && let Some((_, first)) = examples.iter().next()
        && let Some(v) = first.get("value")
    {
        return Some(v.clone());
    }
    media.get("schema").map(|s| sample(s, 0))
}

/// Morceaux d'un chemin : texte, puis nom du `{var}` qui le suit, écrit entre
/// `open` et `close`. Une accolade qui n'entoure pas un nom de variable
/// (`{a b}`, `{a/b}`) reste du texte.
fn template_parts<'p>(
    path: &'p str,
    (open, close): (&'static str, &'static str),
) -> impl Iterator<Item = (&'p str, Option<&'p str>)> {
    let mut rest = Some(path);
    std::iter::from_fn(move || {
        let text = rest?;
        let variable = text.match_indices('{').find_map(|(start, _)| {
            let (name, after) = text[start..].strip_prefix(open)?.split_once(close)?;
            let valid = !name.is_empty()
                && !name.contains(|c: char| c.is_whitespace() || matches!(c, '{' | '/'));
            valid.then_some((start, name, after))
        });
        rest = variable.map(|(_, _, after)| after);
        Some(match variable {
            Some((start, name, _)) => (&text[..start], Some(name)),
            None => (text, None),
        })
    })
}

/// `/{var}` du chemin → `/:var`, paramètre de chemin du modèle. Une variable qui
/// n'occupe pas tout son segment (`/{nom}.json`) devient `{{var}}`, comme dans
/// Postman : le modèle ne remplace que des segments entiers.
fn path_template(path: &str) -> String {
    let segments: Vec<String> = path
        .split('/')
        .map(|segment| match whole_segment(segment) {
            Some(name) => format!(":{name}"),
            None => template_parts(segment, PATH)
                .map(|(text, name)| match name {
                    Some(name) => format!("{text}{{{{{name}}}}}"),
                    None => text.to_owned(),
                })
                .collect(),
        })
        .collect();
    segments.join("/")
}

/// Nom de la variable qui occupe tout le segment.
fn whole_segment(segment: &str) -> Option<&str> {
    let mut parts = template_parts(segment, PATH);
    match (parts.next(), parts.next()) {
        (Some(("", Some(name))), Some(("", None))) => Some(name),
        _ => None,
    }
}

/// Accolades des variables : d'OpenAPI, puis du modèle.
const PATH: (&str, &str) = ("{", "}");
const VARIABLE: (&str, &str) = ("{{", "}}");

/// Noms des `{var}` d'un chemin.
fn template_names(path: &str) -> Vec<String> {
    template_parts(path, PATH)
        .filter_map(|(_, name)| name.map(str::to_owned))
        .collect()
}

/// `{var}` d'une URL de serveur → `{{var}}`.
pub(crate) fn server_template(url: &str) -> String {
    url.replace('{', "{{").replace('}', "}}")
}

/// Flux d'OpenAPI et flux du modèle, par préférence.
const FLOWS: &[(&str, &str)] = &[
    ("authorizationCode", "authorization_code"),
    ("clientCredentials", "client_credentials"),
    ("password", "password"),
    ("implicit", "implicit"),
];

/// Schéma `oauth2` : son premier flux connu (Swagger 2 n'en a qu'un, à plat).
fn oauth2(scheme: &Value) -> AuthConfig {
    let swagger = match str_of(scheme, "flow").as_deref() {
        Some("accessCode") => Some("authorization_code"),
        Some("application") => Some("client_credentials"),
        Some("password") => Some("password"),
        Some(_) => Some("implicit"),
        None => None,
    };
    let (grant, flow) = swagger.map_or_else(
        || {
            FLOWS
                .iter()
                .find_map(|(theirs, ours)| Some((*ours, scheme.get("flows")?.get(*theirs)?)))
                .unwrap_or(("authorization_code", &Value::Null))
        },
        |grant| (grant, scheme),
    );
    let mut map = Map::new();
    let mut put = |key: &str, value: String| {
        if !value.is_empty() {
            map.push(key.to_owned(), Node::string(value));
        }
    };
    put("type", "oauth2".into());
    put("grant", grant.into());
    put(
        "authUrl",
        str_of(flow, "authorizationUrl").unwrap_or_default(),
    );
    put("tokenUrl", str_of(flow, "tokenUrl").unwrap_or_default());
    put("clientId", "{{clientId}}".into());
    if grant != "implicit" {
        put("clientSecret", "{{clientSecret}}".into());
    }
    if grant == "password" {
        put("username", "{{username}}".into());
        put("password", "{{password}}".into());
    }
    let scopes = flow.get("scopes").and_then(Value::as_object);
    let scopes: Vec<&str> = scopes
        .into_iter()
        .flat_map(|s| s.keys())
        .map(|s| &**s)
        .collect();
    put("scope", scopes.join(" "));
    AuthConfig::OAuth2(map)
}

/// Schéma de sécurité → auth du modèle.
fn security_auth(
    scheme: &Value,
    name: &str,
    location: &str,
    import: &mut Import,
) -> Option<AuthConfig> {
    let kind = scheme.get("type").and_then(Value::as_str).unwrap_or("");
    let http = scheme
        .get("scheme")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    Some(match (kind, http.as_str()) {
        ("http", "basic") | ("basic", _) => AuthConfig::Basic {
            username: "{{username}}".to_owned(),
            password: "{{password}}".to_owned(),
        },
        ("http", "bearer") => AuthConfig::Bearer {
            token: "{{token}}".to_owned(),
            prefix: None,
        },
        ("http", "digest") => AuthConfig::Digest {
            username: "{{username}}".to_owned(),
            password: "{{password}}".to_owned(),
        },
        ("apiKey", _) => {
            let place = match scheme.get("in").and_then(Value::as_str) {
                Some("query") => ApiKeyIn::Query,
                Some("header") => ApiKeyIn::Header,
                _ => {
                    import.report.approximations.push(
                        Note::new(location, "auth-apikey-cookie").arg("name", name.to_owned()),
                    );
                    ApiKeyIn::Header
                }
            };
            AuthConfig::ApiKey {
                key: str_of(scheme, "name").unwrap_or_else(|| name.to_owned()),
                value: "{{apiKey}}".to_owned(),
                place,
            }
        }
        ("oauth2", _) => oauth2(scheme),
        _ => {
            import
                .report
                .approximations
                .push(Note::new(location, "auth-unsupported").arg("type", kind.to_owned()));
            let mut map = Map::new();
            map.push("type", Node::string(kind));
            AuthConfig::Other(map)
        }
    })
}

/// Auth d'une liste `security` (première exigence reconnue ; `[]` → aucune).
fn security(
    requirements: &Value,
    schemes: &Value,
    location: &str,
    import: &mut Import,
) -> Option<AuthConfig> {
    let list = requirements.as_array()?;
    if list.is_empty()
        || list
            .iter()
            .any(|r| r.as_object().is_some_and(JsonMap::is_empty))
    {
        return Some(AuthConfig::None);
    }
    let name = list.first()?.as_object()?.keys().next()?.clone();
    let scheme = schemes.get(&name)?;
    security_auth(scheme, &name, location, import)
}

fn body_from_media(content_type: &str, media: &Value) -> Body {
    let lower = content_type.to_ascii_lowercase();
    if lower.contains("x-www-form-urlencoded") || lower.starts_with("multipart/") {
        let form = lower.starts_with("multipart/");
        let schema = media.get("schema").cloned().unwrap_or_default();
        let example = media_example(media).unwrap_or_default();
        let fields = schema
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(name, prop)| {
                let file = prop.get("format").and_then(Value::as_str) == Some("binary")
                    || prop.get("type").and_then(Value::as_str) == Some("file");
                FormField {
                    name: name.clone(),
                    kind: form.then_some(if file {
                        FieldType::File
                    } else {
                        FieldType::Text
                    }),
                    value: (!file).then(|| {
                        example
                            .get(name)
                            .map(scalar_text)
                            .unwrap_or_else(|| scalar_text(&sample(prop, 0)))
                    }),
                    src: None,
                    content_type: None,
                    enabled: true,
                    extra: Map::new(),
                }
            })
            .collect();
        return Body {
            kind: if form {
                BodyType::Form
            } else {
                BodyType::Urlencoded
            },
            content: None,
            src: None,
            fields,
            extra: Map::new(),
        };
    }
    if lower.contains("octet-stream") || lower.starts_with("image/") {
        return Body {
            kind: BodyType::Binary,
            content: None,
            src: None,
            fields: Vec::new(),
            extra: Map::new(),
        };
    }
    let kind = body_type_for(content_type);
    let content = match media_example(media) {
        // Un JSON à trous (`{"id": {{id}}}`) n'est décrit que par un texte.
        Some(Value::String(s)) if kind != BodyType::Json || s.contains("{{") => s,
        Some(value) if kind == BodyType::Json => {
            serde_json::to_string_pretty(&value).unwrap_or_default()
        }
        Some(value) => scalar_text(&value),
        None => String::new(),
    };
    text_body(kind, content)
}

fn examples(responses: &Value, ids: Ids<'_>) -> Vec<Example> {
    responses
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(code, response)| {
            let mut out = Vec::new();
            let content = response.get("content").and_then(Value::as_object);
            let first = content.and_then(|c| c.iter().next());
            let (Ok(status), Some((content_type, media))) = (code.parse::<u16>(), first) else {
                return out;
            };
            let mut push = |name: String, body: Value| {
                out.push(Example {
                    format: uf_model::collection::FORMAT,
                    id: ids(),
                    name,
                    order: None,
                    request: None,
                    response: ExampleResponse {
                        status,
                        headers: vec![kv("Content-Type", content_type.clone())],
                        body: Some(match body {
                            Value::String(s) => s,
                            other => serde_json::to_string_pretty(&other).unwrap_or_default(),
                        }),
                        extra: Map::new(),
                    },
                    extra: Map::new(),
                });
            };
            // Plusieurs exemples nommés : un par exemple ; sinon un par statut.
            let named = media.get("examples").and_then(Value::as_object);
            let named: Vec<_> = named
                .into_iter()
                .flatten()
                .filter_map(|(key, e)| {
                    let name = str_of(e, "summary").unwrap_or_else(|| key.clone());
                    Some((name, e.get("value")?.clone()))
                })
                .collect();
            if named.len() > 1 {
                named.into_iter().for_each(|(name, body)| push(name, body));
            } else if let Some(body) = media_example(media) {
                let name = str_of(response, "description")
                    .filter(|d| !d.is_empty() && d.len() <= 64)
                    .unwrap_or_else(|| code.clone());
                push(name, body);
            }
            out
        })
        .collect()
}

struct Context {
    swagger: bool,
    schemes: Value,
    consumes: Vec<String>,
}

/// Opération à convertir : chemin, méthode, paramètres communs du chemin.
struct Operation<'v> {
    path: &'v str,
    method: &'v str,
    shared: &'v [Value],
    op: &'v Value,
}

fn operation(
    spec: &mut Spec<'_>,
    context: &Context,
    Operation {
        path,
        method,
        shared,
        op,
    }: Operation<'_>,
    ids: Ids<'_>,
    import: &mut Import,
) -> (Option<String>, Request, Vec<Example>) {
    let location = format!("paths.{path}.{method}");
    let name = str_of(op, "summary")
        .filter(|s| !s.is_empty())
        .or_else(|| str_of(op, "operationId"))
        .unwrap_or_else(|| format!("{} {path}", method.to_uppercase()));
    let mut out = request(
        ids(),
        name,
        &method.to_uppercase(),
        format!("{{{{baseUrl}}}}{}", path_template(path)),
    );
    out.docs = str_of(op, "description").filter(|d| !d.is_empty());
    let mut params: Vec<Value> = shared.to_vec();
    if let Some(Value::Array(own)) = op.get("parameters") {
        for p in own {
            let p = spec.resolve(p, 0);
            params.retain(|q| !(q.get("name") == p.get("name") && q.get("in") == p.get("in")));
            params.push(p);
        }
    }
    let mut swagger_form: Vec<(String, Value)> = Vec::new();
    let mut cookies = Vec::new();
    for p in &params {
        let Some(name) = str_of(p, "name") else {
            continue;
        };
        let required = p.get("required").and_then(Value::as_bool).unwrap_or(false);
        let value = media_example(p)
            .or_else(|| context.swagger.then(|| sample(p, 0)))
            .map(|v| scalar_text(&v))
            .unwrap_or_default();
        let entry = KeyValue {
            name: name.clone(),
            value: Some(value.clone()),
            enabled: required,
            description: str_of(p, "description").filter(|d| !d.is_empty()),
            extra: Map::new(),
        };
        match p.get("in").and_then(Value::as_str) {
            Some("query") => out.params.push(entry),
            Some("header") => out.headers.push(KeyValue {
                enabled: true,
                ..entry
            }),
            Some("path") => {
                let entry = KeyValue {
                    enabled: true,
                    ..entry
                };
                let variables = &mut import.root.variables;
                if path.split('/').any(|s| whole_segment(s) == Some(&name)) {
                    out.path_params.push(entry);
                } else if !variables.iter().any(|v| v.name == name) {
                    variables.push(entry);
                }
            }
            Some("cookie") => cookies.push(format!("{name}={value}")),
            Some("body") => {
                let schema = p.get("schema").cloned().unwrap_or_default();
                let body = schema
                    .get("example")
                    .cloned()
                    .unwrap_or_else(|| sample(&schema, 0));
                out.body = Some(text_body(
                    BodyType::Json,
                    serde_json::to_string_pretty(&body).unwrap_or_default(),
                ));
                out.headers.push(kv("Content-Type", "application/json"));
            }
            Some("formData") => swagger_form.push((name, p.clone())),
            _ => {}
        }
    }
    if !cookies.is_empty() {
        out.headers.push(kv("Cookie", cookies.join("; ")));
        import
            .report
            .approximations
            .push(Note::new(&location, "cookie-params"));
    }
    if !swagger_form.is_empty() {
        let consumes: Vec<String> = op
            .get("consumes")
            .and_then(Value::as_array)
            .map(|c| {
                c.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_else(|| context.consumes.clone());
        let multipart = consumes.iter().any(|c| c.starts_with("multipart/"))
            || swagger_form
                .iter()
                .any(|(_, p)| p.get("type").and_then(Value::as_str) == Some("file"));
        let schema = json!({
            "type": "object",
            "properties": swagger_form.iter().cloned().collect::<JsonMap<String, Value>>(),
        });
        let content_type = if multipart {
            "multipart/form-data"
        } else {
            "application/x-www-form-urlencoded"
        };
        out.body = Some(body_from_media(content_type, &json!({ "schema": schema })));
    }
    if let Some(body) = op.get("requestBody").map(|b| spec.resolve(b, 0))
        && let Some((content_type, media)) = body
            .get("content")
            .and_then(Value::as_object)
            .and_then(|c| {
                c.iter()
                    .find(|(k, _)| body_type_for(k) == BodyType::Json)
                    .or_else(|| c.iter().next())
            })
    {
        out.body = Some(body_from_media(content_type, media));
        if !content_type.starts_with("multipart/") {
            out.headers.push(kv("Content-Type", content_type.clone()));
        }
    }
    // Sans `security` propre, la requête hérite de la racine (sécurité globale).
    if let Some(requirements) = op.get("security") {
        out.auth = security(requirements, &context.schemes, &location, import);
    }
    let responses = op
        .get("responses")
        .map(|r| spec.resolve(r, 0))
        .unwrap_or_default();
    let examples = examples(&responses, ids);
    let mut ext = JsonMap::new();
    if let Some(id) = op.get("operationId") {
        ext.insert("operationId".into(), id.clone());
    }
    put_ext(&mut out.extra, FORMAT, Value::Object(ext));
    if op.get("deprecated").and_then(Value::as_bool) == Some(true) {
        import
            .report
            .approximations
            .push(Note::new(&location, "deprecated"));
    }
    let tag = op
        .get("tags")
        .and_then(Value::as_array)
        .and_then(|t| t.first())
        .and_then(Value::as_str)
        .map(str::to_owned);
    (tag, out, examples)
}

/// Importe une spécification OpenAPI ou Swagger.
pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let root = parse_document(&input.text())?;
    if !detect(&root) {
        return Err(crate::ir::unknown_format(input));
    }
    let swagger = root.get("swagger").is_some();
    let mut spec = Spec {
        root,
        files: &input.files,
        external: BTreeMap::new(),
    };
    let info = spec.root.get("info").cloned().unwrap_or_default();
    let name = str_of(&info, "title").unwrap_or_else(|| "OpenAPI".to_owned());
    let mut out = Import::new(Format::Openapi, name, ids());
    out.root.docs = str_of(&info, "description").filter(|d| !d.is_empty());

    // Serveur → `baseUrl` ; variables de serveur → variables de collection.
    let base = if swagger {
        let scheme = spec
            .root
            .pointer("/schemes/0")
            .and_then(Value::as_str)
            .unwrap_or("https");
        let host = str_of(&spec.root, "host").unwrap_or_else(|| "localhost".to_owned());
        let base_path = str_of(&spec.root, "basePath").unwrap_or_default();
        format!("{scheme}://{host}{}", base_path.trim_end_matches('/'))
    } else {
        let server = spec.root.pointer("/servers/0").cloned().unwrap_or_default();
        if let Some(Value::Object(vars)) = server.get("variables") {
            for (name, var) in vars {
                out.root.variables.push(KeyValue {
                    name: name.clone(),
                    value: var.get("default").map(scalar_text),
                    enabled: true,
                    description: str_of(var, "description"),
                    extra: Map::new(),
                });
            }
        }
        server_template(
            str_of(&server, "url")
                .unwrap_or_else(|| "/".to_owned())
                .trim_end_matches('/'),
        )
    };
    out.root.variables.insert(0, kv("baseUrl", base));

    let schemes_pointer = if swagger {
        "/securityDefinitions"
    } else {
        "/components/securitySchemes"
    };
    let schemes = spec
        .root
        .pointer(schemes_pointer)
        .cloned()
        .unwrap_or_default();
    let schemes = spec.resolve(&schemes, 0);
    if let Some(requirements) = spec.root.get("security").cloned() {
        out.root.auth = security(&requirements, &schemes, "security", &mut out);
    }
    let context = Context {
        swagger,
        schemes,
        consumes: spec
            .root
            .get("consumes")
            .and_then(Value::as_array)
            .map(|c| {
                c.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    };

    // Dossiers dans l'ordre des tags déclarés, puis dans l'ordre d'apparition.
    let mut folders: Vec<(String, Vec<ImportItem>)> = spec
        .root
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| str_of(t, "name"))
        .map(|t| (t, Vec::new()))
        .collect();
    let tag_docs: BTreeMap<String, String> = spec
        .root
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| Some((str_of(t, "name")?, str_of(t, "description")?)))
        .collect();
    let mut loose = Vec::new();
    let paths = spec.root.get("paths").cloned().unwrap_or_default();
    for (path, item) in paths.as_object().into_iter().flatten() {
        let item = spec.resolve(item, 0);
        let shared: Vec<Value> = item
            .get("parameters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for method in METHODS {
            let Some(op) = item.get(*method) else {
                continue;
            };
            let operation_ref = Operation {
                path,
                method,
                shared: &shared,
                op,
            };
            let (tag, request, examples) =
                operation(&mut spec, &context, operation_ref, ids, &mut out);
            out.report.imported += 1;
            let entry = ImportItem::Request { request, examples };
            match tag {
                Some(tag) => match folders.iter_mut().find(|(t, _)| *t == tag) {
                    Some((_, items)) => items.push(entry),
                    None => folders.push((tag, vec![entry])),
                },
                None => loose.push(entry),
            }
        }
    }
    for (tag, children) in folders {
        if children.is_empty() {
            continue;
        }
        let mut f = folder(ids(), Some(tag.clone()));
        f.docs = tag_docs.get(&tag).cloned();
        out.items.push(ImportItem::Folder {
            folder: f,
            children,
        });
    }
    out.items.extend(loose);
    if !swagger && spec.root.get("webhooks").is_some() {
        out.report
            .ignored
            .push(Note::new("webhooks", "openapi-webhooks"));
    }
    // La spec reste avec la collection, qui la suit. Ses voisins cités aussi.
    let stem = slugify(&out.name);
    let extension = if input.text().trim_start().starts_with('{') {
        "json"
    } else {
        "yaml"
    };
    let dir = if spec.external.is_empty() {
        "specs".to_owned()
    } else {
        format!("specs/{stem}")
    };
    let path = format!("{dir}/{stem}.{extension}");
    out.files.push((path.clone(), input.bytes.clone()));
    for file in spec.external.keys() {
        let name = file.trim_start_matches("./");
        if let Some(bytes) = input.files.get(name) {
            out.files.push((format!("{dir}/{name}"), bytes.clone()));
        }
    }
    out.spec = Some(path);
    Ok(out)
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

    const SPEC: &str = r##"{
      "openapi": "3.1.0",
      "info": { "title": "Shop", "version": "1" },
      "servers": [ { "url": "https://{env}.example.test/v1", "variables": { "env": { "default": "api" } } } ],
      "security": [ { "bearer": [] } ],
      "tags": [ { "name": "products", "description": "Catalogue" } ],
      "paths": {
        "/products/{id}": {
          "parameters": [ { "name": "id", "in": "path", "required": true, "schema": { "type": "integer", "example": 3 } } ],
          "get": { "tags": ["products"], "summary": "Get product", "operationId": "getProduct",
            "parameters": [ { "name": "fields", "in": "query", "schema": { "type": "string" } } ],
            "responses": { "200": { "description": "OK", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Product" } } } } } }
        },
        "/products": {
          "post": { "tags": ["products"], "summary": "Create",
            "requestBody": { "content": { "application/json": { "schema": { "$ref": "external.json#/Product" } } } },
            "responses": { "201": { "description": "Created" } } }
        },
        "/health": { "get": { "security": [], "responses": { "200": { "description": "ok" } } } },
        "/upload": { "post": { "requestBody": { "content": { "multipart/form-data": { "schema": { "type": "object",
            "properties": { "file": { "type": "string", "format": "binary" }, "label": { "type": "string" } } } } } },
            "responses": {} } }
      },
      "components": {
        "securitySchemes": { "bearer": { "type": "http", "scheme": "bearer" } },
        "schemas": { "Product": { "type": "object", "properties": {
          "id": { "type": "integer", "readOnly": true }, "name": { "type": "string", "example": "Lamp" },
          "parent": { "$ref": "#/components/schemas/Product" } } } }
      }
    }"##;

    /// `/files/{name}.json` : le modèle ne remplace que des segments entiers.
    #[test]
    fn a_variable_inside_a_segment_becomes_a_collection_variable() {
        let text = r#"{"openapi":"3.0.0","info":{"title":"F","version":"1"},"paths":{
            "/files/{name}.json":{"get":{"parameters":[{"name":"name","in":"path",
            "required":true,"schema":{"type":"string"},"example":"a"}]}}}}"#;
        let out = import(&Input::new("f.json", text.as_bytes()), &mut || "id".into()).unwrap();
        let ImportItem::Request { request, .. } = &out.items[0] else {
            panic!("{:?}", out.items);
        };
        assert_eq!(request.url, "{{baseUrl}}/files/{{name}}.json");
        assert!(request.path_params.is_empty());
        let variable = out.root.variables.iter().find(|v| v.name == "name");
        assert_eq!(variable.unwrap().value.as_deref(), Some("a"));
    }

    #[test]
    fn only_names_between_braces_are_path_variables() {
        assert_eq!(path_template("/a/{id}/b/{x.y}"), "/a/:id/b/:x.y");
        assert_eq!(path_template("/{f}.{ext}"), "/{{f}}.{{ext}}");
        assert_eq!(path_template("/a/{id"), "/a/{id");
        assert_eq!(path_template("/a {b { c }/{id}"), "/a {b { c }/:id");
        assert_eq!(template_names("/{a}/{b c}/{d}"), ["a", "d"]);
    }

    /// Un type de contenu se compare sans tenir compte de la casse, à l'export
    /// comme à l'import : sinon le corps gagne un niveau de guillemets par aller-retour.
    #[test]
    fn a_json_body_survives_whatever_the_case_of_its_content_type() {
        let text = r#"{"openapi":"3.1.0","info":{"title":"F","version":"1"},"paths":{
            "/a":{"post":{"operationId":"a","requestBody":{"content":{
                "text/plain":{"example":"no"},
                "application/jSon":{"example":{"a":1}}}},"responses":{}}}}}"#;
        let first = import(&Input::new("f.json", text.as_bytes()), &mut || "id".into()).unwrap();
        let out = super::export::export(&first);
        let again = import(
            &Input::new("f.json", out.files[0].1.as_bytes()),
            &mut || "id".into(),
        );
        assert_eq!(again.unwrap().items, first.items);
        let ImportItem::Request { request, .. } = &first.items[0] else {
            panic!("{:?}", first.items);
        };
        let content = request.body.as_ref().unwrap().content.as_deref().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(content).unwrap(),
            json!({ "a": 1 })
        );
    }

    #[test]
    fn imports_paths_tags_servers_and_security() {
        let mut input = Input::new("spec.json", SPEC);
        input.files.insert(
            "external.json".into(),
            br#"{"Product": {"type":"object","properties":{"name":{"type":"string","example":"Desk"}}}}"#.to_vec(),
        );
        let out = import(&input, &mut counter()).unwrap();
        assert_eq!(out.name, "Shop");
        assert_eq!(out.requests(), 4);
        assert_eq!(
            out.root.variables[0].value.as_deref(),
            Some("https://{{env}}.example.test/v1")
        );
        assert_eq!(out.root.variables[1].value.as_deref(), Some("api"));
        assert!(matches!(out.root.auth, Some(AuthConfig::Bearer { .. })));
        let ImportItem::Folder { folder, children } = &out.items[0] else {
            panic!()
        };
        assert_eq!(folder.docs.as_deref(), Some("Catalogue"));
        let ImportItem::Request { request, examples } = &children[0] else {
            panic!()
        };
        assert_eq!(request.url, "{{baseUrl}}/products/:id");
        assert_eq!(request.path_params[0].value.as_deref(), Some("3"));
        assert!(!request.params[0].enabled);
        assert!(
            examples[0]
                .response
                .body
                .as_deref()
                .unwrap()
                .contains("Lamp")
        );
        let ImportItem::Request { request, .. } = &children[1] else {
            panic!()
        };
        assert!(
            request
                .body
                .as_ref()
                .unwrap()
                .content
                .as_deref()
                .unwrap()
                .contains("Desk")
        );
        let ImportItem::Request { request, .. } = &out.items[1] else {
            panic!()
        };
        assert_eq!(request.auth, Some(AuthConfig::None));
        let ImportItem::Request { request, .. } = &out.items[2] else {
            panic!()
        };
        let body = request.body.as_ref().unwrap();
        assert_eq!(body.kind, BodyType::Form);
        assert_eq!(body.fields[0].kind, Some(FieldType::File));
    }

    #[test]
    fn reads_swagger_2_in_yaml() {
        let yaml = "swagger: '2.0'\ninfo:\n  title: Pets\n  version: '1'\nhost: pets.test\nbasePath: /api\nschemes:\n  - http\npaths:\n  /pets:\n    post:\n      consumes:\n        - application/x-www-form-urlencoded\n      parameters:\n        - name: name\n          in: formData\n          type: string\n          required: true\n      responses:\n        '200':\n          description: ok\n";
        let out = import(&Input::new("pets.yaml", yaml), &mut counter()).unwrap();
        assert_eq!(
            out.root.variables[0].value.as_deref(),
            Some("http://pets.test/api")
        );
        let ImportItem::Request { request, .. } = &out.items[0] else {
            panic!()
        };
        assert_eq!(request.method, "POST");
        assert_eq!(request.body.as_ref().unwrap().kind, BodyType::Urlencoded);
    }
}
