//! Chargement des sources de mock : exemples, spec OpenAPI, GraphQL, WSDL, règles.

use std::collections::HashMap;

use serde_json::Value;
use serde_json_path::JsonPath;
use uf_core::tree::Tree;
use uf_model::CoreError;
use uf_model::collection::{Example, GraphqlTransport};
use uf_model::mock::MockRule;
use uf_store::collection::read_file;
use uf_store::file::{self, Item, Kind};
use uf_store::index::EntryKind;

use crate::chaos::Chaos;
use crate::graphql::GraphqlMock;
use crate::path::{PathPattern, url_path};
use crate::route::{Generator, RealtimeRoute, Route, Rule, SoapMock, Variant, pairs};

/// Tout ce qu'un serveur de mock sert, compilé au démarrage.
#[derive(Debug, Default)]
pub struct Built {
    pub routes: Vec<Route>,
    pub rules: Vec<Rule>,
    pub realtime: Vec<RealtimeRoute>,
}

fn invalid(path: &str, message: impl ToString) -> CoreError {
    CoreError::new("mock-rule-invalid")
        .arg("path", path)
        .arg("message", message.to_string())
}

/// Lit la collection : exemples des requêtes, specs, WSDL et règles `mocks/`.
pub fn load(tree: &Tree) -> Result<Built, CoreError> {
    let snapshot = tree.snapshot();
    let mut built = Built::default();
    let mut by_stem: HashMap<String, usize> = HashMap::new();

    for entry in &snapshot.entries {
        let path = entry.path.as_str();
        match entry.kind {
            EntryKind::Request | EntryKind::Soap | EntryKind::Graphql => {
                let Ok(item) = tree.read_request(path) else {
                    continue;
                };
                if let Some(mut route) = request_route(tree, path, &item) {
                    route.index = built.routes.len();
                    by_stem.insert(file::request_stem(path).to_owned(), built.routes.len());
                    // Le schéma GraphQL est lu ici : la route est déjà un générateur.
                    if route.generator.is_none() {
                        route.generator = graphql_generator(tree, &item);
                    }
                    built.routes.push(route);
                }
            }
            _ => {}
        }
    }

    // Les exemples d'une requête vivent dans `<requête>.examples/`.
    for entry in &snapshot.entries {
        if entry.kind != EntryKind::Example {
            continue;
        }
        let Some(stem) = entry
            .path
            .rsplit_once('/')
            .and_then(|(dir, _)| dir.strip_suffix(".examples"))
        else {
            continue;
        };
        let Some(&index) = by_stem.get(stem) else {
            continue;
        };
        let Ok(file) = read_file(tree.storage(), &entry.path) else {
            continue;
        };
        let Item::Example(example) = file.item else {
            continue;
        };
        built.routes[index].variants.push(variant(&example));
    }

    read_specs(tree, &mut built)?;
    read_rules(tree, &mut built)?;
    Ok(built)
}

fn variant(example: &Example) -> Variant {
    let request = example.request.as_ref();
    Variant {
        name: example.name.clone(),
        status: example.response.status,
        headers: pairs(&example.response.headers),
        body: example.response.body.clone(),
        query: request.map(|r| pairs(&r.params)).unwrap_or_default(),
        header_constraints: request.map(|r| pairs(&r.headers)).unwrap_or_default(),
    }
}

fn request_route(tree: &Tree, path: &str, item: &Item) -> Option<Route> {
    let (method, url, source) = match item {
        Item::Request(request) => (
            request.method.clone(),
            request.url.clone(),
            format!("example:{path}"),
        ),
        Item::Soap(request) => (
            "POST".to_owned(),
            request.url.clone(),
            format!("soap:{path}"),
        ),
        Item::Graphql(request) => {
            let method = match request.transport {
                GraphqlTransport::Get => "GET",
                GraphqlTransport::Post | GraphqlTransport::Multipart => "POST",
                // Une session (`ws`, `sse`) n'est pas une route HTTP.
                GraphqlTransport::Ws | GraphqlTransport::Sse => return None,
            };
            (
                method.to_owned(),
                request.url.clone(),
                format!("graphql:{path}"),
            )
        }
        _ => return None,
    };
    let _ = tree;
    Some(Route {
        method: method.to_ascii_uppercase(),
        pattern: PathPattern::compile(&url_path(&url)),
        variants: Vec::new(),
        generator: None,
        request_path: Some(path.to_owned()),
        source,
        index: 0,
    })
}

fn read_sdl(tree: &Tree, path: &str) -> Option<String> {
    let bytes = tree.storage().read(path).ok()?;
    String::from_utf8(bytes).ok()
}

fn graphql_generator(tree: &Tree, item: &Item) -> Option<Generator> {
    let Item::Graphql(request) = item else {
        return None;
    };
    let schema = request.schema.as_deref()?;
    let sdl = read_sdl(tree, schema)?;
    GraphqlMock::parse(&sdl).ok().map(Generator::Graphql)
}

/// Lit les specs de la collection : OpenAPI, WSDL.
fn read_specs(tree: &Tree, built: &mut Built) -> Result<(), CoreError> {
    let storage = tree.storage();
    let paths = storage.list("specs").unwrap_or_default();
    for path in &paths {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".yaml") || lower.ends_with(".yml") || lower.ends_with(".json") {
            let Ok(bytes) = storage.read(path) else {
                continue;
            };
            let Ok(text) = String::from_utf8(bytes) else {
                continue;
            };
            let Ok(document) = uf_core::convert::openapi::parse_document(&text) else {
                continue;
            };
            if uf_core::convert::openapi::detect(&document) {
                openapi_routes(&document, built);
            }
            let _ = path;
        }
        if lower.ends_with(".wsdl") {
            let Ok(wsdl) = uf_core::soap::read(storage, path) else {
                continue;
            };
            for service in &wsdl.services {
                for port in &service.ports {
                    let route_path = url_path(&port.address);
                    let generator = Generator::Soap(SoapMock {
                        wsdl: wsdl.clone(),
                        version: port.version,
                        operations: port.operations.clone(),
                    });
                    if let Some(existing) = built
                        .routes
                        .iter_mut()
                        .find(|route| route.method == "POST" && route.pattern.raw == route_path)
                    {
                        if existing.generator.is_none() {
                            existing.generator = Some(generator);
                        }
                    } else {
                        built.routes.push(Route {
                            method: "POST".to_owned(),
                            pattern: PathPattern::compile(&route_path),
                            variants: Vec::new(),
                            generator: Some(generator),
                            request_path: None,
                            source: format!("soap:{path}"),
                            index: built.routes.len(),
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

/// Préfixe de chemin des `servers` OpenAPI ou du `basePath` Swagger 2.
fn server_prefix(document: &Value) -> String {
    let raw = document
        .get("servers")
        .and_then(|servers| servers.get(0))
        .and_then(|server| server.get("url"))
        .and_then(Value::as_str)
        .or_else(|| document.get("basePath").and_then(Value::as_str))
        .unwrap_or("");
    let raw = raw.trim();
    let raw = if let Some(at) = raw.find("://") {
        let after = &raw[at + 3..];
        after.find('/').map_or("", |slash| &after[slash..])
    } else {
        raw
    };
    let raw = raw.split(['?', '#']).next().unwrap_or(raw);
    raw.trim_end_matches('/').to_owned()
}

/// Routes d'un document OpenAPI 3.x ou Swagger 2.0.
pub fn openapi_routes(document: &Value, built: &mut Built) {
    let Some(paths) = document.get("paths").and_then(Value::as_object) else {
        return;
    };
    let prefix = server_prefix(document);
    for (path, item) in paths {
        let item = resolve(document, item, 0);
        for method in METHODS {
            let Some(operation) = item.get(method) else {
                continue;
            };
            let operation = resolve(document, operation, 0);
            let mut variants = Vec::new();
            responses(document, &operation, &mut variants);
            if variants.is_empty() {
                continue;
            }
            let id = operation
                .get("operationId")
                .and_then(Value::as_str)
                .unwrap_or(method);
            built.routes.push(Route {
                method: method.to_ascii_uppercase(),
                pattern: PathPattern::compile(&format!("{prefix}{path}")),
                variants,
                generator: None,
                request_path: None,
                source: format!("openapi:{id}"),
                index: built.routes.len(),
            });
        }
    }
}

fn status_rank(key: &str) -> (u8, u16) {
    match key {
        "default" => (2, 0),
        other => match other.parse::<u16>() {
            Ok(code) if (200..300).contains(&code) => (0, code),
            Ok(code) => (1, code),
            Err(_) => (3, 0),
        },
    }
}

fn responses(document: &Value, operation: &Value, variants: &mut Vec<Variant>) {
    let Some(map) = operation.get("responses").and_then(Value::as_object) else {
        variants.push(Variant {
            name: "200".to_owned(),
            status: 200,
            headers: Vec::new(),
            body: Some("{}".to_owned()),
            query: Vec::new(),
            header_constraints: Vec::new(),
        });
        return;
    };
    let mut entries: Vec<(&str, &Value)> = map
        .iter()
        .map(|(key, value)| (key.as_str(), value))
        .collect();
    entries.sort_by_key(|(key, _)| status_rank(key));
    for (key, response) in entries {
        let response = resolve(document, response, 0);
        let status = key.parse::<u16>().unwrap_or(200);
        let mut added = false;
        if let Some(content) = response.get("content").and_then(Value::as_object) {
            let mut media: Vec<(&str, &Value)> = content
                .iter()
                .map(|(name, value)| (name.as_str(), value))
                .collect();
            media.sort_by_key(|(name, _)| media_rank(name));
            for (mime, entry) in media {
                if let Some(value) = entry.get("example") {
                    variants.push(variant_json(key, status, mime, value.clone()));
                    added = true;
                } else if let Some(map) = entry.get("examples").and_then(Value::as_object) {
                    for (name, example) in map {
                        let value = example
                            .get("value")
                            .cloned()
                            .or_else(|| example.get("externalValue").cloned());
                        if let Some(value) = value {
                            let mut made = variant_json(name, status, mime, value);
                            made.query = Vec::new();
                            variants.push(made);
                            added = true;
                        }
                    }
                } else if let Some(schema) = entry.get("schema") {
                    let schema = resolve(document, schema, 0);
                    let value = uf_core::convert::openapi::sample_schema(&schema);
                    variants.push(variant_json(key, status, mime, value));
                    added = true;
                }
                if added {
                    break;
                }
            }
        }
        if !added && let Some(value) = response.get("example") {
            variants.push(variant_json(key, status, "application/json", value.clone()));
            added = true;
        }
        if !added && let Some(schema) = response.get("schema") {
            let schema = resolve(document, schema, 0);
            let value = uf_core::convert::openapi::sample_schema(&schema);
            variants.push(variant_json(key, status, "application/json", value));
            added = true;
        }
        if !added && let Some(examples) = response.get("examples").and_then(Value::as_object) {
            for (mime, value) in examples {
                variants.push(variant_json(key, status, mime, value.clone()));
            }
            added = true;
        }
        if !added {
            variants.push(Variant {
                name: key.to_owned(),
                status,
                headers: Vec::new(),
                body: None,
                query: Vec::new(),
                header_constraints: Vec::new(),
            });
        }
    }
}

fn media_rank(name: &str) -> (u8, usize) {
    if name.eq_ignore_ascii_case("application/json") {
        (0, name.len())
    } else if name.contains("json") {
        (1, name.len())
    } else {
        (2, name.len())
    }
}

fn variant_json(name: &str, status: u16, mime: &str, value: Value) -> Variant {
    let body = match &value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    };
    Variant {
        name: name.to_owned(),
        status,
        headers: vec![("content-type".to_owned(), mime.to_owned())],
        body: Some(body),
        query: Vec::new(),
        header_constraints: Vec::new(),
    }
}

/// Remplace les `$ref` internes d'un document par leur cible (copie).
pub fn resolve(root: &Value, value: &Value, depth: usize) -> Value {
    if depth > 24 {
        return Value::Null;
    }
    if let Some(reference) = value.get("$ref").and_then(Value::as_str)
        && let Some(target) = pointer(root, reference)
    {
        let mut resolved = resolve(root, target, depth + 1);
        if let Value::Object(extra) = value {
            if let Value::Object(map) = &mut resolved {
                for (key, item) in extra {
                    if key != "$ref" && !map.contains_key(key) {
                        map.insert(key.clone(), resolve(root, item, depth + 1));
                    }
                }
            }
        }
        return resolved;
    }
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), resolve(root, item, depth + 1)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| resolve(root, item, depth + 1))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn pointer<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    let path = reference.strip_prefix("#/")?;
    let mut current = root;
    for part in path.split('/') {
        let key = part.replace("~1", "/").replace("~0", "~");
        current = current.get(&key)?;
    }
    Some(current)
}

fn read_rules(tree: &Tree, built: &mut Built) -> Result<(), CoreError> {
    let mut paths: Vec<String> = tree
        .storage()
        .list("mocks")
        .unwrap_or_default()
        .into_iter()
        .filter(|path| path.ends_with(".mock.yaml") && Kind::of(path) == Some(Kind::Mock))
        .collect();
    paths.sort();
    let mut rules: Vec<(Option<String>, String, MockRule)> = Vec::new();
    for path in paths {
        let Ok(file) = read_file(tree.storage(), &path) else {
            continue;
        };
        let Item::Mock(rule) = file.item else {
            continue;
        };
        let order = rule.order.clone();
        rules.push((order, path, rule));
    }
    rules.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, path, rule) in rules {
        let source = format!("rule:{}", rule.id);
        if let Some(realtime) = &rule.realtime {
            for reply in &realtime.replies {
                if let Some(matched) = &reply.matched {
                    if let Some(expression) = &matched.regex
                        && let Err(error) = regex::Regex::new(expression)
                    {
                        return Err(invalid(&path, format!("regex: {error}")));
                    }
                    if let Some(expression) = &matched.jsonpath
                        && let Err(error) = JsonPath::parse(expression)
                    {
                        return Err(invalid(&path, format!("jsonpath: {error}")));
                    }
                }
            }
            built.realtime.push(RealtimeRoute {
                protocol: realtime.protocol,
                pattern: PathPattern::compile(&realtime.path),
                config: realtime.clone(),
            });
            if rule.matched.is_none() && rule.respond.is_none() {
                continue;
            }
        }
        let matched = rule.matched.as_ref();
        let body = match matched.and_then(|m| m.body.as_deref()) {
            Some(expression) => Some(
                JsonPath::parse(expression)
                    .map_err(|error| invalid(&path, format!("jsonpath: {error}")))?,
            ),
            None => None,
        };
        let pattern = match matched.and_then(|m| m.path.as_deref()) {
            Some(pattern) => Some(PathPattern::compile(pattern)),
            None => None,
        };
        let chaos = Chaos::from_rule(rule.delay_ms, rule.chaos.as_ref());
        let rule_id = rule.id.clone();
        let respond = rule.respond.clone();
        built.rules.push(Rule {
            id: if rule_id.is_empty() { source } else { rule_id },
            method: matched.and_then(|m| m.method.clone()),
            pattern,
            query: matched.map(|m| pairs(&m.query)).unwrap_or_default(),
            headers: matched.map(|m| pairs(&m.headers)).unwrap_or_default(),
            body,
            respond,
            chaos,
        });
    }
    Ok(())
}
