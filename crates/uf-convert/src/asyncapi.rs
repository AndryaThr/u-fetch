//! AsyncAPI 2.x et 3.x (plan 41), import seul : un canal WebSocket ou HTTP devient
//! une requête, les canaux MQTT d'un serveur un seul client. Les messages que
//! l'application reçoit sont enregistrés, avec un exemple tiré de leur schéma.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::slug::slugify;

use crate::common::{list, scalar_text, str_of, text_of};
use crate::ir::{Format, Ids, Import, Input, Note, kv};
use crate::live::{self, Protocol};
use crate::openapi::{Spec, parse_document, sample, server_template};

pub fn detect(value: &Value) -> bool {
    value.get("asyncapi").is_some_and(Value::is_string)
}

/// Canal, vu du client.
struct Channel {
    name: String,
    address: String,
    docs: Option<String>,
    /// Paramètres de la query et en-têtes de la connexion (binding `ws`).
    params: Value,
    headers: Value,
    /// Nom et exemple des messages à envoyer.
    sent: Vec<(String, String)>,
    listened: bool,
}

/// Exemple d'un message.
fn payload(message: &Value) -> String {
    let example = list(message, "examples")
        .find_map(|e| e.get("payload"))
        .cloned();
    let value = example.unwrap_or_else(|| {
        let schema = message.get("payload").cloned().unwrap_or_default();
        // v3 : `{schemaFormat, schema}`.
        sample(schema.get("schema").unwrap_or(&schema), 0)
    });
    match value {
        Value::Object(_) | Value::Array(_) => {
            serde_json::to_string_pretty(&value).unwrap_or_default()
        }
        other => scalar_text(&other),
    }
}

fn messages(found: Option<&Value>) -> Vec<(String, String)> {
    let named = |key: Option<&str>, message: &Value| {
        let name = text_of(message, "name")
            .or_else(|| text_of(message, "messageId"))
            .or_else(|| key.map(str::to_owned))
            .or_else(|| text_of(message, "title"));
        (
            name.unwrap_or_else(|| "message".to_owned()),
            payload(message),
        )
    };
    match found {
        Some(Value::Array(items)) => items.iter().map(|m| named(None, m)).collect(),
        // v2 : un message, ou `oneOf` ; v3 : messages par nom.
        Some(value) if value.get("oneOf").is_some() => {
            list(value, "oneOf").map(|m| named(None, m)).collect()
        }
        Some(value) if value.get("payload").is_some() => vec![named(None, value)],
        Some(Value::Object(map)) => map.iter().map(|(k, m)| named(Some(k), m)).collect(),
        _ => Vec::new(),
    }
}

/// Propriétés d'un schéma objet, en lignes nom/valeur.
fn fields(schema: Option<&Value>) -> Value {
    schema
        .and_then(|s| s.get("properties"))
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(name, property)| json!({ "name": name, "value": scalar_text(&sample(property, 0)) }))
        .collect()
}

fn channels(spec: &mut Spec<'_>, import: &mut Import) -> Vec<Channel> {
    let three = str_of(&spec.root, "asyncapi").is_some_and(|v| v.starts_with('3'));
    let raw = spec.root.get("channels").cloned().unwrap_or_default();
    let operations = spec.root.get("operations").cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (key, value) in raw.as_object().into_iter().flatten() {
        let channel = spec.resolve(value, 0);
        let address = text_of(&channel, "address").unwrap_or_else(|| key.clone());
        for (name, parameter) in channel
            .get("parameters")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let schema = parameter.get("schema").unwrap_or(parameter);
            let known = import.root.variables.iter().any(|v| v.name == *name);
            if !known {
                import
                    .root
                    .variables
                    .push(kv(name.clone(), scalar_text(&sample(schema, 0))));
            }
        }
        let (sent, listened) = if three {
            let (mut sent, mut listened, mut described) = (Vec::new(), false, false);
            for operation in operations.as_object().into_iter().flat_map(|m| m.values()) {
                let target = operation.pointer("/channel/$ref").and_then(Value::as_str);
                let target = target.map(|t| t.replace("~1", "/").replace("~0", "~"));
                if target.as_deref() != Some(&format!("#/channels/{key}")) {
                    continue;
                }
                described = true;
                let operation = spec.resolve(operation, 0);
                if str_of(&operation, "action").as_deref() == Some("receive") {
                    let own = operation.get("messages").or(channel.get("messages"));
                    sent.extend(messages(own));
                } else {
                    listened = true;
                }
            }
            if !described {
                sent = messages(channel.get("messages"));
            }
            (sent, listened || !described)
        } else {
            // v2 : `publish` décrit ce qu'un client peut publier.
            (
                messages(channel.pointer("/publish/message")),
                channel.get("subscribe").is_some(),
            )
        };
        out.push(Channel {
            name: text_of(&channel, "title").unwrap_or_else(|| key.clone()),
            address,
            docs: text_of(&channel, "description"),
            params: fields(channel.pointer("/bindings/ws/query")),
            headers: fields(channel.pointer("/bindings/ws/headers")),
            sent,
            listened,
        });
    }
    out
}

/// Remplace `{param}` par `+`, joker d'un niveau de topic.
fn wildcard(address: &str) -> String {
    address
        .split('/')
        .map(|level| if level.contains('{') { "+" } else { level })
        .collect::<Vec<_>>()
        .join("/")
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let root = parse_document(&input.text())?;
    if !detect(&root) {
        return Err(crate::ir::unknown_format(input));
    }
    let mut spec = Spec {
        root,
        files: &input.files,
        external: BTreeMap::new(),
    };
    let info = spec.root.get("info").cloned().unwrap_or_default();
    let name = text_of(&info, "title").unwrap_or_else(|| "AsyncAPI".to_owned());
    let mut out = Import::new(Format::Asyncapi, name.clone(), ids());
    out.root.docs = text_of(&info, "description");
    let channels = channels(&mut spec, &mut out);

    let servers = spec.root.get("servers").cloned().unwrap_or_default();
    let servers = spec.resolve(&servers, 0);
    let mut several = Vec::new();
    for (key, server) in servers.as_object().into_iter().flatten() {
        let wire = str_of(server, "protocol")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let (protocol, scheme) = match wire.as_str() {
            "ws" | "wss" => (Protocol::Ws, wire.as_str()),
            "http" | "https" => (Protocol::Sse, wire.as_str()),
            "mqtt" | "mqtt5" => (Protocol::Mqtt, "mqtt"),
            "mqtts" | "secure-mqtt" => (Protocol::Mqtt, "mqtts"),
            _ => {
                out.report
                    .ignored
                    .push(Note::new(key, "item-unsupported").arg("type", wire));
                continue;
            }
        };
        for (name, variable) in server
            .get("variables")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let value = variable.get("default").map(scalar_text);
            out.root
                .variables
                .push(kv(name.clone(), value.unwrap_or_default()));
        }
        let host = str_of(server, "url")
            .or_else(|| {
                let path = str_of(server, "pathname").unwrap_or_default();
                Some(format!("{}{path}", str_of(server, "host")?))
            })
            .unwrap_or_else(|| "localhost".to_owned());
        let host = host.split_once("://").map_or(host.as_str(), |(_, h)| h);
        let base = format!("{scheme}://{}", host.trim_end_matches('/'));
        several.push((key.clone(), protocol, server_template(&base)));
    }
    // Plusieurs serveurs du même protocole : le premier donne l'URL.
    let mut done: Vec<Protocol> = Vec::new();
    for (key, protocol, base) in several {
        if done.contains(&protocol) {
            crate::common::kept(&mut out, &key, &base);
            continue;
        }
        done.push(protocol);
        let variable = match protocol {
            Protocol::Ws => "wsUrl",
            Protocol::Mqtt => "mqttUrl",
            _ => "baseUrl",
        };
        out.root.variables.push(kv(variable, base));
        if protocol == Protocol::Mqtt {
            let subscriptions: Vec<Value> = channels
                .iter()
                .filter(|c| c.listened)
                .map(|c| json!({ "topic": wildcard(&c.address) }))
                .collect();
            let publishes: Vec<Value> = channels
                .iter()
                .flat_map(|c| c.sent.iter().map(move |message| (c, message)))
                .map(|(c, (name, text))| {
                    json!({ "name": name, "topic": server_template(&c.address), "payload": text })
                })
                .collect();
            let fields = json!({
                "broker": "{{mqttUrl}}",
                "version": "3.1.1",
                "subscriptions": subscriptions,
                "publishes": publishes,
            });
            let item = live::item(protocol, &name, &key, fields, ids, &mut out);
            out.items.extend(item);
            continue;
        }
        for channel in &channels {
            let path = server_template(channel.address.trim_start_matches('/'));
            let url = format!("{{{{{variable}}}}}/{path}");
            let mut fields = json!({
                "url": url,
                "params": channel.params,
                "headers": channel.headers,
                "docs": channel.docs,
            });
            if protocol == Protocol::Ws {
                fields["messages"] = channel
                    .sent
                    .iter()
                    .map(|(name, text)| live::message(name, text))
                    .collect();
            } else if channel.listened {
                fields["method"] = json!("GET");
            } else {
                out.report
                    .ignored
                    .push(Note::new(&channel.name, "item-unsupported").arg("type", "HTTP publish"));
                continue;
            }
            let item = live::item(
                protocol,
                &channel.name,
                &channel.name,
                fields,
                ids,
                &mut out,
            );
            out.items.extend(item);
        }
    }
    // Le contrat reste avec la collection : ses schémas décrivent les messages.
    let extension = if input.text().trim_start().starts_with('{') {
        "json"
    } else {
        "yaml"
    };
    out.files.push((
        format!("specs/{}.{extension}", slugify(&name)),
        input.bytes.clone(),
    ));
    Ok(out)
}
