//! Insomnia 5 (YAML, plan 35). L'import ramène le document aux ressources de la
//! version 4, que lit `insomnia` ; l'export écrit une collection 5.0.

use std::collections::HashSet;

use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, Example, ExampleResponse, FieldType, Folder,
    GraphqlTransport, KeyValue, Request, RequestOverride, Scripts,
};
use uf_model::node::Map;

use crate::common::{
    Export, bare_url, compact, give_back, header, list, lost, map_strings, mime_of, original_auth,
    replace_tags, scalar_text, separate_params, soap_to_request, str_of, text_of, to_yaml,
    write_auth,
};
use crate::insomnia::{AUTHS, body, pairs};
use crate::ir::{Format, Ids, Import, ImportItem, Input, Note, Report};
use crate::scripts::{Dialect, convert_scripts};

pub(crate) const FORMAT: &str = "insomnia";
const COLLECTION: &str = "collection.insomnia.rest/5.0";
/// Clés jamais traitées comme des gabarits.
const RAW: &[&str] = &["preRequest", "afterResponse", "name", "description", "id"];
/// Document d'origine d'une ressource convertie, et ses exemples.
pub(crate) const SOURCE: &str = "$v5";

pub fn detect(value: &Value) -> bool {
    str_of(value, "type").is_some_and(|t| {
        t.starts_with("collection.insomnia.rest/5")
            || t.starts_with("spec.insomnia.rest/5")
            || t.starts_with("environment.insomnia.rest/5")
    })
}

fn meta(value: &Value, key: &str) -> Option<Value> {
    value.get("meta").and_then(|m| m.get(key)).cloned()
}

/// Ressource v4 d'un nœud v5 : `meta` et `scripts` remontent au premier niveau.
fn resource(value: &Value, kind: &str, id: &str, parent: &str) -> Value {
    let mut out: JsonMap<String, Value> = value.as_object().cloned().unwrap_or_default();
    out.remove("children");
    let source = Value::Object(out.clone());
    out.insert("_id".into(), json!(id));
    out.insert("_type".into(), json!(kind));
    out.insert("parentId".into(), json!(parent));
    for (from, to) in [("description", "description"), ("sortKey", "metaSortKey")] {
        if let Some(found) = meta(value, from) {
            out.insert(to.into(), found);
        }
    }
    if let Some(scripts) = value.get("scripts") {
        for (from, to) in [
            ("preRequest", "preRequestScript"),
            ("afterResponse", "afterResponseScript"),
        ] {
            if let Some(code) = scripts.get(from) {
                out.insert(to.into(), code.clone());
            }
        }
    }
    out.insert(SOURCE.into(), source);
    Value::Object(out)
}

fn flatten(children: &Value, parent: &str, next: &mut u32, out: &mut Vec<Value>) {
    for child in children.as_array().into_iter().flatten() {
        *next += 1;
        // Des fichiers écrits à la main n'ont pas d'identifiant.
        let id = meta(child, "id")
            .as_ref()
            .and_then(Value::as_str)
            .map_or_else(|| format!("item-{next}"), str::to_owned);
        let id = format!("{id}#{next}");
        let kind = if let Some(children) = child.get("children") {
            flatten(children, &id, next, out);
            "request_group"
        } else if child.get("method").is_some() {
            "request"
        } else if id.starts_with("ws-req") {
            "websocket_request"
        } else if id.starts_with("socketio-req") {
            "socketio_request"
        } else if child.get("protoFileId").is_some() || id.starts_with("greq") {
            "grpc_request"
        } else {
            "request"
        };
        out.push(resource(child, kind, &id, parent));
    }
}

/// Document v5 → export v4 équivalent.
pub(crate) fn to_v4(value: &Value) -> Value {
    let root = "wrk";
    let mut workspace = resource(value, "workspace", root, "");
    if let Some(map) = workspace.as_object_mut() {
        for key in [
            "collection",
            "environments",
            "cookieJar",
            "spec",
            "testSuites",
        ] {
            map.remove(key);
            map[SOURCE].as_object_mut().map(|m| m.remove(key));
        }
    }
    let mut out = vec![workspace];
    if let Some(environments) = value.get("environments") {
        let mut base = resource(environments, "environment", "env", root);
        let subs = base
            .as_object_mut()
            .and_then(|m| m.remove("subEnvironments"));
        out.push(base);
        for (index, sub) in subs
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            out.push(resource(sub, "environment", &format!("env-{index}"), "env"));
        }
    }
    if value
        .pointer("/cookieJar/cookies")
        .and_then(Value::as_array)
        .is_some_and(|c| !c.is_empty())
    {
        out.push(json!({"_id": "jar", "_type": "cookie_jar", "parentId": root}));
    }
    let mut next = 0;
    if let Some(children) = value.get("collection") {
        flatten(children, root, &mut next, &mut out);
    }
    json!({ "__export_format": 5, "resources": out })
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let value = crate::openapi::parse_document(&input.text())?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    let mut out = crate::insomnia::import_resources(&to_v4(&value), Format::InsomniaV5, ids);
    // Un fichier d'environnement seul : sa base est aussi un environnement.
    if str_of(&value, "type").is_some_and(|t| t.starts_with("environment.")) {
        let variables = std::mem::take(&mut out.root.variables);
        if !variables.is_empty() {
            let name = value
                .get("environments")
                .and_then(|e| text_of(e, "name"))
                .unwrap_or_else(|| out.name.clone());
            let environment = Environment {
                format: uf_model::collection::FORMAT,
                id: ids(),
                name: name.clone(),
                color: None,
                protected: false,
                variables: variables
                    .into_iter()
                    .map(|v| uf_model::collection::Variable {
                        name: v.name,
                        value: v.value,
                        description: None,
                        secret: false,
                        enabled: true,
                        extra: Map::new(),
                    })
                    .collect(),
                extra: Map::new(),
            };
            out.push_environment(environment, &name);
        }
    }
    if let Some(contents) = value
        .pointer("/spec/contents")
        .filter(|c| c.as_object().is_some_and(|m| !m.is_empty()))
    {
        let name = uf_model::slug::slugify(&out.name);
        out.files
            .push((format!("specs/{name}.yaml"), to_yaml(contents).into_bytes()));
    }
    for suite in list(&value, "testSuites") {
        let name = text_of(suite, "name").unwrap_or_default();
        out.report
            .ignored
            .push(Note::new(name, "insomnia-resource").arg("type", "test_suite"));
    }
    Ok(out)
}

pub(crate) fn read_example(
    value: &Value,
    ids: Ids<'_>,
    location: &str,
    import: &mut Import,
) -> Example {
    let empty = json!({});
    let response = value.get("response").unwrap_or(&empty);
    let mut out = Example {
        format: uf_model::collection::FORMAT,
        id: ids(),
        name: text_of(value, "name").unwrap_or_else(|| "Example".to_owned()),
        order: None,
        request: value.get("request").map(|r| RequestOverride {
            method: str_of(r, "method"),
            url: str_of(r, "url").map(|u| crate::insomnia::template(&u, location, import)),
            params: pairs(r.get("parameters"), location, import),
            headers: pairs(r.get("headers"), location, import),
            body: r.get("body").and_then(|b| body(b, location, import)),
            extra: Map::new(),
        }),
        response: ExampleResponse {
            status: response
                .get("statusCode")
                .and_then(Value::as_u64)
                .and_then(|s| u16::try_from(s).ok())
                .unwrap_or(200),
            headers: pairs(response.get("headers"), location, import),
            body: str_of(response, "body"),
            extra: Map::new(),
        },
        extra: Map::new(),
    };
    let base = example_json(&out, 0);
    crate::common::keep_rest(&mut out.extra, FORMAT, value, &base);
    out
}

/// `{{x}}` → `{{ _.x }}` ; les variables dynamiques deviennent des balises `faker`.
fn template(text: &str) -> String {
    replace_tags(text, "{{", "}}", &|inner| {
        let name = inner.trim();
        if name.is_empty() || name.contains(['{', '\'']) || name.starts_with("_.") {
            return None;
        }
        if let Some(dynamic) = name.strip_prefix('$') {
            return Some(format!("{{% faker '{dynamic}' %}}"));
        }
        let plain = name.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        Some(if plain {
            format!("{{{{ _.{name} }}}}")
        } else {
            format!("{{{{ _['{name}'] }}}}")
        })
    })
}

fn templated(mut value: Value) -> Value {
    map_strings(&mut value, RAW, &template);
    value
}

fn pairs_json(pairs: &[KeyValue]) -> Value {
    if pairs.is_empty() {
        return Value::Null;
    }
    pairs
        .iter()
        .map(|p| {
            compact(json!({
                "name": p.name,
                "value": p.value.clone().unwrap_or_default(),
                "description": p.description,
                "disabled": !p.enabled,
            }))
        })
        .collect()
}

fn scripts_json(scripts: Option<&Scripts>, location: &str, report: &mut Report) -> Value {
    let Some(scripts) = scripts else {
        return Value::Null;
    };
    let scripts = convert_scripts(scripts, Dialect::Insomnia, location, report);
    compact(json!({
        "preRequest": scripts.pre_request,
        "afterResponse": scripts.post_response,
    }))
}

fn auth_json(auth: Option<&AuthConfig>, location: &str, report: &mut Report) -> Value {
    match auth {
        None | Some(AuthConfig::Inherit) => Value::Null,
        Some(AuthConfig::None) => json!({ "type": "none" }),
        Some(auth) => match write_auth(AUTHS, auth, location, report) {
            Some((kind, mut value)) => {
                value["type"] = json!(kind);
                value
            }
            None => original_auth(FORMAT, auth, location, report).unwrap_or(Value::Null),
        },
    }
}

fn body_json(body: &Body, headers: &[KeyValue]) -> Value {
    let mime = header(headers, "content-type")
        .map(|m| m.split(';').next().unwrap_or(m).trim().to_owned())
        // L'en-tête ne vaut que s'il dit le même type de corps.
        .filter(|m| match body.kind {
            BodyType::Form | BodyType::Urlencoded => false,
            BodyType::Binary => !m.is_empty(),
            kind => !m.is_empty() && crate::ir::body_type_for(m) == kind,
        })
        .unwrap_or_else(|| mime_of(body.kind).to_owned());
    match body.kind {
        BodyType::None => Value::Null,
        BodyType::Binary => compact(json!({ "mimeType": mime, "fileName": body.src })),
        BodyType::Form | BodyType::Urlencoded => {
            let params: Vec<Value> = body
                .fields
                .iter()
                .map(|f| {
                    let file = f.kind == Some(FieldType::File);
                    compact(json!({
                        "name": f.name,
                        "type": file.then_some("file"),
                        "value": if file { String::new() } else { f.value.clone().unwrap_or_default() },
                        "fileName": if file { f.src.clone() } else { None },
                        "disabled": !f.enabled,
                    }))
                })
                .collect();
            json!({ "mimeType": mime, "params": params })
        }
        _ => json!({ "mimeType": mime, "text": body.content.clone().unwrap_or_default() }),
    }
}

/// `meta` toujours écrit : ses autres champs (`id`, dates) y reviennent.
fn meta_json(docs: Option<&String>, position: usize) -> Value {
    json!({ "description": docs.cloned().unwrap_or_default(), "sortKey": position })
}

fn example_json(example: &Example, position: usize) -> Value {
    compact(json!({
        "name": example.name,
        "meta": { "sortKey": position },
        "request": example.request.as_ref().map(|r| templated(compact(json!({
            "method": r.method,
            "url": r.url,
            "parameters": pairs_json(&r.params),
            "headers": pairs_json(&r.headers),
            "body": r.body.as_ref().map(|b| body_json(b, &r.headers)),
        })))),
        "response": compact(json!({
            "statusCode": example.response.status,
            "headers": example.response.headers.iter().map(|h| json!({
                "name": h.name, "value": h.value.clone().unwrap_or_default(),
            })).collect::<Vec<_>>(),
            "body": example.response.body.clone().unwrap_or_default(),
        })),
    }))
}

fn request_json(
    request: &Request,
    examples: &[Example],
    position: usize,
    location: &str,
    report: &mut Report,
) -> Value {
    if request.expect.as_ref().is_some_and(|e| !e.is_empty()) {
        lost(report, location, "expect");
    }
    let examples: Vec<Value> = examples
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut out = example_json(e, i);
            give_back(&e.extra, FORMAT, &mut out);
            if out["meta"].get("id").is_none() {
                out["meta"]["id"] = json!(format!("exp_{}", e.id));
            }
            out
        })
        .collect();
    templated(compact(json!({
        "url": bare_url(&request.url, &request.params),
        "name": request.name,
        "meta": meta_json(request.docs.as_ref(), position),
        "method": request.method,
        "body": request.body.as_ref().map(|b| body_json(b, &request.headers)),
        "parameters": pairs_json(&separate_params(&request.url, &request.params)),
        "pathParameters": pairs_json(&request.path_params),
        "headers": pairs_json(&request.headers),
        "authentication": auth_json(request.auth.as_ref(), location, report),
        "scripts": scripts_json(request.scripts.as_ref(), location, report),
        "examples": if examples.is_empty() { Value::Null } else { Value::Array(examples) },
    })))
}

fn folder_json(folder: &Folder, position: usize, location: &str, report: &mut Report) -> Value {
    let environment = variables_json(folder.variables.iter().map(|v| (&v.name, &v.value)));
    templated(compact(json!({
        "name": folder.name.clone().unwrap_or_default(),
        "meta": meta_json(folder.docs.as_ref(), position),
        "headers": pairs_json(&folder.headers),
        "authentication": auth_json(folder.auth.as_ref(), location, report),
        "scripts": scripts_json(folder.scripts.as_ref(), location, report),
        "environment": if folder.variables.is_empty() { Value::Null } else { environment },
    })))
}

/// Variables en objet ; `a.b` redevient un objet imbriqué, comme à l'origine,
/// sauf si `a` est aussi une variable.
fn variables_json<'a>(
    variables: impl Iterator<Item = (&'a String, &'a Option<String>)> + Clone,
) -> Value {
    let names: HashSet<&str> = variables.clone().map(|(name, _)| name.as_str()).collect();
    let mut out = JsonMap::new();
    for (name, value) in variables {
        let value = json!(value.clone().unwrap_or_default());
        let flat = name.split('.').any(str::is_empty)
            || name
                .match_indices('.')
                .any(|(at, _)| names.contains(&name[..at]));
        if flat {
            out.insert(name.clone(), value);
            continue;
        }
        let mut parts: Vec<&str> = name.split('.').collect();
        let last = parts.pop().unwrap_or_default();
        let mut current = &mut out;
        for part in parts {
            let next = current
                .entry(part)
                .or_insert_with(|| Value::Object(JsonMap::new()));
            let Value::Object(next) = next else {
                unreachable!("aucune variable ne porte le nom d'un objet")
            };
            current = next;
        }
        current.insert(last.to_owned(), value);
    }
    Value::Object(out)
}

/// Nœud v5 d'un élément, sans ses restes ni ses enfants.
pub(crate) fn node(
    item: &ImportItem,
    position: usize,
    location: &str,
    report: &mut Report,
) -> Value {
    match item {
        ImportItem::Live(_) => Value::Null,
        ImportItem::Folder { folder, .. } => folder_json(folder, position, location, report),
        ImportItem::Request { request, examples } => {
            request_json(request, examples, position, location, report)
        }
        ImportItem::Soap(soap) => {
            request_json(&soap_to_request(soap), &[], position, location, report)
        }
        ImportItem::Graphql(gql) => {
            let mut content = json!({ "query": gql.graphql.query });
            if let Some(variables) = &gql.graphql.variables {
                content["variables"] =
                    serde_json::from_str(variables).unwrap_or_else(|_| json!(variables));
            }
            if let Some(name) = &gql.operation_name {
                content["operationName"] = json!(name);
            }
            let method = match gql.transport {
                GraphqlTransport::Get => "GET",
                _ => "POST",
            };
            templated(compact(json!({
                "url": gql.url,
                "name": gql.name,
                "meta": meta_json(gql.docs.as_ref(), position),
                "method": method,
                "body": { "mimeType": "application/graphql", "text": content.to_string() },
                "headers": pairs_json(&gql.headers),
                "authentication": auth_json(gql.auth.as_ref(), location, report),
                "scripts": scripts_json(gql.scripts.as_ref(), location, report),
            })))
        }
    }
}

fn export_item(item: &ImportItem, position: usize, path: &str, report: &mut Report) -> Value {
    let location = format!("{path}/{}", item.name());
    let mut out = node(item, position, &location, report);
    let (extra, id) = match item {
        ImportItem::Live(_) => return out,
        ImportItem::Folder { folder, .. } => (&folder.extra, format!("fld_{}", folder.id)),
        ImportItem::Request { request, .. } => (&request.extra, format!("req_{}", request.id)),
        ImportItem::Soap(soap) => (&soap.extra, format!("req_{}", soap.id)),
        ImportItem::Graphql(gql) => (&gql.extra, format!("req_{}", gql.id)),
    };
    give_back(extra, FORMAT, &mut out);
    if out["meta"].get("id").is_none() {
        out["meta"]["id"] = json!(id);
    }
    if let ImportItem::Folder { children, .. } = item {
        out["children"] = children
            .iter()
            .enumerate()
            .map(|(i, child)| export_item(child, i, &location, report))
            .collect();
    }
    out
}

/// Racine du document (en-têtes, auth, scripts de la collection).
pub(crate) fn root_json(root: &Folder, name: &str, report: &mut Report) -> Value {
    templated(compact(json!({
        "type": COLLECTION,
        "schema_version": "5.1",
        "name": name,
        "meta": { "description": root.docs.clone().unwrap_or_default() },
        "headers": pairs_json(&root.headers),
        "authentication": auth_json(root.auth.as_ref(), "", report),
        "scripts": scripts_json(root.scripts.as_ref(), "", report),
    })))
}

pub fn export(import: &Import) -> Export {
    let mut report = Report::default();
    let mut out = root_json(&import.root, &import.name, &mut report);
    give_back(&import.root.extra, FORMAT, &mut out);
    if out["meta"].get("id").is_none() {
        out["meta"]["id"] = json!(format!("wrk_{}", import.root.id));
    }
    out["collection"] = import
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| export_item(item, i, "", &mut report))
        .collect();
    let subs: Vec<Value> = import
        .environments
        .iter()
        .map(|env| {
            let secrets: Vec<&String> = env
                .variables
                .iter()
                .filter(|v| v.secret)
                .map(|v| &v.name)
                .collect();
            if env.variables.iter().any(|v| !v.enabled) {
                lost(&mut report, &env.name, "disabled");
            }
            let data = variables_json(
                env.variables
                    .iter()
                    .filter(|v| v.enabled)
                    .map(|v| (&v.name, &v.value)),
            );
            compact(json!({
                "name": env.name,
                "meta": { "id": format!("env_{}", env.id), "isPrivate": false },
                "data": templated(data),
                "color": env.color,
                "confidentialKeys": if secrets.is_empty() { Value::Null } else { json!(secrets) },
            }))
        })
        .collect();
    let base = variables_json(import.root.variables.iter().map(|v| (&v.name, &v.value)));
    out["environments"] = json!({
        "name": "Base Environment",
        "meta": { "id": format!("env_{}", import.root.id), "isPrivate": false },
        "data": templated(base),
        "subEnvironments": subs,
    });
    let name = uf_model::slug::slugify(&import.name);
    Export {
        files: vec![(format!("{name}.insomnia.yaml"), to_yaml(&out))],
        report,
    }
}

/// Variables d'un objet d'environnement : `{ a: { b: 1 } }` donne `a.b`.
pub(crate) fn flat_variables(data: Option<&Value>) -> Vec<(String, String)> {
    fn walk(prefix: Option<&str>, value: &Value, out: &mut Vec<(String, String)>) {
        match value {
            Value::Object(map) if !map.is_empty() || prefix.is_none() => {
                for (key, value) in map {
                    let name = prefix.map_or_else(|| key.clone(), |p| format!("{p}.{key}"));
                    walk(Some(&name), value, out);
                }
            }
            other => out.push((prefix.unwrap_or_default().to_owned(), scalar_text(other))),
        }
    }
    let mut out = Vec::new();
    if let Some(data) = data {
        walk(None, data, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_come_back_even_when_one_name_starts_another() {
        let names = ["a.b", "a", "x.y.z", "x.w", ".c", "d..e", ""];
        let variables: Vec<(String, Option<String>)> = names
            .iter()
            .map(|name| ((*name).to_owned(), Some(format!("v{name}"))))
            .collect();
        let json = variables_json(variables.iter().map(|(name, value)| (name, value)));
        assert_eq!(json["x"]["y"]["z"], "vx.y.z");
        let mut back = flat_variables(Some(&json));
        back.sort();
        let mut wanted: Vec<_> = names
            .iter()
            .map(|name| ((*name).to_owned(), format!("v{name}")))
            .collect();
        wanted.sort();
        assert_eq!(back, wanted);
    }
}
