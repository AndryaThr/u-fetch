//! Collection → OpenAPI 3.1 (plan 53) : document neuf à l'export, ou mise à jour
//! d'une spec liée, dont tout ce que la collection ne dit pas reste en place.

use std::collections::BTreeMap;

use serde_json::{Map as JsonMap, Value, json};
use uf_model::collection::{
    ApiKeyIn, AuthConfig, BodyType, Example, FieldType, FormField, KeyValue, Request,
};
use uf_model::node::{Map, Node};
use uf_model::slug::slugify;

use super::sync::{Operation, operation_id, operations, pair, same, shape_of, split_url};
use super::{FLOWS, Spec, detect};
use crate::common::{Export, list, lost};
use crate::infer::infer;
use crate::ir::{Import, ImportItem, Input, Note, Report, body_type_for, node_to_json};

fn json_text(value: &Value) -> String {
    value.to_string()
}

/// Texte d'une valeur scalaire en JSON : un nombre ou un booléen s'il se relit pareil.
fn typed(text: &str) -> Value {
    match serde_json::from_str::<Value>(text) {
        Ok(value @ (Value::Number(_) | Value::Bool(_))) if json_text(&value) == text => value,
        _ => json!(text),
    }
}

/// `:id`, `{{id}}` → `{id}` dans un chemin.
fn path_of(url: &str) -> String {
    let (_, path) = split_url(url);
    let segments: Vec<String> = path
        .split('/')
        .map(|segment| match segment.strip_prefix(':') {
            Some(name) => format!("{{{name}}}"),
            None => super::template_parts(segment, super::VARIABLE)
                .map(|(text, name)| match name {
                    Some(name) => format!("{text}{{{name}}}"),
                    None => text.to_owned(),
                })
                .collect(),
        })
        .collect();
    let path = segments.join("/");
    if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    }
}

fn parameter(entry: &KeyValue, place: &str) -> Value {
    let example = typed(entry.value.as_deref().unwrap_or_default());
    let mut out = json!({ "name": entry.name, "in": place });
    if let Some(description) = &entry.description {
        out["description"] = json!(description);
    }
    // Un en-tête importé est toujours envoyé : sa présence n'en fait pas une exigence.
    if place == "path" || (place == "query" && entry.enabled) {
        out["required"] = json!(true);
    }
    let mut schema = infer(&[&example]);
    if let Some(format) = schema.as_object_mut() {
        format.remove("format");
    }
    out["schema"] = schema;
    out["example"] = example;
    out
}

fn parameters(request: &Request, path: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for name in super::template_names(path) {
        let known = request.path_params.iter().find(|p| p.name == name);
        out.push(match known {
            Some(entry) => parameter(entry, "path"),
            None => json!({ "name": name, "in": "path", "required": true, "schema": { "type": "string" } }),
        });
    }
    // Paramètres restés dans l'adresse.
    let query = request.url.split_once('?').map(|(_, query)| query);
    let query = query.map(|q| q.split('#').next().unwrap_or(q));
    for (name, value) in query
        .into_iter()
        .flat_map(|q| q.split('&'))
        .filter_map(|pair| pair.split_once('='))
    {
        if !request.params.iter().any(|p| p.name == name) {
            out.push(parameter(&crate::ir::kv(name, value), "query"));
        }
    }
    out.extend(request.params.iter().map(|p| parameter(p, "query")));
    for header in &request.headers {
        match header.name.to_ascii_lowercase().as_str() {
            // OpenAPI les décrit ailleurs : bodies, réponses, sécurité.
            "content-type" | "accept" | "authorization" => {}
            "cookie" => {
                let cookies = header.value.as_deref().unwrap_or_default().split(';');
                for (name, value) in cookies.filter_map(|c| c.trim().split_once('=')) {
                    out.push(parameter(&crate::ir::kv(name, value), "cookie"));
                }
            }
            _ => out.push(parameter(header, "header")),
        }
    }
    out
}

fn content_type(request: &Request, kind: BodyType) -> String {
    let own = request
        .headers
        .iter()
        .find(|h| h.enabled && h.name.eq_ignore_ascii_case("content-type"))
        .and_then(|h| h.value.clone())
        .filter(|v| !v.is_empty() && !v.contains("{{"));
    if let (Some(own), false) = (own, matches!(kind, BodyType::Form)) {
        return own;
    }
    match kind {
        BodyType::Json => "application/json",
        BodyType::Xml => "application/xml",
        BodyType::Html => "text/html",
        BodyType::Javascript => "application/javascript",
        BodyType::Form => "multipart/form-data",
        BodyType::Urlencoded => "application/x-www-form-urlencoded",
        BodyType::Binary => "application/octet-stream",
        BodyType::Text | BodyType::None => "text/plain",
    }
    .to_owned()
}

/// Exemple et schéma d'un contenu en texte.
fn media(content_type: &str, text: &str) -> Value {
    let parsed = (body_type_for(content_type) == BodyType::Json)
        .then(|| serde_json::from_str::<Value>(text).ok())
        .flatten();
    let example = parsed.unwrap_or_else(|| json!(text));
    json!({ "schema": infer(&[&example]), "example": example })
}

fn fields(fields: &[FormField]) -> Value {
    let property = |field: &FormField| {
        if field.kind == Some(FieldType::File) {
            return json!({ "type": "string", "format": "binary" });
        }
        let example = typed(field.value.as_deref().unwrap_or_default());
        json!({ "type": infer(&[&example])["type"], "example": example })
    };
    let properties: JsonMap<String, Value> = fields
        .iter()
        .map(|f| (f.name.clone(), property(f)))
        .collect();
    json!({ "schema": { "type": "object", "properties": properties } })
}

fn body(request: &Request, location: &str, report: &mut Report) -> Option<Value> {
    let body = request.body.as_ref().filter(|b| b.kind != BodyType::None)?;
    if body.src.is_some() || body.fields.iter().any(|f| f.src.is_some()) {
        lost(report, location, "files");
    }
    if body.fields.iter().any(|f| !f.enabled) {
        lost(report, location, "disabled");
    }
    let content_type = content_type(request, body.kind);
    let media = match body.kind {
        BodyType::Form | BodyType::Urlencoded => fields(&body.fields),
        BodyType::Binary => json!({}),
        _ => media(&content_type, body.content.as_deref().unwrap_or_default()),
    };
    Some(json!({ "content": { content_type: media } }))
}

/// Réponses décrites par les exemples, un code par statut.
fn responses(examples: &[Example]) -> JsonMap<String, Value> {
    let mut by_status: BTreeMap<u16, Vec<&Example>> = BTreeMap::new();
    for example in examples {
        by_status
            .entry(example.response.status)
            .or_default()
            .push(example);
    }
    let mut out = JsonMap::new();
    for (status, examples) in by_status {
        let first = examples[0];
        let mut response = json!({ "description": first.name });
        let kind = first
            .response
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("content-type"))
            .and_then(|h| h.value.clone())
            .unwrap_or_else(|| "application/json".to_owned());
        let medias: Vec<(String, Value)> = examples
            .iter()
            .filter_map(|e| Some((e.name.clone(), media(&kind, e.response.body.as_deref()?))))
            .collect();
        match medias.as_slice() {
            [] => {}
            [(_, media)] => response["content"] = json!({ kind: media }),
            several => {
                let values: Vec<&Value> = several.iter().map(|(_, m)| &m["example"]).collect();
                let mut named = JsonMap::new();
                for (name, media) in several {
                    let mut key = slugify(name);
                    while named.contains_key(&key) {
                        key.push('-');
                    }
                    named.insert(key, json!({ "summary": name, "value": media["example"] }));
                }
                response["content"] =
                    json!({ kind: { "schema": infer(&values), "examples": named } });
            }
        }
        out.insert(status.to_string(), response);
    }
    out
}

/// Schéma de sécurité d'une auth : nom proposé et définition.
fn scheme(auth: &AuthConfig) -> Option<(String, Value)> {
    Some(match auth {
        AuthConfig::Basic { .. } => (
            "basicAuth".into(),
            json!({ "type": "http", "scheme": "basic" }),
        ),
        AuthConfig::Bearer { .. } => (
            "bearerAuth".into(),
            json!({ "type": "http", "scheme": "bearer" }),
        ),
        AuthConfig::Digest { .. } => (
            "digestAuth".into(),
            json!({ "type": "http", "scheme": "digest" }),
        ),
        AuthConfig::ApiKey { key, place, .. } => {
            let place = match place {
                ApiKeyIn::Header => "header",
                ApiKeyIn::Query => "query",
            };
            (
                format!("apiKey-{}", slugify(key)),
                json!({ "type": "apiKey", "in": place, "name": key }),
            )
        }
        AuthConfig::OAuth2(map) => {
            let text = |key: &str| match map.get(key) {
                Some(Node::Scalar(s)) => s.text.clone(),
                _ => String::new(),
            };
            let grant = text("grant");
            let (flow, grant) = FLOWS
                .iter()
                .find(|(_, ours)| *ours == grant)
                .copied()
                .unwrap_or(FLOWS[0]);
            let mut described = json!({});
            if matches!(grant, "authorization_code" | "implicit") {
                described["authorizationUrl"] = json!(text("authUrl"));
            }
            if grant != "implicit" {
                described["tokenUrl"] = json!(text("tokenUrl"));
            }
            let scopes = text("scope");
            let scopes: JsonMap<String, Value> = scopes
                .split_whitespace()
                .map(|scope| (scope.to_owned(), json!("")))
                .collect();
            described["scopes"] = Value::Object(scopes);
            (
                "oauth2".into(),
                json!({ "type": "oauth2", "flows": { flow: described } }),
            )
        }
        _ => return None,
    })
}

/// Document en cours d'écriture.
struct Writer {
    root: Value,
    report: Report,
    ids: Vec<String>,
}

fn entry<'v>(value: &'v mut Value, key: &str) -> &'v mut JsonMap<String, Value> {
    if !value.is_object() {
        *value = json!({});
    }
    let slot = value
        .as_object_mut()
        .expect("objet")
        .entry(key.to_owned())
        .or_insert_with(|| json!({}));
    if !slot.is_object() {
        *slot = json!({});
    }
    slot.as_object_mut().expect("objet")
}

impl Writer {
    /// Exigence de sécurité d'une auth ; le schéma est déclaré au besoin.
    fn security(&mut self, auth: &AuthConfig, location: &str) -> Option<Value> {
        match auth {
            AuthConfig::None => return Some(json!([])),
            AuthConfig::Inherit => return None,
            _ => {}
        }
        let Some((name, definition)) = scheme(auth) else {
            self.report
                .ignored
                .push(Note::new(location, "lost-auth").arg("type", auth.kind_code()));
            return None;
        };
        // Même schéma sous un autre nom, à la description près.
        let same = |known: &Value| {
            let mut known = known.clone();
            if let Some(map) = known.as_object_mut() {
                map.remove("description");
                map.remove("bearerFormat");
            }
            known == definition
        };
        let components = entry(&mut self.root, "components");
        let schemes = components
            .entry("securitySchemes")
            .or_insert_with(|| json!({}))
            .as_object_mut()?;
        let found = schemes
            .iter()
            .find(|(_, known)| same(known))
            .map(|(name, _)| name.clone());
        let name = found.unwrap_or_else(|| {
            let mut free = name.clone();
            let mut n = 1;
            while schemes.contains_key(&free) {
                n += 1;
                free = format!("{name}{n}");
            }
            schemes.insert(free.clone(), definition);
            free
        });
        Some(json!([{ name: [] }]))
    }

    fn unique_id(&mut self, request: &Request) -> String {
        let known = operation_id(request);
        let wanted = known.unwrap_or_else(|| {
            let mut out = String::new();
            for (at, word) in slugify(&request.name).split('-').enumerate() {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) if at > 0 => out.extend(first.to_uppercase()),
                    Some(first) => out.push(first),
                    None => {}
                }
                out.push_str(chars.as_str());
            }
            out
        });
        let mut id = wanted.clone();
        let mut n = 1;
        while self.ids.contains(&id) {
            n += 1;
            id = format!("{wanted}{n}");
        }
        self.ids.push(id.clone());
        id
    }

    /// Opération écrite d'après la requête.
    fn operation(&mut self, operation: &Operation, path: &str, location: &str) -> Value {
        let request = &operation.request;
        for (gone, what) in [
            (request.scripts.is_some(), "scripts"),
            (request.expect.is_some(), "expect"),
            (request.settings.is_some(), "settings"),
            (request.headers.iter().any(|h| !h.enabled), "disabled"),
        ] {
            if gone {
                lost(&mut self.report, location, what);
            }
        }
        let mut out = json!({ "operationId": self.unique_id(request), "summary": request.name });
        if let Some(docs) = &request.docs {
            out["description"] = json!(docs);
        }
        if let Some(tag) = &operation.tag {
            out["tags"] = json!([tag]);
        }
        let parameters = parameters(request, path);
        if !parameters.is_empty() {
            out["parameters"] = Value::Array(parameters);
        }
        if let Some(body) = body(request, location, &mut self.report) {
            out["requestBody"] = body;
        }
        let mut answers = responses(&operation.examples);
        if answers.is_empty() {
            answers.insert("default".into(), json!({ "description": "" }));
        }
        out["responses"] = Value::Object(answers);
        if let Some(auth) = &request.auth
            && let Some(security) = self.security(auth, location)
        {
            out["security"] = security;
        }
        self.report.imported += 1;
        out
    }
}

/// Cible d'un `$ref` de tête ; les références plus profondes restent.
fn followed(spec: &mut Spec<'_>, value: &Value) -> Value {
    let target = value.get("$ref").and_then(Value::as_str);
    let target = target.and_then(|reference| spec.target(reference));
    target.unwrap_or_else(|| value.clone())
}

/// Paramètre de la spec et paramètre de la requête : même valeur, même exigence,
/// même description ?
fn alike(known: &Value, new: &Value) -> (bool, bool, bool) {
    let shown = super::media_example(known).unwrap_or_default();
    let flag = |value: &Value| value.get("required") == Some(&json!(true));
    (
        crate::common::scalar_text(&shown) == crate::common::scalar_text(&new["example"]),
        flag(known) == flag(new) || new["in"] == "header" || new["in"] == "cookie",
        known.get("description") == new.get("description"),
    )
}

/// Met `new` (écrit d'après la requête) dans `old` sans perdre ce que la collection
/// ne sait pas : schémas, descriptions, réponses, extensions.
fn overlay(old: &mut Value, new: Value, shared: &[Value], spec: &mut Spec<'_>) {
    let Value::Object(mut new) = new else {
        return;
    };
    let resolved_params: Vec<(Value, Value)> = list(old, "parameters")
        .map(|p| (p.clone(), spec.resolve(p, 0)))
        .collect();
    let Some(map) = old.as_object_mut() else {
        return;
    };
    for key in ["summary", "description", "operationId", "security"] {
        match new.remove(key) {
            Some(value) => {
                map.insert(key.into(), value);
            }
            None if key == "description" || key == "security" => {
                map.remove(key);
            }
            None => {}
        }
    }
    let wanted = new.remove("parameters").unwrap_or_else(|| json!([]));
    let parameters: Vec<Value> = wanted
        .as_array()
        .into_iter()
        .flatten()
        // Commun à tout le chemin et inchangé : il y reste.
        .filter(|parameter| {
            let common = shared
                .iter()
                .find(|s| s["name"] == parameter["name"] && s["in"] == parameter["in"]);
            common.is_none_or(|common| alike(common, parameter) != (true, true, true))
        })
        .map(|parameter| {
            let known = resolved_params.iter().find(|(_, known)| {
                known.get("name") == parameter.get("name") && known.get("in") == parameter.get("in")
            });
            let Some((raw, known)) = known else {
                return parameter.clone();
            };
            let (same_value, same_flag, same_text) = alike(known, parameter);
            if same_value && same_flag && same_text {
                return raw.clone();
            }
            let mut out = followed(spec, raw);
            if !same_value {
                out["example"] = parameter["example"].clone();
                if let Some(map) = out.as_object_mut() {
                    map.remove("examples");
                }
            }
            for key in ["description", "required"] {
                if key == "required" && same_flag {
                    continue;
                }
                match (parameter.get(key), out.as_object_mut()) {
                    (Some(value), Some(map)) => {
                        map.insert(key.into(), value.clone());
                    }
                    (None, Some(map)) => {
                        map.remove(key);
                    }
                    _ => {}
                }
            }
            out
        })
        .collect();
    if parameters.is_empty() {
        map.remove("parameters");
    } else {
        map.insert("parameters".into(), Value::Array(parameters));
    }
    match new.remove("requestBody") {
        None => {
            map.remove("requestBody");
        }
        Some(body) => {
            let known = map.get("requestBody").cloned().unwrap_or_default();
            let mut known = followed(spec, &known);
            let mut changed = false;
            for (kind, media) in body["content"].as_object().into_iter().flatten() {
                let content = entry(&mut known, "content");
                match content.get_mut(kind) {
                    Some(current) => {
                        let shown = spec.resolve(current, 0);
                        let form = media.pointer("/schema/properties").is_some()
                            && media.get("example").is_none();
                        if form {
                            // Les champs d'un formulaire sont les propriétés du schéma.
                            if super::body_from_media(kind, &shown).fields
                                != super::body_from_media(kind, media).fields
                            {
                                *current = media.clone();
                                changed = true;
                            }
                        } else if super::media_example(&shown).as_ref() != media.get("example")
                            && let Some(example) = media.get("example")
                            && current.is_object()
                        {
                            current["example"] = example.clone();
                            if let Some(map) = current.as_object_mut() {
                                map.remove("examples");
                            }
                            changed = true;
                        }
                    }
                    None => {
                        content.insert(kind.clone(), media.clone());
                        changed = true;
                    }
                }
            }
            if changed {
                map.insert("requestBody".into(), known);
            }
        }
    }
    let answers = entry(old, "responses");
    if let Some(Value::Object(new)) = new.remove("responses") {
        for (status, response) in new {
            if status != "default" && !answers.contains_key(&status) {
                answers.insert(status, response);
            }
        }
    }
}

/// Dit ce qu'OpenAPI ne sait pas décrire dans l'arbre.
fn unsaid(items: &[ImportItem], path: &str, report: &mut Report) {
    for item in items {
        let location = format!("{path}/{}", item.name());
        match item {
            ImportItem::Folder { folder, children } => {
                let own = folder.auth.is_some()
                    || !folder.headers.is_empty()
                    || !folder.variables.is_empty()
                    || folder.scripts.is_some()
                    || folder.settings.is_some();
                if own {
                    lost(report, &location, "folder");
                }
                unsaid(children, &location, report);
            }
            ImportItem::Graphql(_) => report
                .ignored
                .push(Note::new(location, "item-unsupported").arg("type", "GraphQL")),
            ImportItem::Soap(_) => report
                .ignored
                .push(Note::new(location, "item-unsupported").arg("type", "SOAP")),
            _ => {}
        }
    }
}

/// Écrit la collection dans `existing` (une spec OpenAPI 3) ou dans un document neuf.
/// Une opération que la collection n'a plus reste dans la spec.
pub fn update(
    existing: Option<&Value>,
    files: &BTreeMap<String, Vec<u8>>,
    import: &Import,
) -> (Value, Report) {
    let base = existing.filter(|value| detect(value) && value.get("openapi").is_some());
    let mut writer = Writer {
        root: base.cloned().unwrap_or_else(
            || json!({ "openapi": "3.1.0", "info": { "title": import.name, "version": "1.0.0" } }),
        ),
        report: Report::default(),
        ids: Vec::new(),
    };
    unsaid(&import.items, "", &mut writer.report);
    let locals = operations(&import.items);
    // Ce que la spec dit déjà, relu par l'importeur.
    let known: Vec<Operation> = base
        .and_then(|value| {
            let mut input = Input::new("spec.json", value.to_string());
            input.files = files.clone();
            super::import(&input, &mut String::new).ok()
        })
        .map(|import| operations(&import.items))
        .unwrap_or_default();
    writer.ids = known
        .iter()
        .filter_map(|op| operation_id(&op.request))
        .collect();
    if base.is_none() {
        head(&mut writer, import);
    }
    let requests: Vec<&Request> = locals.iter().map(|op| &op.request).collect();
    let theirs: Vec<&Request> = known.iter().map(|op| &op.request).collect();
    let pairs = pair(&requests, &theirs);
    // Les références se lisent dans la spec telle qu'elle était.
    let mut spec = Spec {
        root: base.cloned().unwrap_or_default(),
        files,
        external: BTreeMap::new(),
    };
    for (at, operation) in locals.iter().enumerate() {
        let request = &operation.request;
        let location = operation
            .tag
            .iter()
            .chain([&request.name])
            .map(|part| format!("/{part}"))
            .collect::<String>();
        let method = request.method.to_ascii_lowercase();
        if !super::METHODS.contains(&method.as_str()) {
            writer.report.ignored.push(
                Note::new(location, "method-unsupported").arg("method", request.method.clone()),
            );
            continue;
        }
        let old = pairs[at].map(|(_, old)| old);
        if old.is_some_and(|old| same(request, old)) {
            writer.report.imported += 1;
            continue;
        }
        let path = path_of(&request.url);
        // L'emplacement d'aujourd'hui dans la spec, sous le nom qu'elle lui donne.
        let place = old.and_then(|old| {
            let method = old.method.to_ascii_lowercase();
            let shape = shape_of(split_url(&old.url).1);
            let paths = writer.root.get("paths")?.as_object()?;
            let path = paths
                .keys()
                .find(|p| shape_of(p) == shape && spec_has(&writer.root, p, &method))?;
            Some((path.clone(), method))
        });
        // Son identifiant est le sien : il ne compte pas comme pris.
        if let Some(id) = old.and_then(operation_id) {
            writer.ids.retain(|known| *known != id);
        }
        let path = match &place {
            Some((known, _)) if shape_of(known) == shape_of(&path) => known.clone(),
            _ => path,
        };
        if place.is_none() && spec_has(&writer.root, &path, &method) {
            writer
                .report
                .ignored
                .push(Note::new(location, "duplicate-operation"));
            continue;
        }
        let new = writer.operation(operation, &path, &location);
        let item = writer.root.get("paths").and_then(|p| p.get(&path));
        let shared: Vec<Value> = item
            .into_iter()
            .flat_map(|item| list(item, "parameters"))
            .cloned()
            .collect();
        let shared: Vec<Value> = shared.iter().map(|p| spec.resolve(p, 0)).collect();
        let mut value = match place {
            Some((known, old_method)) => {
                let paths = entry(&mut writer.root, "paths");
                let slot = paths.get_mut(&known).and_then(Value::as_object_mut);
                let taken = slot.and_then(|item| item.remove(&old_method));
                if paths
                    .get(&known)
                    .and_then(Value::as_object)
                    .is_some_and(JsonMap::is_empty)
                {
                    paths.remove(&known);
                }
                let mut value = taken.unwrap_or_default();
                let mut new = new;
                if old.and_then(operation_id).is_none()
                    && let Some(map) = new.as_object_mut()
                {
                    // Pas d'identifiant ajouté à une opération qui n'en avait pas.
                    map.remove("operationId");
                }
                overlay(&mut value, new, &shared, &mut spec);
                value
            }
            None => new,
        };
        let paths = entry(&mut writer.root, "paths");
        let item = paths.entry(path).or_insert_with(|| json!({}));
        if let Some(item) = item.as_object_mut() {
            item.insert(method, value.take());
        }
    }
    if writer.root.get("paths").is_none() {
        writer.root["paths"] = json!({});
    }
    (writer.root, writer.report)
}

fn spec_has(root: &Value, path: &str, method: &str) -> bool {
    root.get("paths")
        .and_then(|p| p.get(path)?.get(method))
        .is_some()
}

/// En-tête d'un document neuf : infos, serveur, sécurité et tags.
fn head(writer: &mut Writer, import: &Import) {
    if let Some(docs) = &import.root.docs {
        writer.root["info"]["description"] = json!(docs);
    }
    let base = import.root.variables.iter().find(|v| v.name == "baseUrl");
    let mut used = vec!["baseUrl".to_owned()];
    if let Some(url) = base
        .and_then(|v| v.value.as_deref())
        .filter(|u| !u.is_empty())
    {
        let url = url.replace("{{", "{").replace("}}", "}");
        let mut variables = JsonMap::new();
        for name in super::template_names(&url) {
            let known = import.root.variables.iter().find(|v| v.name == name);
            let default = known.and_then(|v| v.value.clone()).unwrap_or_default();
            let mut variable = json!({ "default": default });
            if let Some(description) = known.and_then(|v| v.description.as_ref()) {
                variable["description"] = json!(description);
            }
            variables.insert(name.clone(), variable);
            used.push(name);
        }
        let mut server = json!({ "url": url });
        if !variables.is_empty() {
            server["variables"] = Value::Object(variables);
        }
        writer.root["servers"] = json!([server]);
    }
    if let Some(auth) = &import.root.auth
        && let Some(security) = writer.security(auth, "/")
    {
        writer.root["security"] = security;
    }
    let tags: Vec<Value> = import
        .items
        .iter()
        .filter_map(|item| match item {
            ImportItem::Folder { folder, children } if !children.is_empty() => {
                let mut tag = json!({ "name": item.name() });
                if let Some(docs) = &folder.docs {
                    tag["description"] = json!(docs);
                }
                Some(tag)
            }
            _ => None,
        })
        .collect();
    if !tags.is_empty() {
        writer.root["tags"] = Value::Array(tags);
    }
    let root = &import.root;
    let more = root.variables.iter().any(|v| !used.contains(&v.name));
    if more || root.scripts.is_some() || root.settings.is_some() || !root.headers.is_empty() {
        lost(&mut writer.report, "/", "folder");
    }
}

/// Exporte la collection en OpenAPI 3.1 (JSON).
pub fn export(import: &Import) -> Export {
    let (value, report) = update(None, &BTreeMap::new(), import);
    let text = serde_json::to_string_pretty(&value).unwrap_or_default() + "\n";
    Export {
        files: vec![(format!("{}.openapi.json", slugify(&import.name)), text)],
        report,
    }
}

/// JSON → nœud YAML dans l'ordre du document, en gardant l'écriture (`1.10`) et la
/// place des valeurs que `old` avait déjà.
fn ordered(value: &Value, old: Option<&Node>) -> Node {
    match (value, old) {
        (Value::Object(map), old) => {
            let known = match old {
                Some(Node::Map(known)) => Some(known),
                _ => None,
            };
            let mut out = Map::new();
            for (key, node) in known.into_iter().flat_map(|known| &known.0) {
                if let Some(value) = map.get(key) {
                    out.push(key.clone(), ordered(value, Some(node)));
                }
            }
            for (key, value) in map {
                if out.get(key).is_none() {
                    out.push(key.clone(), ordered(value, None));
                }
            }
            Node::Map(out)
        }
        (Value::Array(items), old) => {
            let known = match old {
                Some(Node::Seq(known)) => known.as_slice(),
                _ => &[],
            };
            Node::Seq(
                items
                    .iter()
                    .enumerate()
                    .map(|(at, item)| ordered(item, known.get(at)))
                    .collect(),
            )
        }
        (value, Some(old)) if node_to_json(old) == *value => old.clone(),
        (value, _) => crate::ir::json_to_node(value),
    }
}

/// Texte de `value` dans l'écriture de `old` (YAML ou JSON). Les commentaires d'un
/// YAML ne survivent qu'en tête de fichier.
pub fn write_like(value: &Value, old: &str) -> String {
    if old
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('{')
    {
        return serde_json::to_string_pretty(value).unwrap_or_default() + "\n";
    }
    let known = uf_store::yaml::parse(old).ok();
    let root = ordered(value, known.as_ref().map(|doc| &doc.root));
    uf_store::yaml::emit(&uf_store::yaml::Document {
        header: known.map(|doc| doc.header).unwrap_or_default(),
        root,
    })
}
