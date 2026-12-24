//! AsyncAPI 2.x et 3.x (plans 41 et 53). Import : un canal WebSocket ou HTTP devient
//! une requête, les canaux MQTT d'un serveur un seul client. Les messages que
//! l'application reçoit sont enregistrés, avec un exemple tiré de leur schéma.
//! L'export fait le chemin inverse, Socket.IO compris (protocole `socket.io`).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::slug::slugify;

use crate::common::{Export, lost};
use crate::common::{list, scalar_text, str_of, text_of};
use crate::infer::infer;
use crate::ir::{Format, Ids, Import, ImportItem, Input, Note, Report, kv, node_to_json};
use crate::live::{self, Live, Protocol};
use crate::openapi::{Spec, parse_document, sample, server_template};
use uf_model::collection::KeyValue;
use uf_model::protocol::MessageType;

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
    /// Noms des messages reçus (événements Socket.IO).
    heard: Vec<String>,
    /// Serveurs qui portent le canal ; vide : tous.
    servers: Vec<String>,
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
        Some(value) if value.get("payload").is_some() || value["name"].is_string() => {
            vec![named(None, value)]
        }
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
        let mut heard = Vec::new();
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
                    heard.extend(messages(operation.get("messages")));
                }
            }
            if !described {
                sent = messages(channel.get("messages"));
            }
            (sent, listened || !described)
        } else {
            heard.extend(messages(channel.pointer("/subscribe/message")));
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
            heard: heard.into_iter().map(|(name, _)| name).collect(),
            // v2 : noms ; v3 : `$ref` vers les serveurs.
            servers: list(value, "servers")
                .filter_map(|s| s.as_str().or_else(|| s.get("$ref")?.as_str()))
                .map(|s| s.trim_start_matches("#/servers/").to_owned())
                .collect(),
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

/// Émission Socket.IO d'un message : une liste donne plusieurs arguments.
fn emit((name, text): &(String, String)) -> Value {
    let args = match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(args)) => args,
        Ok(value) => vec![value],
        Err(_) if text.is_empty() => Vec::new(),
        Err(_) => vec![json!(text)],
    };
    json!({ "event": name, "args": args })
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
            "socket.io" | "socketio" => (Protocol::Sio, "http"),
            "socket.ios" => (Protocol::Sio, "https"),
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
    // Plusieurs serveurs du même protocole : le premier donne l'URL, sauf pour les
    // canaux qui nomment le leur.
    let mut done: Vec<Protocol> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for (key, protocol, base) in several {
        let first = !done.contains(&protocol);
        done.push(protocol);
        let channels: Vec<&Channel> = channels
            .iter()
            .filter(|c| c.servers.contains(&key) || (first && c.servers.is_empty()))
            .collect();
        if channels.is_empty() {
            crate::common::kept(&mut out, &key, &base);
            continue;
        }
        let stem = match protocol {
            Protocol::Ws => "wsUrl",
            Protocol::Mqtt => "mqttUrl",
            Protocol::Sio => "socketUrl",
            _ => "baseUrl",
        };
        let count = names.iter().filter(|n| n.starts_with(stem)).count();
        let variable = match count {
            0 => stem.to_owned(),
            n => format!("{stem}{}", n + 1),
        };
        names.push(variable.clone());
        out.root.variables.push(kv(variable.clone(), base));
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
                "broker": format!("{{{{{variable}}}}}"),
                "version": "3.1.1",
                "subscriptions": subscriptions,
                "publishes": publishes,
            });
            let item = live::item(protocol, &name, &key, fields, ids, &mut out);
            out.items.extend(item);
            continue;
        }
        for channel in channels {
            if protocol == Protocol::Sio {
                let emits: Vec<Value> = channel.sent.iter().map(emit).collect();
                let namespace = Some(&channel.address).filter(|a| *a != "/");
                let fields = json!({
                    "url": format!("{{{{{variable}}}}}"),
                    "params": channel.params,
                    "headers": channel.headers,
                    "docs": channel.docs,
                    "socketio": crate::common::compact(json!({
                        "namespace": namespace,
                        "listen": channel.heard,
                    })),
                    "emits": emits,
                });
                let name = &channel.name;
                let item = live::item(protocol, name, name, fields, ids, &mut out);
                out.items.extend(item);
                continue;
            }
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
    let path = format!("specs/{}.{extension}", slugify(&name));
    out.files.push((path.clone(), input.bytes.clone()));
    out.spec = Some(path);
    Ok(out)
}

// ---------------------------------------------------------------- export

/// Serveur d'un export : protocole d'AsyncAPI, adresse et variables.
struct Server {
    key: String,
    protocol: String,
    host: String,
    path: String,
}

/// Canal à écrire.
#[derive(Default)]
struct Wire {
    key: String,
    title: String,
    address: String,
    server: String,
    docs: Option<String>,
    query: Vec<KeyValue>,
    headers: Vec<KeyValue>,
    sent: Vec<(String, Value)>,
    heard: Vec<String>,
    listened: bool,
}

struct Writer<'i> {
    import: &'i Import,
    servers: Vec<Server>,
    wires: Vec<Wire>,
    report: Report,
}

/// `{{x}}` → `{x}`.
fn braces(text: &str) -> String {
    text.replace("{{", "{").replace("}}", "}")
}

/// Noms des `{x}` d'un texte.
fn names(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split('{')
        .skip(1)
        .filter_map(|part| Some(part.split_once('}')?.0.to_owned()))
}

/// Contenu d'un message : JSON s'il en est un.
fn content(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!(text))
}

impl Writer<'_> {
    fn variable(&self, name: &str) -> Option<&str> {
        let found = self.import.root.variables.iter().find(|v| v.name == name)?;
        found.value.as_deref()
    }

    /// Serveur de l'adresse `url` (sa variable de tête remplacée) et reste du chemin.
    fn server(&mut self, url: &str, protocol: &str) -> (String, String) {
        let head = url
            .strip_prefix("{{")
            .and_then(|rest| rest.split_once("}}"))
            .and_then(|(name, rest)| Some((self.variable(name)?.to_owned(), rest)));
        let (base, rest) = match &head {
            Some((value, rest)) => (value.as_str(), *rest),
            None => {
                let start = url.find("://").map_or(0, |at| at + 3);
                url.split_at(url[start..].find('/').map_or(url.len(), |at| start + at))
            }
        };
        let (scheme, address) = base.split_once("://").unwrap_or(("", base));
        let secure = matches!(scheme, "wss" | "https" | "mqtts");
        let protocol = format!("{protocol}{}", if secure { "s" } else { "" });
        let (host, path) = address.split_once('/').unwrap_or((address, ""));
        let (host, path) = (braces(host), braces(path.trim_end_matches('/')));
        let known = self
            .servers
            .iter()
            .find(|s| s.protocol == protocol && s.host == host && s.path == path);
        let key = known.map(|s| s.key.clone()).unwrap_or_else(|| {
            let stem = protocol.replace('.', "");
            let used = |key: &str| self.servers.iter().any(|s| s.key == key);
            let key = uf_model::slug::unique(&stem, used);
            self.servers.push(Server {
                key: key.clone(),
                protocol,
                host,
                path,
            });
            key
        });
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        (key, braces(rest))
    }

    /// Ajoute un canal, ou complète celui de la même adresse.
    fn wire(&mut self, mut wire: Wire) {
        let same = |w: &&mut Wire| w.address == wire.address && w.server == wire.server;
        if let Some(known) = self.wires.iter_mut().find(same) {
            known.listened |= wire.listened;
            for name in wire.heard {
                if !known.heard.contains(&name) {
                    known.heard.push(name);
                }
            }
            for message in wire.sent {
                if !known.sent.contains(&message) {
                    known.sent.push(message);
                }
            }
            return;
        }
        let used = |key: &str| self.wires.iter().any(|w| w.key == key);
        wire.key = uf_model::slug::unique(&slugify(&wire.title), used);
        self.wires.push(wire);
    }

    fn walk(&mut self, items: &[ImportItem], path: &str) {
        for item in items {
            let location = format!("{path}/{}", item.name());
            let live = match item {
                ImportItem::Folder { children, .. } => {
                    self.walk(children, &location);
                    continue;
                }
                ImportItem::Live(live) => live.as_ref(),
                ImportItem::Request { .. } => {
                    self.skip(location, "HTTP");
                    continue;
                }
                ImportItem::Graphql(_) => {
                    self.skip(location, "GraphQL");
                    continue;
                }
                ImportItem::Soap(_) => {
                    self.skip(location, "SOAP");
                    continue;
                }
            };
            self.live(live, location);
        }
    }

    fn skip(&mut self, location: String, kind: &str) {
        self.report
            .ignored
            .push(Note::new(location, "item-unsupported").arg("type", kind));
    }

    fn live(&mut self, live: &Live, location: String) {
        let (auth, scripts) = match live {
            Live::Ws(r) => (r.auth.as_ref(), r.scripts.is_some()),
            Live::Sse(r) => (r.auth.as_ref(), r.scripts.is_some()),
            Live::Sio(r) => (r.auth.as_ref(), r.scripts.is_some()),
            Live::Mqtt(r) => (None, r.scripts.is_some()),
            Live::Grpc(_) => return self.skip(location, "gRPC"),
        };
        if let Some(auth) = auth.filter(|a| !a.is_none() && !a.is_inherit()) {
            self.report
                .ignored
                .push(Note::new(&location, "lost-auth").arg("type", auth.kind_code()));
        }
        if scripts {
            lost(&mut self.report, &location, "scripts");
        }
        self.report.imported += 1;
        match live {
            Live::Ws(r) => {
                let (server, address) = self.server(&r.url, "ws");
                let named = |(at, m): (usize, &uf_model::protocol::RealtimeMessage)| {
                    if m.kind == MessageType::Binary || m.src.is_some() {
                        return None;
                    }
                    let name = m
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("message{}", at + 1));
                    Some((name, content(m.content.as_deref().unwrap_or_default())))
                };
                let sent: Vec<_> = r.messages.iter().enumerate().filter_map(named).collect();
                if sent.len() < r.messages.len() {
                    lost(&mut self.report, &location, "body");
                }
                self.wire(Wire {
                    title: r.name.clone(),
                    address,
                    server,
                    docs: r.docs.clone(),
                    query: r.params.clone(),
                    headers: r.headers.clone(),
                    sent,
                    listened: true,
                    ..Wire::default()
                });
            }
            Live::Sse(r) => {
                let (server, address) = self.server(&r.url, "http");
                let events = r.sse.as_ref().map(|s| s.events.clone());
                self.wire(Wire {
                    title: r.name.clone(),
                    address,
                    server,
                    docs: r.docs.clone(),
                    query: r.params.clone(),
                    headers: r.headers.clone(),
                    heard: events.unwrap_or_default(),
                    listened: true,
                    ..Wire::default()
                });
            }
            Live::Sio(r) => {
                let (server, _) = self.server(&r.url, "socket.io");
                let options = r.socketio.as_ref();
                let namespace = options.and_then(|o| o.namespace.clone());
                let sent = r.emits.iter().map(|emit| {
                    let mut args: Vec<Value> =
                        emit.args.iter().map(|a| node_to_json(&a.0)).collect();
                    // Un seul argument s'écrit seul, sauf s'il est déjà une liste.
                    let value = match args.len() {
                        1 if !args[0].is_array() => args.remove(0),
                        _ => Value::Array(args),
                    };
                    (emit.event.clone(), value)
                });
                let sent = sent.collect();
                self.wire(Wire {
                    title: r.name.clone(),
                    address: namespace.unwrap_or_else(|| "/".to_owned()),
                    server,
                    docs: r.docs.clone(),
                    query: r.params.clone(),
                    headers: r.headers.clone(),
                    sent,
                    heard: options.map(|o| o.listen.clone()).unwrap_or_default(),
                    listened: true,
                    ..Wire::default()
                });
            }
            Live::Mqtt(r) => {
                let (server, _) = self.server(&r.broker, "mqtt");
                for topic in &r.subscriptions {
                    let mut level = 0;
                    let address: Vec<String> = topic
                        .topic
                        .split('/')
                        .map(|part| {
                            if part != "+" {
                                return braces(part);
                            }
                            level += 1;
                            format!("{{level{level}}}")
                        })
                        .collect();
                    self.wire(Wire {
                        title: topic.topic.clone(),
                        address: address.join("/"),
                        server: server.clone(),
                        listened: true,
                        ..Wire::default()
                    });
                }
                for publish in &r.publishes {
                    let name = publish
                        .name
                        .clone()
                        .unwrap_or_else(|| publish.topic.clone());
                    let payload = content(publish.payload.as_deref().unwrap_or_default());
                    self.wire(Wire {
                        title: publish.topic.clone(),
                        address: braces(&publish.topic),
                        server: server.clone(),
                        sent: vec![(name, payload)],
                        ..Wire::default()
                    });
                }
            }
            Live::Grpc(_) => {}
        }
    }

    /// Valeurs par défaut des `{x}` d'un texte.
    fn defaults(&self, text: &str) -> Vec<(String, String)> {
        names(text)
            .map(|name| {
                let value = self.variable(&name).unwrap_or_default().to_owned();
                (name, value)
            })
            .collect()
    }
}

/// Propriétés d'un binding `ws`.
fn binding(pairs: &[KeyValue]) -> Value {
    if pairs.is_empty() {
        return Value::Null;
    }
    let properties: serde_json::Map<String, Value> = pairs
        .iter()
        .map(|p| {
            let value = p.value.as_deref().unwrap_or_default();
            (
                p.name.clone(),
                json!({ "type": "string", "default": value }),
            )
        })
        .collect();
    json!({ "type": "object", "properties": properties })
}

fn described(name: &str, value: Option<&Value>) -> Value {
    match value {
        Some(value) => json!({
            "name": name,
            "contentType": if value.is_string() { "text/plain" } else { "application/json" },
            "payload": infer(&[value]),
            "examples": [{ "payload": value }],
        }),
        None => json!({ "name": name }),
    }
}

/// Écrit les requêtes temps réel en AsyncAPI 3.0 (`three`) ou 2.6.
pub fn export(import: &Import, three: bool) -> Export {
    let mut writer = Writer {
        import,
        servers: Vec::new(),
        wires: Vec::new(),
        report: Report::default(),
    };
    writer.walk(&import.items, "");
    let version = if three { "3.0.0" } else { "2.6.0" };
    let mut info = json!({ "title": import.name, "version": "1.0.0" });
    if let Some(docs) = &import.root.docs {
        info["description"] = json!(docs);
    }
    let mut root = json!({ "asyncapi": version, "info": info });
    let mut servers = json!({});
    for server in &writer.servers {
        let slash = if server.path.is_empty() { "" } else { "/" };
        let address = format!("{}{slash}{}", server.host, server.path);
        let variables: serde_json::Map<String, Value> = writer
            .defaults(&address)
            .into_iter()
            .map(|(name, value)| (name, json!({ "default": value })))
            .collect();
        let mut out = json!({ "protocol": server.protocol });
        if three {
            out["host"] = json!(server.host);
            if !server.path.is_empty() {
                out["pathname"] = json!(format!("/{}", server.path));
            }
        } else {
            out["url"] = json!(address);
        }
        if !variables.is_empty() {
            out["variables"] = Value::Object(variables);
        }
        servers[&server.key] = out;
    }
    let (mut channels, mut operations) = (json!({}), json!({}));
    for wire in &writer.wires {
        let parameters: serde_json::Map<String, Value> = writer
            .defaults(&wire.address)
            .into_iter()
            .map(|(name, value)| {
                let value = json!({ "default": value });
                let schema = json!({ "schema": { "type": "string", "default": value["default"] } });
                (name, if three { value } else { schema })
            })
            .collect();
        let mut out = json!({});
        if let Some(docs) = &wire.docs {
            out["description"] = json!(docs);
        }
        if !parameters.is_empty() {
            out["parameters"] = Value::Object(parameters);
        }
        let binding = crate::common::compact(json!({
            "query": binding(&wire.query),
            "headers": binding(&wire.headers),
        }));
        if binding.as_object().is_some_and(|b| !b.is_empty()) {
            out["bindings"] = json!({ "ws": binding });
        }
        if three {
            out["address"] = json!(wire.address);
            out["title"] = json!(wire.title);
            out["servers"] = json!([{ "$ref": format!("#/servers/{}", wire.server) }]);
            let mut messages = json!({});
            let mut refer = |name: &str, value: Option<&Value>| {
                let used = |key: &str| messages.get(key).is_some();
                let key = uf_model::slug::unique(&slugify(name), used);
                messages[&key] = described(name, value);
                json!({ "$ref": format!("#/channels/{}/messages/{key}", wire.key) })
            };
            let sent: Vec<Value> = wire.sent.iter().map(|(n, v)| refer(n, Some(v))).collect();
            let heard: Vec<Value> = wire.heard.iter().map(|n| refer(n, None)).collect();
            if messages.as_object().is_some_and(|m| !m.is_empty()) {
                out["messages"] = messages;
            }
            let channel = json!({ "$ref": format!("#/channels/{}", wire.key) });
            // Du point de vue de l'application décrite : elle reçoit ce que le client envoie.
            let sides = [
                ("receive", !sent.is_empty(), sent),
                ("send", wire.listened, heard),
            ];
            for (action, present, messages) in sides {
                if present {
                    let mut operation = json!({ "action": action, "channel": channel });
                    if !messages.is_empty() {
                        operation["messages"] = json!(messages);
                    }
                    operations[format!("{action}-{}", wire.key)] = operation;
                }
            }
            channels[&wire.key] = out;
        } else {
            out["servers"] = json!([wire.server]);
            let group = |mut messages: Vec<Value>| match messages.len() {
                0 => json!({}),
                1 => json!({ "message": messages.remove(0) }),
                _ => json!({ "message": { "oneOf": messages } }),
            };
            if !wire.sent.is_empty() {
                let sent = wire.sent.iter().map(|(n, v)| described(n, Some(v)));
                out["publish"] = group(sent.collect());
            }
            if wire.listened {
                out["subscribe"] = group(wire.heard.iter().map(|n| described(n, None)).collect());
            }
            // Les canaux 2.x portent leur adresse : deux serveurs, deux clés.
            // Le schéma 2.x refuse un canal sans nom.
            let mut key = match wire.address.as_str() {
                "" => "/".to_owned(),
                address => address.to_owned(),
            };
            while channels.get(&key).is_some() {
                key.push('/');
            }
            channels[&key] = out;
        }
    }
    root["servers"] = servers;
    root["channels"] = channels;
    if three {
        root["operations"] = operations;
    }
    let text = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
    Export {
        files: vec![(format!("{}.asyncapi.json", slugify(&import.name)), text)],
        report: writer.report,
    }
}
