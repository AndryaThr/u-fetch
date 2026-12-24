//! MQTT 3.1.1 et 5 (plan 48), sur TCP, TLS ou WebSocket.
//!
//! Codec maison : `rumqttc` apporte sa propre connexion, le TLS et le proxy du
//! moteur auraient été doublés.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use uf_model::CoreError;

use super::frame::{self, Message};
use super::ws::unsupported;
use super::{
    Adapter, Command, Data, Direction, Ended, Event, Failure, Handshake, Link, Options, OutMessage,
    PublishProperties, RealtimeEngine, Running, Session, Update,
};
use crate::http::{Header, ResolvedRequest};
use crate::net::{self, Stream};

const CONNECT: u8 = 0x10;
const CONNACK: u8 = 0x20;
const PUBLISH: u8 = 0x30;
const PUBACK: u8 = 0x40;
const PUBREC: u8 = 0x50;
const PUBREL: u8 = 0x62;
const PUBCOMP: u8 = 0x70;
const SUBSCRIBE: u8 = 0x82;
const SUBACK: u8 = 0x90;
const UNSUBSCRIBE: u8 = 0xa2;
const UNSUBACK: u8 = 0xb0;
const PINGREQ: u8 = 0xc0;
const PINGRESP: u8 = 0xd0;
const DISCONNECT: u8 = 0xe0;

/// Attente de la réponse du broker à la connexion.
const CONNACK_TIMEOUT: Duration = Duration::from_secs(30);
/// Session gardée par le broker (MQTT 5) si `cleanSession` est faux : une heure.
const SESSION_EXPIRY: u32 = 3600;

/// Message publié par le broker si la connexion est coupée.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Will {
    pub topic: String,
    pub payload: Vec<u8>,
    pub qos: u8,
    pub retain: bool,
}

/// Connexion à ouvrir ; l'URL de `request` est en `http` ou `https`.
#[derive(Debug, Clone)]
pub struct MqttConnection {
    pub request: ResolvedRequest,
    pub websocket: bool,
    /// MQTT 5, sinon 3.1.1.
    pub v5: bool,
    pub client_id: String,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Secondes ; 0 : pas de ping.
    pub keep_alive: u16,
    pub clean: bool,
    pub will: Option<Will>,
    /// Abonnements : filtre et QoS.
    pub subscriptions: Vec<(String, u8)>,
    pub max_message: usize,
}

impl RealtimeEngine {
    pub fn open_mqtt(
        &self,
        connection: MqttConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        let client = Client {
            connection,
            inflight: BTreeMap::new(),
            held: BTreeSet::new(),
            next: 0,
        };
        self.open(Box::new(client), options, sink)
    }
}

/// Vrai si `topic` est couvert par le filtre `filter` (`+`, `#`).
pub fn topic_matches(filter: &str, topic: &str) -> bool {
    // Un joker en tête ne couvre pas les topics internes du broker.
    if topic.starts_with('$') && filter.starts_with(['+', '#']) {
        return false;
    }
    let mut levels = topic.split('/');
    for wanted in filter.split('/') {
        if wanted == "#" {
            return true;
        }
        match levels.next() {
            Some(level) if wanted == "+" || wanted == level => {}
            _ => return false,
        }
    }
    levels.next().is_none()
}

fn broken(message: impl std::fmt::Display) -> CoreError {
    CoreError::new("realtime-protocol").arg("message", format!("MQTT : {message}"))
}

fn lost(error: impl std::fmt::Display) -> CoreError {
    CoreError::new("realtime-lost").arg("message", error.to_string())
}

/// Nom d'un code de retour, tel que la norme l'écrit.
fn reason(v5: bool, code: u8) -> &'static str {
    match (v5, code) {
        (_, 0) => "Success",
        (false, 1) => "Unacceptable protocol version",
        (false, 2) => "Identifier rejected",
        (false, 3) => "Server unavailable",
        (false, 4) => "Bad user name or password",
        (false, 5) => "Not authorized",
        (true, 0x04) => "Disconnect with Will Message",
        (true, 0x10) => "No matching subscribers",
        (true, 0x11) => "No subscription existed",
        (_, 0x80) => "Unspecified error",
        (_, 0x81) => "Malformed Packet",
        (_, 0x82) => "Protocol Error",
        (_, 0x83) => "Implementation specific error",
        (_, 0x84) => "Unsupported Protocol Version",
        (_, 0x85) => "Client Identifier not valid",
        (_, 0x86) => "Bad User Name or Password",
        (_, 0x87) => "Not authorized",
        (_, 0x88) => "Server unavailable",
        (_, 0x89) => "Server busy",
        (_, 0x8a) => "Banned",
        (_, 0x8b) => "Server shutting down",
        (_, 0x8c) => "Bad authentication method",
        (_, 0x8d) => "Keep Alive timeout",
        (_, 0x8e) => "Session taken over",
        (_, 0x8f) => "Topic Filter invalid",
        (_, 0x90) => "Topic Name invalid",
        (_, 0x91) => "Packet Identifier in use",
        (_, 0x92) => "Packet Identifier not found",
        (_, 0x93) => "Receive Maximum exceeded",
        (_, 0x94) => "Topic Alias invalid",
        (_, 0x95) => "Packet too large",
        (_, 0x96) => "Message rate too high",
        (_, 0x97) => "Quota exceeded",
        (_, 0x98) => "Administrative action",
        (_, 0x99) => "Payload format invalid",
        (_, 0x9a) => "Retain not supported",
        (_, 0x9b) => "QoS not supported",
        (_, 0x9c) => "Use another server",
        (_, 0x9d) => "Server moved",
        (_, 0x9e) => "Shared Subscriptions not supported",
        (_, 0x9f) => "Connection rate exceeded",
        (_, 0xa0) => "Maximum connect time",
        (_, 0xa1) => "Subscription Identifiers not supported",
        (_, 0xa2) => "Wildcard Subscriptions not supported",
        _ => "Unknown",
    }
}

// ---------------------------------------------------------------- écriture

fn put_varint(out: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = (value % 128) as u8;
        value /= 128;
        if value == 0 {
            return out.push(byte);
        }
        out.push(byte | 0x80);
    }
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), CoreError> {
    let length = u16::try_from(bytes.len())
        .map_err(|_| CoreError::new("realtime-too-large").arg("limit", u16::MAX))?;
    out.extend(length.to_be_bytes());
    out.extend(bytes);
    Ok(())
}

fn packet(kind: u8, body: &[u8]) -> Result<Vec<u8>, CoreError> {
    if body.len() > 268_435_455 {
        return Err(CoreError::new("realtime-too-large").arg("limit", 268_435_455));
    }
    let mut out = Vec::with_capacity(body.len() + 5);
    out.push(kind);
    put_varint(&mut out, body.len());
    out.extend(body);
    Ok(out)
}

fn put_properties(out: &mut Vec<u8>, properties: &[u8]) {
    put_varint(out, properties.len());
    out.extend(properties);
}

fn publish_properties(properties: &PublishProperties) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::new();
    if let Some(seconds) = properties.message_expiry {
        out.push(0x02);
        out.extend(seconds.to_be_bytes());
    }
    for (id, value) in [
        (0x03, &properties.content_type),
        (0x08, &properties.response_topic),
        (0x09, &properties.correlation_data),
    ] {
        if let Some(value) = value {
            out.push(id);
            put_bytes(&mut out, value.as_bytes())?;
        }
    }
    for (name, value) in &properties.user {
        out.push(0x26);
        put_bytes(&mut out, name.as_bytes())?;
        put_bytes(&mut out, value.as_bytes())?;
    }
    Ok(out)
}

/// Accusé (`PUBACK`, `PUBREC`, `PUBREL`, `PUBCOMP`) d'un message.
fn answer(kind: u8, id: u16) -> Vec<u8> {
    let [high, low] = id.to_be_bytes();
    vec![kind, 2, high, low]
}

// ---------------------------------------------------------------- lecture

/// Paquet reçu : premier octet et contenu.
struct Packet {
    first: u8,
    body: Vec<u8>,
}

/// Lecture d'un contenu, sans jamais dépasser sa fin.
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], CoreError> {
        if self.0.len() < count {
            return Err(broken("paquet tronqué"));
        }
        let (head, tail) = self.0.split_at(count);
        self.0 = tail;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, CoreError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, CoreError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, CoreError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn bytes(&mut self) -> Result<&'a [u8], CoreError> {
        let length = self.u16()?;
        self.take(length.into())
    }

    fn text(&mut self) -> Result<String, CoreError> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| broken("UTF-8"))
    }

    fn varint(&mut self) -> Result<usize, CoreError> {
        let mut value = 0;
        for shift in [0, 7, 14, 21] {
            let byte = self.u8()?;
            value |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(broken("longueur"))
    }

    /// Propriétés MQTT 5, sous leur nom ; `user` garde l'ordre et les doublons.
    fn properties(&mut self) -> Result<Map<String, Value>, CoreError> {
        let length = self.varint()?;
        let mut inner = Cursor(self.take(length)?);
        let mut out = Map::new();
        let mut user = Vec::new();
        while !inner.0.is_empty() {
            let (name, value) = match inner.varint()? {
                0x01 => ("payloadFormat", json!(inner.u8()?)),
                0x02 => ("messageExpirySecs", json!(inner.u32()?)),
                0x03 => ("contentType", json!(inner.text()?)),
                0x08 => ("responseTopic", json!(inner.text()?)),
                0x09 => (
                    "correlationData",
                    json!(String::from_utf8_lossy(inner.bytes()?)),
                ),
                0x0b => ("subscriptionId", json!(inner.varint()?)),
                0x11 => ("sessionExpirySecs", json!(inner.u32()?)),
                0x12 => ("clientId", json!(inner.text()?)),
                0x13 => ("keepAliveSecs", json!(inner.u16()?)),
                0x15 => ("authMethod", json!(inner.text()?)),
                0x16 => ("authData", json!(String::from_utf8_lossy(inner.bytes()?))),
                0x1a => ("responseInformation", json!(inner.text()?)),
                0x1c => ("serverReference", json!(inner.text()?)),
                0x1f => ("reason", json!(inner.text()?)),
                0x21 => ("receiveMaximum", json!(inner.u16()?)),
                0x22 => ("topicAliasMaximum", json!(inner.u16()?)),
                0x23 => ("topicAlias", json!(inner.u16()?)),
                0x24 => ("maximumQos", json!(inner.u8()?)),
                0x25 => ("retainAvailable", json!(inner.u8()? == 1)),
                0x26 => {
                    user.push(json!({ "name": inner.text()?, "value": inner.text()? }));
                    continue;
                }
                0x27 => ("maximumPacketSize", json!(inner.u32()?)),
                0x28 => ("wildcardAvailable", json!(inner.u8()? == 1)),
                0x29 => ("subscriptionIdAvailable", json!(inner.u8()? == 1)),
                0x2a => ("sharedAvailable", json!(inner.u8()? == 1)),
                other => return Err(broken(format!("propriété {other:#x}"))),
            };
            out.insert(name.to_owned(), value);
        }
        if !user.is_empty() {
            out.insert("user".to_owned(), Value::Array(user));
        }
        Ok(out)
    }
}

/// Retire un paquet entier du tampon ; `None` s'il est incomplet.
fn next_packet(buffer: &mut Vec<u8>, max: usize) -> Result<Option<Packet>, CoreError> {
    let Some(&first) = buffer.first() else {
        return Ok(None);
    };
    let mut length = 0;
    let mut end = None;
    for (at, byte) in buffer.iter().skip(1).take(4).enumerate() {
        length |= usize::from(byte & 0x7f) << (7 * at);
        if byte & 0x80 == 0 {
            end = Some(at + 2);
            break;
        }
    }
    let Some(start) = end else {
        return if buffer.len() >= 5 {
            Err(broken("longueur"))
        } else {
            Ok(None)
        };
    };
    if length > max {
        return Err(CoreError::new("realtime-too-large").arg("limit", max));
    }
    if buffer.len() < start + length {
        return Ok(None);
    }
    let body = buffer[start..start + length].to_vec();
    buffer.drain(..start + length);
    Ok(Some(Packet { first, body }))
}

// ---------------------------------------------------------------- transport

enum Wire {
    Tcp(ReadHalf<Box<dyn Stream>>, WriteHalf<Box<dyn Stream>>),
    Socket(Box<frame::Reader>, Box<frame::Writer>),
}

struct Channel {
    wire: Wire,
    buffer: Vec<u8>,
    max: usize,
}

impl Channel {
    /// Paquet suivant ; peut être abandonné et rappelé sans rien perdre.
    async fn next(&mut self) -> Result<Packet, CoreError> {
        loop {
            if let Some(packet) = next_packet(&mut self.buffer, self.max)? {
                return Ok(packet);
            }
            match &mut self.wire {
                Wire::Tcp(read, _) => {
                    if read.read_buf(&mut self.buffer).await.map_err(lost)? == 0 {
                        return Err(lost("EOF"));
                    }
                }
                Wire::Socket(reader, writer) => match reader.next().await?.message {
                    // Un paquet peut être réparti sur plusieurs messages.
                    Message::Binary(bytes) => self.buffer.extend(bytes),
                    Message::Text(_) => return Err(broken("message texte")),
                    Message::Ping(data) => {
                        writer.pong(&data).await?;
                    }
                    Message::Pong(_) => {}
                    Message::Close(code, reason) => return Err(lost(format!("{code} {reason}"))),
                },
            }
        }
    }

    async fn send(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        match &mut self.wire {
            Wire::Tcp(_, write) => {
                write.write_all(bytes).await.map_err(lost)?;
                write.flush().await.map_err(lost)
            }
            Wire::Socket(_, writer) => writer.send(true, bytes).await.map(|_| ()),
        }
    }
}

// ---------------------------------------------------------------- client

/// Demande dont l'accusé est attendu.
struct Waiting {
    seq: u32,
    sent: Instant,
    /// Publication à renvoyer si la session reprend ; `None` pour un abonnement.
    publish: Option<Vec<u8>>,
    /// QoS 2 : `PUBREC` reçu, il ne reste que `PUBREL` à confirmer.
    released: bool,
}

struct Client {
    connection: MqttConnection,
    inflight: BTreeMap<u16, Waiting>,
    /// Messages QoS 2 déjà montrés, pas encore libérés par le broker.
    held: BTreeSet<u16>,
    next: u16,
}

/// Réponse du broker à la connexion.
struct Accepted {
    present: bool,
    keep_alive: u16,
    receive_maximum: usize,
}

impl Adapter for Client {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

impl Client {
    fn identifier(&mut self) -> Result<u16, CoreError> {
        for _ in 0..u16::MAX {
            self.next = self.next.checked_add(1).unwrap_or(1);
            if !self.inflight.contains_key(&self.next) {
                return Ok(self.next);
            }
        }
        Err(CoreError::new("mqtt-inflight"))
    }

    fn connect_packet(&self) -> Result<Vec<u8>, CoreError> {
        let c = &self.connection;
        let mut body = Vec::new();
        put_bytes(&mut body, b"MQTT")?;
        body.push(if c.v5 { 5 } else { 4 });
        // MQTT 3.1.1 n'accepte pas de mot de passe sans nom.
        let username = match (&c.username, &c.password) {
            (None, Some(_)) if !c.v5 => Some(String::new()),
            (username, _) => username.clone(),
        };
        let mut flags = u8::from(c.clean) << 1;
        if let Some(will) = &c.will {
            flags |= 0x04 | (will.qos << 3) | (u8::from(will.retain) << 5);
        }
        flags |= u8::from(c.password.is_some()) << 6;
        flags |= u8::from(username.is_some()) << 7;
        body.push(flags);
        body.extend(c.keep_alive.to_be_bytes());
        if c.v5 {
            let mut properties = Vec::new();
            if !c.clean {
                properties.push(0x11);
                properties.extend(SESSION_EXPIRY.to_be_bytes());
            }
            if let Ok(max @ 1..) = u32::try_from(c.max_message) {
                properties.push(0x27);
                properties.extend(max.to_be_bytes());
            }
            put_properties(&mut body, &properties);
        }
        put_bytes(&mut body, c.client_id.as_bytes())?;
        if let Some(will) = &c.will {
            if c.v5 {
                put_properties(&mut body, &[]);
            }
            put_bytes(&mut body, will.topic.as_bytes())?;
            put_bytes(&mut body, &will.payload)?;
        }
        if let Some(username) = &username {
            put_bytes(&mut body, username.as_bytes())?;
        }
        if let Some(password) = &c.password {
            put_bytes(&mut body, password.as_bytes())?;
        }
        packet(CONNECT, &body)
    }

    async fn dial(&self) -> Result<(Channel, Handshake), Failure> {
        let c = &self.connection;
        let (wire, handshake) = if c.websocket {
            let (reader, writer, handshake) =
                frame::connect(&c.request, &["mqtt".to_owned()], false, c.max_message)
                    .await
                    .map_err(|(error, handshake)| Failure {
                        retry: handshake.is_none(),
                        error,
                        handshake,
                    })?;
            (
                Wire::Socket(Box::new(reader), Box::new(writer)),
                Handshake {
                    request_headers: handshake.request_headers,
                    headers: handshake.headers,
                    timings: handshake.timings,
                    remote_ip: handshake.remote_ip,
                    ..Handshake::default()
                },
            )
        } else {
            let connected = net::connect(&c.request, &[]).await?;
            let (read, write) = tokio::io::split(connected.stream);
            (
                Wire::Tcp(read, write),
                Handshake {
                    timings: connected.timings,
                    remote_ip: connected.remote_ip,
                    ..Handshake::default()
                },
            )
        };
        let channel = Channel {
            wire,
            buffer: Vec::new(),
            max: c.max_message,
        };
        Ok((channel, handshake))
    }

    /// Ouvre la connexion et lit la réponse du broker.
    async fn enter(&self) -> Result<(Channel, Handshake, Accepted), Failure> {
        let c = &self.connection;
        let (mut channel, mut handshake) = self.dial().await?;
        let asked = Instant::now();
        channel.send(&self.connect_packet()?).await?;
        let reply = tokio::time::timeout(CONNACK_TIMEOUT, channel.next())
            .await
            .map_err(|_| CoreError::new("http-timeout"))??;
        if reply.first != CONNACK {
            return Err(broken("CONNACK").into());
        }
        let mut body = Cursor(&reply.body);
        let present = body.u8()? & 1 == 1;
        let code = body.u8()?;
        let properties = if c.v5 && !body.0.is_empty() {
            body.properties()?
        } else {
            Map::new()
        };
        handshake.url.clone_from(&c.request.url);
        handshake.status = code.into();
        handshake.reason = reason(c.v5, code).to_owned();
        handshake.protocol = Some(if c.v5 { "MQTT 5" } else { "MQTT 3.1.1" }.to_owned());
        let waited = asked.elapsed().as_secs_f64() * 1000.0;
        handshake.timings.starttransfer = handshake.timings.pretransfer + waited;
        handshake.timings.total = handshake.timings.starttransfer;
        handshake
            .headers
            .push(Header::new("sessionPresent", present.to_string()));
        for (name, value) in &properties {
            let text = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            handshake.headers.push(Header::new(name, text));
        }
        if code != 0 {
            let why = properties
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or(&handshake.reason)
                .to_owned();
            return Err(Failure {
                error: CoreError::new("mqtt-refused")
                    .arg("code", code)
                    .arg("reason", why),
                handshake: Some(Box::new(handshake)),
                // Seuls « indisponible » et « occupé » peuvent passer en insistant.
                retry: matches!((c.v5, code), (false, 3) | (true, 0x88 | 0x89)),
            });
        }
        let number = |name: &str| properties.get(name).and_then(Value::as_u64);
        let accepted = Accepted {
            present,
            keep_alive: number("keepAliveSecs").map_or(c.keep_alive, |secs| secs as u16),
            receive_maximum: number("receiveMaximum").map_or(u16::MAX.into(), |max| max as usize),
        };
        Ok((channel, handshake, accepted))
    }

    async fn subscribe(
        &mut self,
        channel: &mut Channel,
        link: &Link,
        topic: &str,
        qos: u8,
    ) -> Result<u32, CoreError> {
        let id = self.identifier()?;
        let mut body = id.to_be_bytes().to_vec();
        if self.connection.v5 {
            put_properties(&mut body, &[]);
        }
        put_bytes(&mut body, topic.as_bytes())?;
        body.push(qos);
        channel.send(&packet(SUBSCRIBE, &body)?).await?;
        let mut event = link.event(Direction::Sent, "subscribe", Data::Text(String::new()));
        event.name = Some(topic.to_owned());
        event.detail = Some(json!({ "qos": qos }).to_string());
        Ok(self.wait(link, id, event, None))
    }

    /// Note l'envoi et attend son accusé.
    fn wait(&mut self, link: &Link, id: u16, event: Event, publish: Option<Vec<u8>>) -> u32 {
        let seq = link.push(event);
        self.inflight.insert(
            id,
            Waiting {
                seq,
                sent: Instant::now(),
                publish,
                released: false,
            },
        );
        seq
    }

    /// Envoie un message de l'appelant ; rend son numéro.
    async fn send(
        &mut self,
        channel: &mut Channel,
        link: &Link,
        receive_maximum: usize,
        message: OutMessage,
    ) -> Result<u32, CoreError> {
        match message {
            OutMessage::Ping => {
                channel.send(&[PINGREQ, 0]).await?;
                Ok(link.push(link.event(Direction::Sent, "ping", Data::Text(String::new()))))
            }
            OutMessage::Subscribe { topic, qos } => {
                check_filter(&topic, qos)?;
                let seq = self.subscribe(channel, link, &topic, qos).await?;
                // Gardé pour les reconnexions.
                let list = &mut self.connection.subscriptions;
                list.retain(|(known, _)| *known != topic);
                list.push((topic, qos));
                Ok(seq)
            }
            OutMessage::Unsubscribe { topic } => {
                let id = self.identifier()?;
                let mut body = id.to_be_bytes().to_vec();
                if self.connection.v5 {
                    put_properties(&mut body, &[]);
                }
                put_bytes(&mut body, topic.as_bytes())?;
                channel.send(&packet(UNSUBSCRIBE, &body)?).await?;
                self.connection
                    .subscriptions
                    .retain(|(known, _)| *known != topic);
                let mut event =
                    link.event(Direction::Sent, "unsubscribe", Data::Text(String::new()));
                event.name = Some(topic);
                Ok(self.wait(link, id, event, None))
            }
            OutMessage::Publish {
                topic,
                payload,
                qos,
                retain,
                properties,
            } => {
                if topic.is_empty() || topic.contains(['+', '#', '\0']) {
                    return Err(CoreError::new("mqtt-topic-invalid").arg("topic", topic));
                }
                check_qos(qos)?;
                let publishing = self.inflight.values().filter(|w| w.publish.is_some());
                if qos > 0 && publishing.count() >= receive_maximum {
                    return Err(CoreError::new("mqtt-inflight"));
                }
                let mut body = Vec::with_capacity(payload.len() + topic.len() + 16);
                put_bytes(&mut body, topic.as_bytes())?;
                let id = if qos > 0 { self.identifier()? } else { 0 };
                if qos > 0 {
                    body.extend(id.to_be_bytes());
                }
                if self.connection.v5 {
                    put_properties(&mut body, &publish_properties(&properties)?);
                }
                body.extend(&payload);
                let bytes = packet(PUBLISH | (qos << 1) | u8::from(retain), &body)?;
                channel.send(&bytes).await?;
                let shown = if self.connection.v5 {
                    shown_properties(&properties)
                } else {
                    Map::new()
                };
                let mut event = message_event(link, Direction::Sent, topic, &payload);
                event.detail = Some(detail(qos, retain, false, shown));
                if qos == 0 {
                    return Ok(link.push(event));
                }
                Ok(self.wait(link, id, event, Some(bytes)))
            }
            _ => Err(unsupported()),
        }
    }

    /// Fin d'une demande : son accusé, avec le temps écoulé.
    fn settled(&mut self, link: &Link, id: u16, code: u8, why: Option<&str>) {
        let Some(waiting) = self.inflight.remove(&id) else {
            return;
        };
        let name = why.unwrap_or_else(|| reason(self.connection.v5, code));
        // Un abonnement accepté rend le QoS accordé.
        let failed = code >= 0x80;
        let text = if failed {
            name.to_owned()
        } else {
            String::new()
        };
        let mut event = link.event(
            Direction::Received,
            if failed { "error" } else { "ack" },
            Data::Text(text),
        );
        event.reply_to = Some(waiting.seq);
        event.latency_ms = Some(waiting.sent.elapsed().as_secs_f64() * 1000.0);
        event.detail = Some(json!({ "code": code }).to_string());
        link.push(event);
    }

    /// Traite un paquet reçu ; `Some` si le broker met fin à la connexion.
    async fn receive(
        &mut self,
        channel: &mut Channel,
        link: &Link,
        received: Packet,
    ) -> Result<Option<Ended>, CoreError> {
        let v5 = self.connection.v5;
        let mut body = Cursor(&received.body);
        // Suite facultative d'un accusé MQTT 5 : code et propriétés.
        let coded = |body: &mut Cursor<'_>| -> Result<(u8, Option<String>), CoreError> {
            if !v5 || body.0.is_empty() {
                return Ok((0, None));
            }
            let code = body.u8()?;
            let properties = if body.0.is_empty() {
                Map::new()
            } else {
                body.properties()?
            };
            let why = properties.get("reason").and_then(Value::as_str);
            Ok((code, why.map(str::to_owned)))
        };
        match received.first {
            first if first & 0xf0 == PUBLISH => {
                let (dup, qos, retain) = (first & 8 != 0, (first >> 1) & 3, first & 1 == 1);
                if qos > 2 {
                    return Err(broken("QoS 3"));
                }
                let topic = body.text()?;
                let id = if qos > 0 { body.u16()? } else { 0 };
                let properties = if v5 { body.properties()? } else { Map::new() };
                // QoS 2 : un renvoi n'est pas un nouveau message.
                if qos < 2 || self.held.insert(id) {
                    let mut event = message_event(link, Direction::Received, topic, body.0);
                    event.detail = Some(detail(qos, retain, dup, properties));
                    link.push(event);
                }
                match qos {
                    1 => channel.send(&answer(PUBACK, id)).await?,
                    2 => channel.send(&answer(PUBREC, id)).await?,
                    _ => {}
                }
            }
            PUBACK | PUBCOMP => {
                let id = body.u16()?;
                let (code, why) = coded(&mut body)?;
                self.settled(link, id, code, why.as_deref());
            }
            PUBREC => {
                let id = body.u16()?;
                let (code, why) = coded(&mut body)?;
                if code >= 0x80 {
                    self.settled(link, id, code, why.as_deref());
                } else {
                    if let Some(waiting) = self.inflight.get_mut(&id) {
                        waiting.released = true;
                    }
                    channel.send(&answer(PUBREL, id)).await?;
                }
            }
            PUBREL => {
                let id = body.u16()?;
                self.held.remove(&id);
                channel.send(&answer(PUBCOMP, id)).await?;
            }
            SUBACK | UNSUBACK => {
                let id = body.u16()?;
                let properties = if v5 { body.properties()? } else { Map::new() };
                let code = body.0.first().copied().unwrap_or(0);
                let why = properties.get("reason").and_then(Value::as_str);
                self.settled(link, id, code, why);
            }
            PINGRESP => {
                link.push(link.event(Direction::Received, "pong", Data::Text(String::new())));
            }
            DISCONNECT if v5 => {
                let (code, why) = coded(&mut body)?;
                let text = why.unwrap_or_else(|| reason(v5, code).to_owned());
                let mut event = link.event(Direction::Received, "close", Data::Text(text));
                event.detail = Some(json!({ "code": code }).to_string());
                link.push(event);
                return Ok(Some(Ended {
                    // Session reprise ailleurs : insister l'arracherait à l'autre client.
                    retry: code != 0 && code != 0x8e,
                    wait: None,
                }));
            }
            other => return Err(broken(format!("paquet {other:#x}"))),
        }
        Ok(None)
    }

    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        for (topic, qos) in &self.connection.subscriptions {
            check_filter(topic, *qos).map_err(fatal)?;
        }
        if let Some(will) = &self.connection.will {
            check_qos(will.qos).map_err(fatal)?;
            if will.topic.is_empty() || will.topic.contains(['+', '#']) {
                let error = CoreError::new("mqtt-topic-invalid").arg("topic", &*will.topic);
                return Err(fatal(error));
            }
        }
        let (mut channel, handshake, accepted) = self.enter().await?;
        link.opened(handshake);
        self.inflight.retain(|_, w| w.publish.is_some());
        if accepted.present {
            // La session reprend : ce qui n'a pas été confirmé repart.
            for (id, waiting) in &self.inflight {
                if waiting.released {
                    channel.send(&answer(PUBREL, *id)).await?;
                } else if let Some(bytes) = &waiting.publish {
                    let mut again = bytes.clone();
                    again[0] |= 8;
                    channel.send(&again).await?;
                }
            }
        } else {
            self.inflight.clear();
            self.held.clear();
        }
        for (topic, qos) in self.connection.subscriptions.clone() {
            self.subscribe(&mut channel, link, &topic, qos).await?;
        }
        let period = Duration::from_secs(accepted.keep_alive.max(1).into());
        let mut pings = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        pings.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // Rien reçu depuis le ping automatique précédent : la connexion est morte.
        let mut silent = false;
        loop {
            tokio::select! {
                received = channel.next() => {
                    silent = false;
                    if let Some(ended) = self.receive(&mut channel, link, received?).await? {
                        return Ok(ended);
                    }
                    link.breathe().await;
                }
                command = link.commands.recv() => match command {
                    None => return Ok(Ended::default()),
                    Some(Command::Close(code, text)) => {
                        // Fin normale : le broker oublie le last will. Tout autre code coupe
                        // la connexion sans prévenir, pour qu'il le publie.
                        let clean = matches!(code, 1000 | 1001);
                        if clean {
                            channel.send(&[DISCONNECT, 0]).await?;
                        }
                        let mut event = link.event(Direction::Sent, "close", Data::Text(text));
                        event.detail =
                            Some(json!({ "code": if clean { 0 } else { code } }).to_string());
                        link.push(event);
                        return Ok(Ended::default());
                    }
                    Some(Command::Send(message, reply)) => {
                        let sent = self
                            .send(&mut channel, link, accepted.receive_maximum, message)
                            .await;
                        let broken = sent.as_ref().err().filter(|e| e.code == "realtime-lost");
                        let broken = broken.cloned();
                        let _ = reply.send(sent);
                        if let Some(error) = broken {
                            return Err(error.into());
                        }
                    }
                },
                _ = pings.tick(), if accepted.keep_alive > 0 => {
                    if silent {
                        return Err(lost("keep alive").into());
                    }
                    silent = true;
                    channel.send(&[PINGREQ, 0]).await?;
                    link.push(link.event(Direction::Sent, "ping", Data::Text(String::new())));
                }
            }
        }
    }
}

/// Erreur du fichier : insister ne la corrigerait pas.
fn fatal(error: CoreError) -> Failure {
    Failure {
        error,
        handshake: None,
        retry: false,
    }
}

fn check_qos(qos: u8) -> Result<(), CoreError> {
    if qos > 2 {
        return Err(CoreError::new("mqtt-qos-invalid").arg("qos", qos));
    }
    Ok(())
}

/// `#` seulement en dernier niveau, `+` et `#` seuls dans leur niveau.
fn check_filter(filter: &str, qos: u8) -> Result<(), CoreError> {
    check_qos(qos)?;
    let count = filter.split('/').count();
    let valid = !filter.is_empty()
        && !filter.contains('\0')
        && filter.split('/').enumerate().all(|(at, level)| {
            (level == "#" && at + 1 == count) || level == "+" || !level.contains(['+', '#'])
        });
    if valid {
        Ok(())
    } else {
        Err(CoreError::new("mqtt-topic-invalid").arg("topic", filter))
    }
}

fn message_event(link: &Link, direction: Direction, topic: String, payload: &[u8]) -> Event {
    let mut event = match std::str::from_utf8(payload) {
        Ok(text) => link.event(direction, "text", Data::Text(text.to_owned())),
        Err(_) => link.event(direction, "binary", Data::Binary(payload)),
    };
    event.name = Some(topic);
    event
}

fn detail(qos: u8, retain: bool, dup: bool, properties: Map<String, Value>) -> String {
    let mut out = json!({ "qos": qos, "retain": retain });
    if dup {
        out["dup"] = true.into();
    }
    if !properties.is_empty() {
        out["properties"] = Value::Object(properties);
    }
    out.to_string()
}

/// Mêmes noms que ceux d'un message reçu.
fn shown_properties(properties: &PublishProperties) -> Map<String, Value> {
    let mut out = Map::new();
    for (name, value) in [
        ("contentType", &properties.content_type),
        ("responseTopic", &properties.response_topic),
        ("correlationData", &properties.correlation_data),
    ] {
        if let Some(value) = value {
            out.insert(name.to_owned(), json!(value));
        }
    }
    if let Some(seconds) = properties.message_expiry {
        out.insert("messageExpirySecs".to_owned(), json!(seconds));
    }
    if !properties.user.is_empty() {
        let user = properties.user.iter();
        out.insert(
            "user".to_owned(),
            user.map(|(name, value)| json!({ "name": name, "value": value }))
                .collect(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_cover_topics() {
        for (filter, topic, covered) in [
            ("a/b", "a/b", true),
            ("a/+", "a/b", true),
            ("a/+", "a/b/c", false),
            ("a/+/c", "a/b/c", true),
            ("a/#", "a/b/c", true),
            ("a/#", "a", true),
            ("#", "a/b", true),
            ("#", "$SYS/x", false),
            ("+/x", "$SYS/x", false),
            ("a", "a/b", false),
        ] {
            assert_eq!(topic_matches(filter, topic), covered, "{filter} {topic}");
        }
        for bad in ["", "a/#/b", "a+", "a/b#"] {
            assert!(check_filter(bad, 0).is_err(), "{bad}");
        }
        assert!(check_filter("a/+/#", 2).is_ok());
        assert!(check_filter("a", 3).is_err());
    }

    #[test]
    fn packets_split_anywhere_and_truncated_ones_fail() {
        let whole = packet(PUBLISH, &[7; 300]).unwrap();
        let mut buffer = Vec::new();
        for (at, byte) in whole.iter().enumerate() {
            buffer.push(*byte);
            let found = next_packet(&mut buffer, 1000).unwrap();
            assert_eq!(found.is_some(), at + 1 == whole.len());
        }
        assert!(buffer.is_empty());
        assert!(next_packet(&mut whole.clone(), 299).is_err());
        assert!(next_packet(&mut vec![0x30, 0xff, 0xff, 0xff, 0xff, 1], 10).is_err());
        assert!(Cursor(&[0, 5, b'a']).text().is_err());
        assert!(Cursor(&[2, 0x7f, 0]).properties().is_err());
    }
}
