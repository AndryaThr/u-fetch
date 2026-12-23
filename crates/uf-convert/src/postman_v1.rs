//! Postman Collection v1 et export de compte (plan 35), import seul. Une
//! collection v1 est réécrite en v2.1 puis lue par [`crate::postman`].

use std::collections::HashSet;

use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;

use crate::common::{compact, list, scalar_text, str_of, text_of};
use crate::ir::{Ids, Import, Input, invalid};
use crate::postman;

/// Une collection v1 range ses requêtes à plat et leur ordre à part.
pub fn detect(value: &Value) -> bool {
    value.get("name").is_some()
        && value.get("requests").is_some_and(Value::is_array)
        && value.get("order").is_some_and(Value::is_array)
}

/// Export de compte : JSON unique, ou archive déjà ouverte dans `Input.files`.
pub fn detect_dump(input: &Input, value: Option<&Value>) -> bool {
    match value {
        Some(value) => {
            value.get("collections").is_some_and(Value::is_array)
                && (value.get("environments").is_some() || value.get("globals").is_some())
        }
        None => input.bytes.is_empty() && dump_files(input, "collection").next().is_some(),
    }
}

/// Fichiers `…/<kind>/<id>.json` de l'archive.
fn dump_files<'a>(input: &'a Input, kind: &'static str) -> impl Iterator<Item = &'a [u8]> {
    input.files.iter().filter_map(move |(path, bytes)| {
        let mut parts = path.rsplit('/');
        let file = parts.next()?;
        (file.ends_with(".json") && parts.next() == Some(kind)).then_some(bytes.as_slice())
    })
}

fn enabled(value: &Value) -> bool {
    value
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

fn entry(value: &Value) -> Value {
    let file = str_of(value, "type").as_deref() == Some("file");
    let text = value.get("value").map(scalar_text);
    compact(json!({
        "key": value.get("key"),
        "value": if file { None } else { text.clone() },
        "src": if file { text } else { None },
        "type": value.get("type"),
        "description": value.get("description"),
        "contentType": value.get("contentType"),
        "disabled": (!enabled(value)).then_some(true),
    }))
}

fn entries(value: &Value, key: &str) -> Vec<Value> {
    list(value, key).map(entry).collect()
}

/// En-têtes en texte : un par ligne, `//` devant ceux qui sont désactivés.
fn header_lines(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|line| {
            let (off, line) = match line.trim().strip_prefix("//") {
                Some(rest) => (true, rest),
                None => (false, line.trim()),
            };
            let (key, value) = line.split_once(':')?;
            Some(compact(json!({
                "key": key.trim(),
                "value": value.trim(),
                "disabled": off.then_some(true),
            })))
        })
        .collect()
}

fn headers(value: &Value) -> Vec<Value> {
    let data = entries(value, "headerData");
    if !data.is_empty() {
        return data;
    }
    match value.get("headers") {
        Some(Value::String(text)) => header_lines(text),
        Some(Value::Array(_)) => entries(value, "headers"),
        _ => Vec::new(),
    }
}

fn body(value: &Value) -> Option<Value> {
    let options = value.get("dataOptions").filter(|o| o.is_object());
    let raw = || match value.get("rawModeData").filter(|v| !v.is_null()) {
        Some(Value::Array(parts)) => parts.iter().map(scalar_text).collect(),
        Some(other) => scalar_text(other),
        None => value.get("data").map(scalar_text).unwrap_or_default(),
    };
    let out = match str_of(value, "dataMode")?.as_str() {
        "params" => json!({ "mode": "formdata", "formdata": entries(value, "data") }),
        "urlencoded" => json!({ "mode": "urlencoded", "urlencoded": entries(value, "data") }),
        "binary" => json!({ "mode": "file", "file": { "src": raw() } }),
        "graphql" => json!({ "mode": "graphql", "graphql": value.get("graphqlModeData") }),
        _ => {
            let raw = raw();
            if raw.is_empty() {
                return None;
            }
            json!({ "mode": "raw", "raw": raw })
        }
    };
    let mut out = compact(out);
    if let Some(options) = options {
        out["options"] = options.clone();
    }
    // Un formulaire vide est le corps par défaut d'une requête v1.
    let empty = ["formdata", "urlencoded"].iter().any(|k| {
        out.get(k)
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
    });
    (!empty).then_some(out)
}

/// Auth actuelle, ou `currentHelper` des exports plus anciens.
fn auth(value: &Value) -> Option<Value> {
    if let Some(auth) = value.get("auth").filter(|a| a.is_object()) {
        return Some(auth.clone());
    }
    let kind = match text_of(value, "currentHelper")?.as_str() {
        "basicAuth" => "basic",
        "bearerAuth" => "bearer",
        "digestAuth" => "digest",
        "oAuth1" => "oauth1",
        "oAuth2" => "oauth2",
        "hawkAuth" => "hawk",
        "awsSigV4" => "awsv4",
        "ntlmAuth" => "ntlm",
        "apikeyAuth" => "apikey",
        _ => return None,
    };
    let mut attributes = match value.get("helperAttributes") {
        Some(Value::Object(map)) => map.clone(),
        _ => JsonMap::new(),
    };
    attributes.remove("id");
    Some(json!({ "type": kind, kind: attributes }))
}

fn events(value: &Value) -> Option<Value> {
    if let Some(events) = value.get("events").filter(|e| e.is_array()) {
        return Some(events.clone());
    }
    let one = |listen: &str, key: &str| {
        text_of(value, key).map(|code| {
            json!({
                "listen": listen,
                "script": { "type": "text/javascript", "exec": code.split('\n').collect::<Vec<_>>() },
            })
        })
    };
    let events: Vec<Value> = [one("prerequest", "preRequestScript"), one("test", "tests")]
        .into_iter()
        .flatten()
        .collect();
    (!events.is_empty()).then_some(Value::Array(events))
}

fn response(value: &Value) -> Value {
    let code = value
        .pointer("/responseCode/code")
        .or_else(|| value.get("code"));
    compact(json!({
        "name": value.get("name"),
        "code": code,
        "status": value.pointer("/responseCode/name"),
        "header": headers(value),
        "body": value.get("text").or_else(|| value.get("body")),
        "originalRequest": value.get("request").filter(|r| r.is_object()).map(request),
    }))
}

fn request(value: &Value) -> Value {
    let variables = match value.get("pathVariables") {
        Some(Value::Object(map)) if list(value, "pathVariableData").next().is_none() => map
            .iter()
            .map(|(key, v)| json!({ "key": key, "value": scalar_text(v) }))
            .collect(),
        _ => entries(value, "pathVariableData"),
    };
    let url = str_of(value, "url").unwrap_or_default();
    let mut query = entries(value, "queryParams");
    if query.is_empty() {
        query = crate::common::query_params(&url)
            .into_iter()
            .map(|p| json!({ "key": p.name, "value": p.value }))
            .collect();
    }
    compact(json!({
        "method": text_of(value, "method").unwrap_or_else(|| "GET".to_owned()),
        "url": { "raw": url, "query": query, "variable": variables },
        "header": headers(value),
        "body": body(value),
        "auth": auth(value),
        "description": value.get("description"),
    }))
}

/// Dossiers puis requêtes d'un conteneur, dans l'ordre déclaré ; `done` évite
/// boucles et doublons.
fn items<'a>(
    root: &'a Value,
    container: &'a Value,
    is_root: bool,
    done: &mut HashSet<&'a str>,
) -> Vec<Value> {
    let id = |v: &'a Value| v.get("id").and_then(Value::as_str).unwrap_or("");
    let own = id(container);
    let ordered = |key: &str, order: &str, parent: &str| {
        let all: Vec<&'a Value> = list(root, key).collect();
        let order: Vec<&str> = list(container, order).filter_map(Value::as_str).collect();
        let mut out: Vec<&'a Value> = order
            .iter()
            .filter_map(|wanted| all.iter().copied().find(|v| id(v) == *wanted))
            .collect();
        // Enfants que l'ordre oublie : rattachés par leur parent déclaré.
        out.extend(all.into_iter().filter(|v| {
            let above = v.get(parent).and_then(Value::as_str).unwrap_or("");
            !order.contains(&id(v)) && !is_root && !above.is_empty() && above == own
        }));
        out
    };
    let mut out = Vec::new();
    for folder in ordered("folders", "folders_order", "folder") {
        if done.insert(id(folder)) {
            out.push(compact(json!({
                "name": folder.get("name"),
                "description": folder.get("description"),
                "auth": auth(folder),
                "event": events(folder),
                "item": items(root, folder, false, done),
            })));
        }
    }
    for item in ordered("requests", "order", "folder") {
        if done.insert(id(item)) {
            out.push(item_json(item));
        }
    }
    if is_root {
        // Ni ordre ni parent connus : à la racine, plutôt que perdus.
        for folder in list(root, "folders") {
            let parent = folder.get("folder").and_then(Value::as_str);
            if parent.is_none_or(str::is_empty) && done.insert(id(folder)) {
                out.push(compact(json!({
                    "name": folder.get("name"),
                    "description": folder.get("description"),
                    "auth": auth(folder),
                    "event": events(folder),
                    "item": items(root, folder, false, done),
                })));
            }
        }
        for item in list(root, "requests") {
            if done.insert(id(item)) {
                out.push(item_json(item));
            }
        }
    }
    out
}

fn item_json(value: &Value) -> Value {
    compact(json!({
        "name": value.get("name"),
        "request": request(value),
        "event": events(value),
        "response": list(value, "responses").map(response).collect::<Vec<_>>(),
    }))
}

/// Collection v1 → v2.1.
pub fn to_v21(value: &Value) -> Value {
    compact(json!({
        "info": compact(json!({
            "name": value.get("name"),
            "description": value.get("description"),
            "schema": postman::SCHEMA_V21,
        })),
        "item": items(value, value, true, &mut HashSet::new()),
        "auth": auth(value),
        "event": events(value),
        "variable": list(value, "variables").map(entry).collect::<Vec<_>>(),
    }))
}

/// Collection de n'importe quelle version, éventuellement sous `collection`.
fn collection(value: &Value, ids: Ids<'_>) -> Option<Import> {
    let value = value
        .get("collection")
        .filter(|v| v.is_object())
        .unwrap_or(value);
    if postman::detect(value) {
        Some(postman::read(value, ids))
    } else if detect(value) {
        Some(postman::read(&to_v21(value), ids))
    } else {
        None
    }
}

/// Export de compte : une collection par `Import`. Les environnements du compte
/// n'appartiennent à aucune : chacune en reçoit une copie.
pub fn import_dump(input: &Input, ids: Ids<'_>) -> Result<Vec<Import>, CoreError> {
    let parse = |bytes: &[u8]| {
        serde_json::from_slice::<Value>(bytes).map_err(|e| invalid("postman-dump", e.to_string()))
    };
    let (collections, mut environments) = if input.bytes.is_empty() {
        let read = |kind| {
            dump_files(input, kind)
                .map(parse)
                .collect::<Result<Vec<_>, _>>()
        };
        (read("collection")?, read("environment")?)
    } else {
        let value = parse(input.text().as_bytes())?;
        let all = |key| list(&value, key).cloned().collect::<Vec<_>>();
        let mut environments = all("environments");
        let globals = all("globals");
        if !globals.is_empty() {
            environments.push(json!({ "name": "Globals", "values": globals }));
        }
        (all("collections"), environments)
    };
    for environment in &mut environments {
        if let Some(inner) = environment.get("environment").filter(|e| e.is_object()) {
            *environment = inner.clone();
        }
    }
    let mut out = Vec::new();
    for value in &collections {
        let Some(mut import) = collection(value, ids) else {
            return Err(invalid(
                "postman-dump",
                str_of(value, "name").unwrap_or_default(),
            ));
        };
        import.format = crate::ir::Format::PostmanDump;
        for environment in &environments {
            postman::environment(environment, ids, &mut import);
        }
        out.push(import);
    }
    if out.is_empty() {
        return Err(crate::ir::unknown_format(input));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_follow_the_declared_order_without_looping() {
        let value = json!({
            "id": "c", "name": "V1", "order": ["r2"], "folders_order": ["f1"],
            "folders": [
                { "id": "f1", "name": "A", "order": ["r1"], "folders_order": ["f1", "f2"] },
                { "id": "f2", "name": "B", "order": [], "folder": "f1" }
            ],
            "requests": [
                { "id": "r1", "name": "One", "url": "http://h/1", "headers": "A: 1\n//B: 2\n" },
                { "id": "r2", "name": "Two", "url": "http://h/2" },
                { "id": "r3", "name": "Lost", "url": "http://h/3" }
            ]
        });
        let out = to_v21(&value);
        let names: Vec<&str> = list(&out, "item")
            .filter_map(|v| v["name"].as_str())
            .collect();
        assert_eq!(names, ["A", "Two", "Lost"]);
        assert_eq!(out["item"][0]["item"][0]["name"], "B");
        let one = &out["item"][0]["item"][1]["request"];
        assert_eq!(
            one["header"][1],
            json!({ "key": "B", "value": "2", "disabled": true })
        );
    }
}
