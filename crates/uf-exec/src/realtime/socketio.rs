//! Socket.IO (plan 44) : Engine.IO 3 et 4 en WebSocket ou en long-polling.
//!
//! Écrit ici plutôt que pris à `rust_socketio`, qui ne connaît pas Engine.IO 3.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use tokio::sync::oneshot;
use uf_model::CoreError;

use super::frame::{self, Message, Reader, Writer};
use super::{
    Adapter, Command, Data, Direction, Ended, Failure, Handshake, Link, Options, OutMessage,
    RealtimeEngine, Running, Session, Update, handshake_of,
};
use crate::http::{Header, HttpEngine, RequestBody, ResolvedRequest};

/// Argument binaire, dans un fichier comme dans le journal : `{ "$base64": "…" }`.
pub const BINARY_KEY: &str = "$base64";
/// Séparateur des paquets d'Engine.IO 4 en long-polling.
const SEPARATOR: char = '\u{1e}';
const MAX_ATTACHMENTS: usize = 1000;
const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    WebSocket,
    Polling,
}

/// Connexion à ouvrir ; `request.url` porte l'hôte et la query, sans le chemin
/// de Socket.IO.
#[derive(Debug, Clone)]
pub struct SioConnection {
    pub http: Arc<HttpEngine>,
    pub request: ResolvedRequest,
    /// 2, 3 ou 4.
    pub version: u32,
    pub path: String,
    pub namespace: String,
    pub transports: Vec<Transport>,
    /// Paquets en MessagePack (`socket.io-msgpack-parser`).
    pub msgpack: bool,
    pub auth: Option<Value>,
    /// Événements gardés ; vide : tous.
    pub listen: Vec<String>,
    pub compression: bool,
    pub max_message: usize,
}

impl RealtimeEngine {
    pub fn open_sio(
        &self,
        connection: SioConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        self.open(Box::new(connection), options, sink)
    }
}

fn invalid(what: &str) -> CoreError {
    CoreError::new("realtime-protocol").arg("message", format!("Socket.IO : {what}"))
}

/// Paquet d'Engine.IO.
#[derive(Debug, PartialEq)]
enum Packet {
    /// Type (`0` à `6`) et contenu.
    Text(char, String),
    Binary(Vec<u8>),
}

fn text_packet(text: &str) -> Result<Packet, CoreError> {
    let mut chars = text.chars();
    match chars.next() {
        Some('b') => STANDARD
            .decode(chars.as_str().trim_start_matches('4'))
            .map(Packet::Binary)
            .map_err(|_| invalid("base64")),
        Some(kind @ '0'..='6') => Ok(Packet::Text(kind, chars.as_str().to_owned())),
        _ => Err(invalid("paquet Engine.IO")),
    }
}

/// Paquets d'une réponse de long-polling.
fn payload(text: &str, eio3: bool) -> Result<Vec<Packet>, CoreError> {
    if !eio3 {
        return text
            .split(SEPARATOR)
            .filter(|packet| !packet.is_empty())
            .map(|packet| {
                // Ici `b` précède directement le base64, qui peut commencer par `4`.
                match packet.strip_prefix('b') {
                    Some(data) => STANDARD
                        .decode(data)
                        .map(Packet::Binary)
                        .map_err(|_| invalid("base64")),
                    None => text_packet(packet),
                }
            })
            .collect();
    }
    let mut rest = text;
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (length, tail) = rest.split_once(':').ok_or_else(|| invalid("longueur"))?;
        let mut left: usize = length.parse().map_err(|_| invalid("longueur"))?;
        // Longueur en unités UTF-16, comme `String.length` en JavaScript.
        let end = tail
            .char_indices()
            .find(|(_, c)| {
                let done = left == 0;
                left = left.saturating_sub(c.len_utf16());
                done
            })
            .map_or(tail.len(), |(at, _)| at);
        let packet = &tail[..end];
        out.push(match packet.strip_prefix("b4") {
            Some(data) => Packet::Binary(STANDARD.decode(data).map_err(|_| invalid("base64"))?),
            None => text_packet(packet)?,
        });
        rest = &tail[end..];
    }
    Ok(out)
}

fn encode_payload(packets: &[Packet], eio3: bool) -> String {
    let mut out = String::new();
    for packet in packets {
        let text = match packet {
            Packet::Text(kind, data) => format!("{kind}{data}"),
            Packet::Binary(data) if eio3 => format!("b4{}", STANDARD.encode(data)),
            Packet::Binary(data) => format!("b{}", STANDARD.encode(data)),
        };
        if eio3 {
            out.push_str(&format!("{}:", text.encode_utf16().count()));
        } else if !out.is_empty() {
            out.push(SEPARATOR);
        }
        out.push_str(&text);
    }
    out
}

/// Paquet de Socket.IO, porté par un message d'Engine.IO.
#[derive(Debug, Clone, PartialEq)]
struct Frame {
    kind: u8,
    attachments: usize,
    namespace: String,
    id: Option<u64>,
    data: Option<Value>,
}

const CONNECT: u8 = 0;
const DISCONNECT: u8 = 1;
const EVENT: u8 = 2;
const ACK: u8 = 3;
const ERROR: u8 = 4;
const BINARY_EVENT: u8 = 5;
const BINARY_ACK: u8 = 6;

impl Frame {
    fn parse(text: &str) -> Result<Self, CoreError> {
        let kind = match text.as_bytes().first() {
            Some(byte @ b'0'..=b'6') => byte - b'0',
            _ => return Err(invalid("type de paquet")),
        };
        let mut rest = &text[1..];
        let mut attachments = 0;
        if matches!(kind, BINARY_EVENT | BINARY_ACK) {
            let (count, tail) = rest
                .split_once('-')
                .ok_or_else(|| invalid("pièces jointes"))?;
            attachments = count.parse().map_err(|_| invalid("pièces jointes"))?;
            if attachments > MAX_ATTACHMENTS {
                return Err(invalid("pièces jointes"));
            }
            rest = tail;
        }
        let mut namespace = "/";
        if rest.starts_with('/') {
            (namespace, rest) = rest.split_once(',').unwrap_or((rest, ""));
        }
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let id = rest[..digits].parse().ok();
        let rest = &rest[digits..];
        Ok(Self {
            kind,
            attachments,
            namespace: namespace.split('?').next().unwrap_or(namespace).to_owned(),
            id,
            data: if rest.is_empty() {
                None
            } else {
                Some(serde_json::from_str(rest).map_err(|_| invalid("JSON"))?)
            },
        })
    }

    fn render(&self) -> String {
        let mut out = self.kind.to_string();
        if matches!(self.kind, BINARY_EVENT | BINARY_ACK) {
            out.push_str(&format!("{}-", self.attachments));
        }
        if self.namespace != "/" {
            out.push_str(&self.namespace);
            out.push(',');
        }
        if let Some(id) = self.id {
            out.push_str(&id.to_string());
        }
        if let Some(data) = &self.data {
            out.push_str(&data.to_string());
        }
        out
    }

    /// Paquet entier en MessagePack : `{ type, nsp, data, id }`, binaires compris.
    fn unpack(bytes: &[u8]) -> Result<Self, CoreError> {
        let mut rest = bytes;
        let value = rmpv::decode::read_value_with_max_depth(&mut rest, MAX_DEPTH)
            .map_err(|_| invalid("MessagePack"))?;
        let Value::Object(mut packet) = from_msgpack(value) else {
            return Err(invalid("MessagePack"));
        };
        Ok(Self {
            kind: packet
                .get("type")
                .and_then(Value::as_u64)
                .and_then(|kind| u8::try_from(kind).ok())
                .filter(|kind| *kind <= BINARY_ACK)
                .ok_or_else(|| invalid("type de paquet"))?,
            attachments: 0,
            namespace: packet
                .get("nsp")
                .and_then(Value::as_str)
                .unwrap_or("/")
                .to_owned(),
            id: packet.get("id").and_then(Value::as_u64),
            data: packet.remove("data").filter(|data| !data.is_null()),
        })
    }

    fn pack(&self) -> Result<Vec<u8>, CoreError> {
        let mut packet = vec![
            ("type".into(), self.kind.into()),
            ("nsp".into(), self.namespace.as_str().into()),
        ];
        if let Some(data) = &self.data {
            packet.push(("data".into(), to_msgpack(data)?));
        }
        if let Some(id) = self.id {
            packet.push(("id".into(), id.into()));
        }
        let mut out = Vec::new();
        rmpv::encode::write_value(&mut out, &rmpv::Value::Map(packet))
            .map_err(|_| invalid("MessagePack"))?;
        Ok(out)
    }

    /// Messages d'Engine.IO qui portent ce paquet.
    fn packets(mut self, msgpack: bool) -> Result<Vec<Packet>, CoreError> {
        if msgpack {
            return Ok(vec![Packet::Binary(self.pack()?)]);
        }
        let mut parts = Vec::new();
        if let Some(data) = &mut self.data {
            detach(data, &mut parts)?;
        }
        if self.kind == EVENT && !parts.is_empty() {
            self.kind = BINARY_EVENT;
            self.attachments = parts.len();
        }
        Ok(std::iter::once(Packet::Text('4', self.render()))
            .chain(parts.into_iter().map(Packet::Binary))
            .collect())
    }
}

/// Valeur MessagePack ; un binaire devient `{ "$base64": "…" }`.
fn from_msgpack(value: rmpv::Value) -> Value {
    use rmpv::Value as Pack;
    match value {
        Pack::Nil => Value::Null,
        Pack::Boolean(value) => value.into(),
        Pack::Integer(value) => value
            .as_u64()
            .map(Value::from)
            .or(value.as_i64().map(Value::from))
            .unwrap_or_default(),
        Pack::F32(value) => value.into(),
        Pack::F64(value) => value.into(),
        Pack::String(value) => String::from_utf8_lossy(value.as_bytes()).into(),
        Pack::Binary(bytes) => json!({ BINARY_KEY: STANDARD.encode(bytes) }),
        Pack::Array(items) => items.into_iter().map(from_msgpack).collect(),
        Pack::Map(pairs) => Value::Object(
            pairs
                .into_iter()
                .map(|(key, value)| {
                    let key = match from_msgpack(key) {
                        Value::String(key) => key,
                        other => other.to_string(),
                    };
                    (key, from_msgpack(value))
                })
                .collect(),
        ),
        // `undefined` de JavaScript.
        Pack::Ext(0, _) => Value::Null,
        Pack::Ext(kind, bytes) => json!({ "$ext": kind, BINARY_KEY: STANDARD.encode(bytes) }),
    }
}

fn to_msgpack(value: &Value) -> Result<rmpv::Value, CoreError> {
    use rmpv::Value as Pack;
    Ok(match value {
        Value::Null => Pack::Nil,
        Value::Bool(value) => Pack::Boolean(*value),
        Value::Number(number) => match (number.as_u64(), number.as_i64()) {
            (Some(value), _) => value.into(),
            (_, Some(value)) => value.into(),
            _ => Pack::F64(number.as_f64().unwrap_or_default()),
        },
        Value::String(text) => text.as_str().into(),
        Value::Array(items) => Pack::Array(items.iter().map(to_msgpack).collect::<Result<_, _>>()?),
        Value::Object(map) => match binary(map) {
            Some(bytes) => Pack::Binary(bytes?),
            None => Pack::Map(
                map.iter()
                    .map(|(key, value)| Ok((key.as_str().into(), to_msgpack(value)?)))
                    .collect::<Result<_, CoreError>>()?,
            ),
        },
    })
}

/// Octets d'un objet `{ "$base64": "…" }`.
fn binary(map: &serde_json::Map<String, Value>) -> Option<Result<Vec<u8>, CoreError>> {
    let text = map.get(BINARY_KEY).filter(|_| map.len() == 1)?;
    Some(
        text.as_str()
            .and_then(|text| STANDARD.decode(text.trim()).ok())
            .ok_or_else(|| CoreError::new("realtime-binary-invalid")),
    )
}

/// Sort les binaires de `value` et laisse un repère à leur place.
fn detach(value: &mut Value, out: &mut Vec<Vec<u8>>) -> Result<(), CoreError> {
    match value {
        Value::Object(map) => match binary(map) {
            Some(bytes) => {
                let bytes = bytes?;
                *value = json!({ "_placeholder": true, "num": out.len() });
                out.push(bytes);
                Ok(())
            }
            None => map.values_mut().try_for_each(|item| detach(item, out)),
        },
        Value::Array(items) => items.iter_mut().try_for_each(|item| detach(item, out)),
        _ => Ok(()),
    }
}

fn attach(value: &mut Value, parts: &[Vec<u8>]) {
    match value {
        Value::Object(map) if map.get("_placeholder") == Some(&Value::Bool(true)) => {
            let part = map
                .get("num")
                .and_then(Value::as_u64)
                .and_then(|at| parts.get(at as usize));
            if let Some(part) = part {
                *value = json!({ BINARY_KEY: STANDARD.encode(part) });
            }
        }
        Value::Object(map) => map.values_mut().for_each(|item| attach(item, parts)),
        Value::Array(items) => items.iter_mut().for_each(|item| attach(item, parts)),
        _ => {}
    }
}

type Polled = oneshot::Receiver<Result<Vec<Packet>, CoreError>>;

/// Transport ouvert.
enum Wire {
    Socket {
        reader: Box<Reader>,
        writer: Box<Writer>,
    },
    Polling {
        request: Box<ResolvedRequest>,
        /// Lecture en cours ; gardée d'un appel à l'autre.
        pending: Option<Polled>,
    },
}

struct Channel {
    wire: Wire,
    /// Paquets déjà reçus.
    ready: VecDeque<Packet>,
    http: Arc<HttpEngine>,
    eio3: bool,
}

impl Channel {
    /// Paquet suivant ; peut être abandonné et rappelé.
    async fn next(&mut self) -> Result<Packet, CoreError> {
        loop {
            if let Some(packet) = self.ready.pop_front() {
                return Ok(packet);
            }
            match &mut self.wire {
                Wire::Socket { reader, writer } => match reader.next().await?.message {
                    Message::Text(text) => return text_packet(&text),
                    Message::Binary(mut bytes) => {
                        // Engine.IO 3 met le type du paquet (4) devant le binaire.
                        if self.eio3 && bytes.first() == Some(&4) {
                            bytes.remove(0);
                        }
                        return Ok(Packet::Binary(bytes));
                    }
                    Message::Ping(data) => {
                        writer.pong(&data).await?;
                    }
                    Message::Pong(_) => {}
                    Message::Close(code, reason) => {
                        return Err(CoreError::new("realtime-lost")
                            .arg("message", format!("{code} {reason}")));
                    }
                },
                Wire::Polling { request, pending } => {
                    let poll = pending.get_or_insert_with(|| poll(&self.http, request, self.eio3));
                    let packets = poll.await;
                    *pending = None;
                    self.ready
                        .extend(packets.map_err(|_| CoreError::new("request-cancelled"))??);
                }
            }
        }
    }

    async fn send(&mut self, packets: Vec<Packet>) -> Result<(), CoreError> {
        match &mut self.wire {
            Wire::Socket { writer, .. } => {
                for packet in packets {
                    match packet {
                        Packet::Text(kind, data) => {
                            writer
                                .send(false, format!("{kind}{data}").as_bytes())
                                .await?;
                        }
                        Packet::Binary(mut data) => {
                            if self.eio3 {
                                data.insert(0, 4);
                            }
                            writer.send(true, &data).await?;
                        }
                    }
                }
                Ok(())
            }
            Wire::Polling { request, .. } => {
                let mut post = request.as_ref().clone();
                post.method = "POST".into();
                post.headers
                    .retain(|h| !h.name.eq_ignore_ascii_case("content-type"));
                post.headers
                    .push(Header::new("Content-Type", "text/plain;charset=UTF-8"));
                post.body = RequestBody::Bytes(encode_payload(&packets, self.eio3).into_bytes());
                let (meta, _) = super::fetch(&self.http, post).await?;
                if meta.status == 200 {
                    Ok(())
                } else {
                    Err(CoreError::new("realtime-refused").arg("status", meta.status))
                }
            }
        }
    }
}

/// Lance une lecture en long-polling ; elle survit à l'abandon de l'attente.
fn poll(http: &Arc<HttpEngine>, request: &ResolvedRequest, eio3: bool) -> Polled {
    let (tx, rx) = oneshot::channel();
    let (http, request) = (http.clone(), request.clone());
    tokio::spawn(async move {
        let mut tx = tx;
        let read = async {
            let (meta, body) = super::fetch(&http, request).await?;
            if meta.status != 200 {
                return Err(CoreError::new("realtime-refused").arg("status", meta.status));
            }
            payload(&String::from_utf8_lossy(&body), eio3)
        };
        let outcome = tokio::select! {
            outcome = read => outcome,
            // Session fermée : la requête en attente l'est aussi.
            () = tx.closed() => return,
        };
        let _ = tx.send(outcome);
    });
    rx
}

/// Réponse d'ouverture d'Engine.IO.
struct Opening {
    sid: String,
    ping: Duration,
    timeout: Duration,
    upgrade: bool,
}

fn opening(packet: Packet) -> Result<Opening, CoreError> {
    let Packet::Text('0', data) = packet else {
        return Err(invalid("ouverture"));
    };
    let data: Value = serde_json::from_str(&data).map_err(|_| invalid("ouverture"))?;
    let ms = |name: &str, fallback| {
        Duration::from_millis(data[name].as_u64().unwrap_or(fallback).clamp(1, 3_600_000))
    };
    Ok(Opening {
        sid: data["sid"].as_str().unwrap_or_default().to_owned(),
        ping: ms("pingInterval", 25_000),
        timeout: ms("pingTimeout", 20_000),
        upgrade: data["upgrades"]
            .as_array()
            .is_some_and(|list| list.iter().any(|item| item == "websocket")),
    })
}

/// Émission dont l'acquittement est attendu.
struct Waiting {
    seq: u32,
    sent: Instant,
    deadline: Instant,
}

impl Adapter for SioConnection {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

impl SioConnection {
    fn eio3(&self) -> bool {
        self.version <= 2
    }

    fn target(
        &self,
        transport: Transport,
        sid: Option<&str>,
    ) -> Result<ResolvedRequest, CoreError> {
        let mut request = self.request.clone();
        let mut url = url::Url::parse(&request.url)
            .map_err(|_| CoreError::new("url-invalid").arg("url", request.url.as_str()))?;
        url.set_path(&format!("{}/", self.path.trim_end_matches('/')));
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("EIO", if self.eio3() { "3" } else { "4" });
            query.append_pair(
                "transport",
                match transport {
                    Transport::WebSocket => "websocket",
                    Transport::Polling => "polling",
                },
            );
            if transport == Transport::Polling && self.eio3() {
                query.append_pair("b64", "1");
            }
            if let Some(sid) = sid {
                query.append_pair("sid", sid);
            }
        }
        request.url = url.into();
        request.method = "GET".into();
        request.body = RequestBody::None;
        if transport == Transport::Polling {
            // La lecture attend un message : la durée totale n'a pas de sens ici.
            request.settings.timeout_ms = None;
        }
        Ok(request)
    }

    async fn socket(&self, sid: Option<&str>) -> Result<(Channel, Handshake), Failure> {
        let request = self.target(Transport::WebSocket, sid)?;
        let (reader, writer, mut handshake) =
            frame::connect(&request, &[], self.compression, self.max_message)
                .await
                .map_err(|(error, handshake)| Failure {
                    retry: handshake.is_none(),
                    error,
                    handshake,
                })?;
        handshake.protocol = Some("websocket".into());
        let channel = Channel {
            wire: Wire::Socket {
                reader: Box::new(reader),
                writer: Box::new(writer),
            },
            ready: VecDeque::new(),
            http: self.http.clone(),
            eio3: self.eio3(),
        };
        Ok((channel, handshake))
    }

    async fn open(&self, transport: Transport) -> Result<(Channel, Opening, Handshake), Failure> {
        if transport == Transport::WebSocket {
            let (mut channel, handshake) = self.socket(None).await?;
            let opening = opening(channel.next().await?)?;
            return Ok((channel, opening, handshake));
        }
        let request = self.target(transport, None)?;
        let sent = request.headers.clone();
        let (meta, body) = super::fetch(&self.http, request).await?;
        let mut handshake = handshake_of(&meta, &sent, &body);
        if meta.status != 200 {
            return Err(Failure {
                error: CoreError::new("realtime-refused").arg("status", meta.status),
                handshake: Some(Box::new(handshake)),
                retry: false,
            });
        }
        handshake.protocol = Some("polling".into());
        handshake.body.clear();
        let mut packets = payload(&String::from_utf8_lossy(&body), self.eio3())?.into_iter();
        let opening = opening(packets.next().ok_or_else(|| invalid("ouverture"))?)?;
        let channel = Channel {
            wire: Wire::Polling {
                request: Box::new(self.target(transport, Some(&opening.sid))?),
                pending: None,
            },
            ready: packets.collect(),
            http: self.http.clone(),
            eio3: self.eio3(),
        };
        Ok((channel, opening, handshake))
    }

    /// Passe du long-polling au WebSocket sans perdre de paquet. Rend `None` si
    /// le serveur le refuse : le long-polling continue.
    async fn upgrade(&self, channel: &mut Channel, sid: &str) -> Option<Handshake> {
        let (mut socket, handshake) = self.socket(Some(sid)).await.ok()?;
        socket
            .send(vec![Packet::Text('2', "probe".into())])
            .await
            .ok()?;
        if socket.next().await.ok()? != Packet::Text('3', "probe".into()) {
            return None;
        }
        socket
            .send(vec![Packet::Text('5', String::new())])
            .await
            .ok()?;
        // Les paquets venus avec l'ouverture (le `40` du v2) passent d'abord.
        socket.ready = std::mem::take(&mut channel.ready);
        *channel = socket;
        Some(handshake)
    }

    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        let mut last = None;
        let mut opened = None;
        for &transport in &self.transports {
            match self.open(transport).await {
                Ok(done) => {
                    opened = Some(done);
                    break;
                }
                Err(failure) => {
                    let name = format!("{transport:?}").to_lowercase();
                    link.system("fallback", name);
                    last = Some(failure);
                }
            }
        }
        let Some((mut channel, opening, mut handshake)) = opened else {
            return Err(last.unwrap_or_else(|| invalid("transport").into()));
        };
        // Avant tout échange : aucune lecture n'est en cours, rien ne peut se perdre.
        if opening.upgrade
            && matches!(channel.wire, Wire::Polling { .. })
            && self.transports.contains(&Transport::WebSocket)
            && let Some(upgraded) = self.upgrade(&mut channel, &opening.sid).await
        {
            handshake = upgraded;
        }
        // Le v2 ouvre `/` de lui-même et n'attend de demande que pour un autre namespace.
        if !self.eio3() || self.namespace != "/" {
            let connect = Frame {
                kind: CONNECT,
                attachments: 0,
                namespace: self.namespace.clone(),
                id: None,
                data: self.auth.clone().filter(|_| !self.eio3()),
            };
            channel.send(connect.packets(self.msgpack)?).await?;
        }
        let mut handshake = Some(handshake);
        let mut partial: Option<(Frame, Vec<Vec<u8>>)> = None;
        let mut waiting: HashMap<u64, Waiting> = HashMap::new();
        let mut next_id = 0u64;
        // Engine.IO 3 : le client envoie les pings. Engine.IO 4 : le serveur.
        let mut pings =
            tokio::time::interval_at(tokio::time::Instant::now() + opening.ping, opening.ping);
        let silence = opening.ping + opening.timeout;
        let mut heard = tokio::time::Instant::now();
        let mut ticks = tokio::time::interval(Duration::from_millis(50));
        loop {
            tokio::select! {
                packet = channel.next() => {
                    let packet = match packet {
                        Ok(packet) => packet,
                        Err(error) => {
                            if handshake.is_some() {
                                return Err(error.into());
                            }
                            link.system("error", error.to_string());
                            return Ok(Ended { retry: true, wait: None });
                        }
                    };
                    heard = tokio::time::Instant::now();
                    let complete = match packet {
                        Packet::Text('2', data) => {
                            channel.send(vec![Packet::Text('3', data)]).await?;
                            None
                        }
                        Packet::Text('1', _) => {
                            link.system("close", String::new());
                            return Ok(Ended { retry: true, wait: None });
                        }
                        Packet::Text('4', data) => {
                            let frame = Frame::parse(&data)?;
                            if frame.attachments > 0 {
                                partial = Some((frame, Vec::new()));
                                None
                            } else {
                                Some((frame, Vec::new()))
                            }
                        }
                        Packet::Binary(bytes) if self.msgpack => {
                            Some((Frame::unpack(&bytes)?, Vec::new()))
                        }
                        Packet::Binary(bytes) => match partial.take() {
                            Some((frame, mut parts)) => {
                                parts.push(bytes);
                                if parts.len() == frame.attachments {
                                    Some((frame, parts))
                                } else {
                                    partial = Some((frame, parts));
                                    None
                                }
                            }
                            None => return Err(invalid("binaire inattendu").into()),
                        },
                        Packet::Text(..) => None,
                    };
                    let Some((mut frame, parts)) = complete else { continue };
                    if frame.namespace != self.namespace {
                        continue;
                    }
                    if let Some(data) = &mut frame.data {
                        attach(data, &parts);
                    }
                    match frame.kind {
                        CONNECT => {
                            if let Some(handshake) = handshake.take() {
                                link.opened(handshake);
                            }
                        }
                        DISCONNECT => {
                            link.push(link.event(
                                Direction::Received,
                                "close",
                                Data::Text(String::new()),
                            ));
                            return Ok(Ended::default());
                        }
                        ERROR => {
                            let detail = frame.data.unwrap_or_default();
                            let message = detail["message"]
                                .as_str()
                                .or(detail.as_str())
                                .map_or_else(|| detail.to_string(), str::to_owned);
                            return Err(Failure {
                                error: CoreError::new("sio-refused")
                                    .arg("namespace", self.namespace.as_str())
                                    .arg("message", message),
                                handshake: handshake.take().map(Box::new),
                                retry: false,
                            });
                        }
                        ACK | BINARY_ACK => {
                            let args = frame.data.unwrap_or_else(|| json!([]));
                            let mut event =
                                link.event(Direction::Received, "ack", Data::Text(args.to_string()));
                            if let Some(asked) = frame.id.and_then(|id| waiting.remove(&id)) {
                                event.reply_to = Some(asked.seq);
                                event.latency_ms = Some(asked.sent.elapsed().as_secs_f64() * 1000.0);
                            }
                            link.push(event);
                        }
                        EVENT | BINARY_EVENT => {
                            let Some(Value::Array(mut args)) = frame.data else {
                                return Err(invalid("événement").into());
                            };
                            if args.is_empty() {
                                continue;
                            }
                            let name = match args.remove(0) {
                                Value::String(name) => name,
                                other => other.to_string(),
                            };
                            if self.listen.is_empty() || self.listen.contains(&name) {
                                let mut event = link.event(
                                    Direction::Received,
                                    "event",
                                    Data::Text(Value::Array(args).to_string()),
                                );
                                event.name = Some(name);
                                link.push(event);
                            }
                            // Le serveur attend un accusé : on en rend un, vide.
                            if let Some(id) = frame.id {
                                let ack = Frame {
                                    kind: ACK,
                                    attachments: 0,
                                    namespace: self.namespace.clone(),
                                    id: Some(id),
                                    data: Some(json!([])),
                                };
                                channel.send(ack.packets(self.msgpack)?).await?;
                            }
                        }
                        _ => {}
                    }
                    link.breathe().await;
                }
                command = link.commands.recv() => match command {
                    None => return Ok(Ended::default()),
                    Some(Command::Close(..)) => {
                        let bye = Frame {
                            kind: DISCONNECT,
                            attachments: 0,
                            namespace: self.namespace.clone(),
                            id: None,
                            data: None,
                        };
                        let mut packets = bye.packets(self.msgpack)?;
                        packets.push(Packet::Text('1', String::new()));
                        let _ = channel.send(packets).await;
                        link.push(link.event(Direction::Sent, "close", Data::Text(String::new())));
                        return Ok(Ended::default());
                    }
                    Some(Command::Send(OutMessage::Emit { event, args, ack }, reply)) => {
                        let shown = Value::Array(args.clone()).to_string();
                        let data = std::iter::once(Value::String(event.clone())).chain(args).collect();
                        let id = ack.map(|_| {
                            next_id += 1;
                            next_id
                        });
                        let frame = Frame {
                            kind: EVENT,
                            attachments: 0,
                            namespace: self.namespace.clone(),
                            id,
                            data: Some(data),
                        };
                        let sent = Instant::now();
                        let packets = match frame.packets(self.msgpack) {
                            Ok(packets) => packets,
                            Err(error) => {
                                let _ = reply.send(Err(error));
                                continue;
                            }
                        };
                        match channel.send(packets).await {
                            Ok(()) => {
                                let mut line =
                                    link.event(Direction::Sent, "event", Data::Text(shown));
                                line.name = Some(event);
                                let seq = link.push(line);
                                if let (Some(id), Some(limit)) = (id, ack) {
                                    waiting.insert(id, Waiting { seq, sent, deadline: sent + limit });
                                }
                                let _ = reply.send(Ok(seq));
                            }
                            Err(error) => {
                                let _ = reply.send(Err(error.clone()));
                                return Err(error.into());
                            }
                        }
                    }
                    Some(Command::Send(_, reply)) => {
                        let _ = reply.send(Err(super::ws::unsupported()));
                    }
                },
                _ = pings.tick(), if self.eio3() => {
                    channel.send(vec![Packet::Text('2', String::new())]).await?;
                }
                _ = ticks.tick() => {
                    let now = Instant::now();
                    let late: Vec<u64> = waiting
                        .iter()
                        .filter(|(_, asked)| asked.deadline <= now)
                        .map(|(id, _)| *id)
                        .collect();
                    for id in late {
                        if let Some(asked) = waiting.remove(&id) {
                            let mut event =
                                link.event(Direction::System, "timeout", Data::Text(String::new()));
                            event.reply_to = Some(asked.seq);
                            link.push(event);
                        }
                    }
                    if heard.elapsed() > silence {
                        link.system("error", CoreError::new("realtime-timeout").to_string());
                        return Ok(Ended { retry: true, wait: None });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        for text in [
            "0",
            "0/game,{\"token\":\"x\"}",
            "2[\"a\",1]",
            "2/game,12[\"a\"]",
            "52-/game,3[\"a\",{\"_placeholder\":true,\"num\":0}]",
            "3/game,0[]",
        ] {
            assert_eq!(Frame::parse(text).unwrap().render(), text);
        }
        assert!(Frame::parse("9").is_err());
        assert!(Frame::parse("5[\"a\"]").is_err());
        assert!(Frame::parse("5999999999-[\"a\"]").is_err());
    }

    #[test]
    fn msgpack_frames_round_trip() {
        let frame = Frame {
            kind: EVENT,
            attachments: 0,
            namespace: "/game".into(),
            id: Some(7),
            data: Some(json!(["img", -1, 1.5, null, { "a": { BINARY_KEY: "AQI=" } }])),
        };
        assert_eq!(Frame::unpack(&frame.pack().unwrap()).unwrap(), frame);
        assert!(Frame::unpack(&[0xc0]).is_err());
        assert!(Frame::unpack(&[0x80]).is_err());
        assert!(Frame::unpack(&[0x91; 1000]).is_err());
    }

    #[test]
    fn payloads_round_trip() {
        for eio3 in [true, false] {
            let packets = vec![
                Packet::Text('4', "2[\"é🎉\"]".into()),
                Packet::Binary(vec![0xe0, 1, 2]),
                Packet::Text('6', String::new()),
            ];
            let text = encode_payload(&packets, eio3);
            assert_eq!(payload(&text, eio3).unwrap(), packets);
        }
    }

    #[test]
    fn binary_arguments_are_detached_and_restored() {
        let original = json!(["img", { "data": { BINARY_KEY: "AQI=" } }]);
        let (mut value, mut parts) = (original.clone(), Vec::new());
        detach(&mut value, &mut parts).unwrap();
        assert_eq!(parts, [vec![1, 2]]);
        assert_eq!(value[1]["data"]["num"], 0);
        attach(&mut value, &parts);
        assert_eq!(value, original);
    }
}
