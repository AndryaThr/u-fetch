//! STOMP 1.0 à 1.2 sur WebSocket (plan 42, lot P4) : Spring, RabbitMQ Web-STOMP.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use uf_model::CoreError;

use super::frame::{self, Message, Writer};
use super::ws::unsupported;
use super::{
    Adapter, Command, Data, Direction, Ended, Event, Failure, Link, Options, OutMessage,
    RealtimeEngine, Running, Session, Update,
};
use crate::http::ResolvedRequest;

const PROTOCOLS: [&str; 3] = ["v12.stomp", "v11.stomp", "v10.stomp"];
/// Attente de `CONNECTED`.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Messages dont l'accusé manuel reste possible.
const MAX_UNACKED: usize = 10_000;

type Headers = Vec<(String, String)>;

/// Abonnement à une destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StompSubscribe {
    pub destination: String,
    /// `auto`, `client` ou `client-individual`.
    pub ack: String,
    /// Accuse lui-même chaque message reçu.
    pub auto_ack: bool,
    pub headers: Headers,
}

/// Connexion à ouvrir ; l'URL de `request` est en `http` ou `https`.
#[derive(Debug, Clone)]
pub struct StompConnection {
    pub request: ResolvedRequest,
    pub subprotocols: Vec<String>,
    pub compression: bool,
    pub max_message: usize,
    pub host: String,
    pub login: Option<String>,
    pub passcode: Option<String>,
    pub headers: Headers,
    /// Battement proposé dans les deux sens ; zéro : aucun.
    pub heart_beat: Duration,
    pub subscriptions: Vec<StompSubscribe>,
}

impl RealtimeEngine {
    pub fn open_stomp(
        &self,
        connection: StompConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        self.open(Box::new(connection), options, sink)
    }
}

impl Adapter for StompConnection {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

fn invalid(what: &str) -> CoreError {
    CoreError::new("realtime-protocol").arg("message", format!("STOMP : {what}"))
}

/// Trame : commande, headers, contenu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    command: String,
    headers: Headers,
    body: Vec<u8>,
}

impl Frame {
    fn new(command: &str, headers: &[(&str, &str)]) -> Self {
        Self {
            command: command.to_owned(),
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: Vec::new(),
        }
    }

    /// Le premier header d'un nom l'emporte (STOMP 1.2).
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    }

    /// STOMP 1.0 et les trames de connexion n'ont pas d'échappement.
    fn escapes(command: &str, version: &str) -> bool {
        version != "1.0" && command != "CONNECT" && command != "CONNECTED"
    }

    fn render(&self, version: &str) -> Vec<u8> {
        let escape = Self::escapes(&self.command, version);
        let write = |text: &str| {
            if escape {
                let text = text.replace('\\', "\\\\").replace('\n', "\\n");
                let text = text.replace(':', "\\c");
                if version == "1.1" {
                    text
                } else {
                    text.replace('\r', "\\r")
                }
            } else {
                // Un saut de ligne ajouterait un header.
                text.replace(['\r', '\n'], " ")
            }
        };
        let mut out = format!("{}\n", self.command);
        for (name, value) in &self.headers {
            out.push_str(&format!("{}:{}\n", write(name), write(value)));
        }
        out.push('\n');
        let mut out = out.into_bytes();
        out.extend(&self.body);
        out.push(0);
        out
    }

    /// Retire la première trame de `buffer` ; `None` si elle n'est pas complète.
    fn take(buffer: &mut Vec<u8>, version: &str) -> Result<Option<Self>, CoreError> {
        // Entre deux trames, un saut de ligne est un battement.
        let blank = buffer
            .iter()
            .take_while(|byte| matches!(byte, b'\n' | b'\r'))
            .count();
        buffer.drain(..blank);
        let mut at = 0;
        let mut lines = Vec::new();
        loop {
            let Some(length) = buffer[at..].iter().position(|byte| *byte == b'\n') else {
                return Ok(None);
            };
            let line = &buffer[at..at + length];
            at += length + 1;
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.is_empty() && !lines.is_empty() {
                break;
            }
            lines.push(std::str::from_utf8(line).map_err(|_| invalid("UTF-8"))?);
        }
        let command = lines.first().copied().unwrap_or_default().to_owned();
        let escaped = Self::escapes(&command, version);
        let headers = lines[1..]
            .iter()
            .map(|line| {
                let (name, value) = line.split_once(':').ok_or_else(|| invalid("header"))?;
                if escaped {
                    Ok((unescape(name)?, unescape(value)?))
                } else {
                    Ok((name.to_owned(), value.to_owned()))
                }
            })
            .collect::<Result<Headers, CoreError>>()?;
        let mut frame = Self {
            command,
            headers,
            body: Vec::new(),
        };
        let length = match frame.header("content-length") {
            Some(length) => {
                let length: usize = length
                    .trim()
                    .parse()
                    .map_err(|_| invalid("content-length"))?;
                match buffer[at..].get(length) {
                    None => return Ok(None),
                    Some(0) => length,
                    Some(_) => return Err(invalid("content-length")),
                }
            }
            None => match buffer[at..].iter().position(|byte| *byte == 0) {
                None => return Ok(None),
                Some(length) => length,
            },
        };
        frame.body = buffer[at..at + length].to_vec();
        buffer.drain(..at + length + 1);
        Ok(Some(frame))
    }
}

fn unescape(text: &str) -> Result<String, CoreError> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('c') => ':',
                Some('\\') => '\\',
                _ => return Err(invalid("échappement")),
            },
            c => c,
        });
    }
    Ok(out)
}

/// Battements retenus : le plus lent des deux souhaits, nul si l'un n'en veut pas.
fn beats(ours: Duration, theirs: &str) -> (Option<Duration>, Option<Duration>) {
    let (sends, wants) = theirs.split_once(',').unwrap_or(("0", "0"));
    let agree = |other: &str| {
        let other = other.trim().parse().unwrap_or(0);
        (other > 0 && !ours.is_zero()).then(|| ours.max(Duration::from_millis(other)))
    };
    (agree(wants), agree(sends))
}

/// Ce qu'il faut pour accuser un message.
struct Unacked {
    ack: Option<String>,
    message: String,
    subscription: String,
}

/// Échanges d'une connexion ouverte.
struct Talk {
    writer: Writer,
    version: String,
    /// Destination et identifiant de chaque abonnement.
    active: Vec<(String, StompSubscribe)>,
    /// Reçus demandés : numéro du message et heure d'envoi.
    receipts: HashMap<String, (u32, Instant)>,
    unacked: HashMap<u32, Unacked>,
    next: u32,
}

fn detail(headers: &Headers) -> String {
    let headers: Vec<_> = headers
        .iter()
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect();
    json!({ "headers": headers }).to_string()
}

fn content(link: &Link, direction: Direction, body: &[u8]) -> Event {
    match std::str::from_utf8(body) {
        Ok(text) => link.event(direction, "text", Data::Text(text.to_owned())),
        Err(_) => link.event(direction, "binary", Data::Binary(body)),
    }
}

impl Talk {
    async fn say(&mut self, frame: &Frame) -> Result<(), CoreError> {
        let bytes = frame.render(&self.version);
        let binary = std::str::from_utf8(&bytes).is_err();
        self.writer.send(binary, &bytes).await?;
        Ok(())
    }

    /// Envoie `frame` avec une demande de reçu et la note au journal.
    async fn ask(
        &mut self,
        link: &Link,
        mut frame: Frame,
        mut event: Event,
    ) -> Result<u32, CoreError> {
        event.detail = Some(detail(&frame.headers));
        let receipt = if let Some(own) = frame.header("receipt") {
            own.to_owned()
        } else {
            self.next += 1;
            let id = format!("r-{}", self.next);
            frame.headers.push(("receipt".into(), id.clone()));
            id
        };
        let sent = Instant::now();
        self.say(&frame).await?;
        let seq = link.push(event);
        self.receipts.insert(receipt, (seq, sent));
        Ok(seq)
    }

    async fn subscribe(&mut self, link: &Link, wanted: StompSubscribe) -> Result<u32, CoreError> {
        self.next += 1;
        let id = format!("s-{}", self.next);
        let mut frame = Frame::new(
            "SUBSCRIBE",
            &[
                ("id", &id),
                ("destination", &wanted.destination),
                ("ack", &wanted.ack),
            ],
        );
        frame.headers.extend(wanted.headers.iter().cloned());
        let mut event = link.event(Direction::Sent, "subscribe", Data::Text(String::new()));
        event.name = Some(wanted.destination.clone());
        let seq = self.ask(link, frame, event).await?;
        self.active.push((id, wanted));
        Ok(seq)
    }

    async fn unsubscribe(&mut self, link: &Link, destination: &str) -> Result<u32, CoreError> {
        let at = self
            .active
            .iter()
            .position(|(_, known)| known.destination == destination)
            .ok_or_else(|| {
                CoreError::new("stomp-not-subscribed").arg("destination", destination)
            })?;
        let (id, _) = self.active.remove(at);
        let frame = Frame::new("UNSUBSCRIBE", &[("id", &id), ("destination", destination)]);
        let mut event = link.event(Direction::Sent, "unsubscribe", Data::Text(String::new()));
        event.name = Some(destination.to_owned());
        self.ask(link, frame, event).await
    }

    async fn acknowledge(&mut self, link: &Link, seq: u32, accept: bool) -> Result<u32, CoreError> {
        let message = self
            .unacked
            .remove(&seq)
            .ok_or_else(|| CoreError::new("stomp-ack-unknown").arg("message", seq))?;
        let command = if accept { "ACK" } else { "NACK" };
        // Chaque version désigne le message à sa façon.
        let frame = match (&*self.version, &message.ack) {
            ("1.2", Some(ack)) => Frame::new(command, &[("id", ack)]),
            _ => Frame::new(
                command,
                &[
                    ("message-id", &message.message),
                    ("subscription", &message.subscription),
                ],
            ),
        };
        self.say(&frame).await?;
        let kind = command.to_lowercase();
        let mut event = link.event(Direction::Sent, &kind, Data::Text(String::new()));
        event.reply_to = Some(seq);
        Ok(link.push(event))
    }

    async fn publish(
        &mut self,
        link: &Link,
        topic: String,
        payload: Vec<u8>,
        content_type: Option<String>,
        headers: Headers,
    ) -> Result<u32, CoreError> {
        let mut frame = Frame::new("SEND", &[("destination", &topic)]);
        if let Some(kind) = content_type {
            frame.headers.push(("content-type".into(), kind));
        }
        frame.headers.extend(headers);
        let mut event = content(link, Direction::Sent, &payload);
        event.name = Some(topic);
        frame
            .headers
            .push(("content-length".into(), payload.len().to_string()));
        frame.body = payload;
        self.ask(link, frame, event).await
    }
}

impl StompConnection {
    fn hello(&self) -> Frame {
        let beat = self.heart_beat.as_millis().to_string();
        let mut frame = Frame::new(
            "CONNECT",
            &[
                ("accept-version", "1.0,1.1,1.2"),
                ("host", &self.host),
                ("heart-beat", &format!("{beat},{beat}")),
            ],
        );
        for (name, value) in [("login", &self.login), ("passcode", &self.passcode)] {
            if let Some(value) = value {
                frame.headers.push((name.into(), value.clone()));
            }
        }
        frame.headers.extend(self.headers.iter().cloned());
        frame
    }

    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        let offered = if self.subprotocols.is_empty() {
            PROTOCOLS.map(str::to_owned).to_vec()
        } else {
            self.subprotocols.clone()
        };
        let (mut reader, writer, handshake) =
            frame::connect(&self.request, &offered, self.compression, self.max_message)
                .await
                .map_err(|(error, handshake)| Failure {
                    retry: handshake.is_none(),
                    error,
                    handshake,
                })?;
        let mut talk = Talk {
            writer,
            version: "1.0".into(),
            active: Vec::new(),
            receipts: HashMap::new(),
            unacked: HashMap::new(),
            next: 0,
        };
        talk.say(&self.hello()).await?;
        // Ouverte seulement quand le broker a accepté.
        let mut greeting = Some(Box::new(handshake));
        let deadline = tokio::time::Instant::now() + CONNECT_TIMEOUT;
        let mut buffer = Vec::new();
        let (mut sending, mut hearing) = (None, None);
        let mut heard = Instant::now();
        let mut beat = tokio::time::interval(Duration::from_secs(3600));
        let mut closing = false;
        loop {
            tokio::select! {
                received = reader.next() => {
                    heard = Instant::now();
                    match received?.message {
                        Message::Text(text) => buffer.extend(text.into_bytes()),
                        Message::Binary(bytes) => buffer.extend(bytes),
                        Message::Ping(payload) => {
                            talk.writer.pong(&payload).await?;
                        }
                        Message::Pong(_) => {}
                        Message::Close(code, reason) => {
                            if !closing {
                                let _ = talk.writer.close(code, "").await;
                            }
                            if greeting.is_some() {
                                return Err(Failure {
                                    error: CoreError::new("stomp-refused").arg("message", reason),
                                    handshake: greeting,
                                    retry: false,
                                });
                            }
                            let mut event =
                                link.event(Direction::Received, "close", Data::Text(reason));
                            event.detail = Some(json!({ "code": code }).to_string());
                            link.push(event);
                            return Ok(Ended { retry: !closing && code != 1000, wait: None });
                        }
                    }
                    if buffer.len() > self.max_message {
                        return Err(CoreError::new("realtime-too-large").into());
                    }
                    while let Some(frame) = Frame::take(&mut buffer, &talk.version)? {
                        match &*frame.command {
                            "CONNECTED" => {
                                let Some(mut handshake) = greeting.take() else { continue };
                                talk.version = frame.header("version").unwrap_or("1.0").to_owned();
                                handshake.protocol = Some(format!("STOMP {}", talk.version));
                                (sending, hearing) =
                                    beats(self.heart_beat, frame.header("heart-beat").unwrap_or("0,0"));
                                if let Some(period) = [sending, hearing].into_iter().flatten().min() {
                                    beat = tokio::time::interval_at(
                                        tokio::time::Instant::now() + period,
                                        period,
                                    );
                                }
                                link.opened(*handshake);
                                for wanted in self.subscriptions.clone() {
                                    talk.subscribe(link, wanted).await?;
                                }
                            }
                            "MESSAGE" => {
                                let known = frame.header("subscription").and_then(|id| {
                                    talk.active.iter().find(|(known, _)| known == id)
                                });
                                let (manual, auto_ack) = known.map_or((false, false), |(_, wanted)| {
                                    (wanted.ack != "auto", wanted.auto_ack)
                                });
                                let mut event = content(link, Direction::Received, &frame.body);
                                event.name = frame.header("destination").map(str::to_owned);
                                event.detail = Some(detail(&frame.headers));
                                let seq = link.push(event);
                                if manual {
                                    let own = |name| frame.header(name).unwrap_or_default().to_owned();
                                    if talk.unacked.len() >= MAX_UNACKED
                                        && let Some(oldest) = talk.unacked.keys().min().copied()
                                    {
                                        talk.unacked.remove(&oldest);
                                    }
                                    talk.unacked.insert(seq, Unacked {
                                        ack: frame.header("ack").map(str::to_owned),
                                        message: own("message-id"),
                                        subscription: own("subscription"),
                                    });
                                    if auto_ack {
                                        talk.acknowledge(link, seq, true).await?;
                                    }
                                }
                            }
                            "RECEIPT" => {
                                let asked = frame
                                    .header("receipt-id")
                                    .and_then(|id| talk.receipts.remove(id));
                                if let Some((seq, sent)) = asked {
                                    let mut event = link.event(
                                        Direction::Received,
                                        "ack",
                                        Data::Text(String::new()),
                                    );
                                    event.reply_to = Some(seq);
                                    event.latency_ms = Some(sent.elapsed().as_secs_f64() * 1000.0);
                                    link.push(event);
                                }
                            }
                            "ERROR" => {
                                let body = String::from_utf8_lossy(&frame.body);
                                let message = match (frame.header("message"), body.trim()) {
                                    (Some(message), "") => message.to_owned(),
                                    (Some(message), body) => format!("{message} : {body}"),
                                    (None, body) => body.to_owned(),
                                };
                                // Le broker ferme la connexion après une erreur.
                                return Err(Failure {
                                    error: CoreError::new("stomp-refused").arg("message", message),
                                    handshake: greeting,
                                    retry: false,
                                });
                            }
                            other => return Err(invalid(other).into()),
                        }
                    }
                    link.breathe().await;
                }
                command = link.commands.recv() => match command {
                    None => return Ok(Ended::default()),
                    Some(Command::Close(code, reason)) => {
                        closing = true;
                        let _ = talk.say(&Frame::new("DISCONNECT", &[])).await;
                        talk.writer.close(code, &reason).await?;
                        let mut event = link.event(Direction::Sent, "close", Data::Text(reason));
                        event.detail = Some(json!({ "code": code }).to_string());
                        link.push(event);
                    }
                    Some(Command::Send(message, reply)) => {
                        let sent = match message {
                            OutMessage::Publish { topic, payload, properties, .. } => {
                                talk.publish(
                                    link,
                                    topic,
                                    payload,
                                    properties.content_type,
                                    properties.user,
                                )
                                .await
                            }
                            OutMessage::StompSubscribe(wanted) => {
                                self.subscriptions.retain(|s| s.destination != wanted.destination);
                                self.subscriptions.push(wanted.clone());
                                talk.subscribe(link, wanted).await
                            }
                            OutMessage::Unsubscribe { topic } => {
                                self.subscriptions.retain(|s| s.destination != topic);
                                talk.unsubscribe(link, &topic).await
                            }
                            OutMessage::Acknowledge { seq, accept } => {
                                talk.acknowledge(link, seq, accept).await
                            }
                            OutMessage::Text(_) | OutMessage::Binary(_) => {
                                Err(CoreError::new("stomp-destination-missing"))
                            }
                            _ => Err(unsupported()),
                        };
                        // Une vraie coupure se voit à la lecture suivante.
                        let _ = reply.send(sent);
                    }
                },
                _ = beat.tick(), if greeting.is_none() => {
                    if sending.is_some() {
                        talk.writer.send(false, b"\n").await?;
                    }
                    // Une marge : le réseau et le broker ont leur propre retard.
                    if hearing.is_some_and(|period| heard.elapsed() > period * 3) {
                        link.system("error", CoreError::new("realtime-timeout").to_string());
                        return Ok(Ended { retry: true, wait: None });
                    }
                }
                () = tokio::time::sleep_until(deadline), if greeting.is_some() => {
                    return Err(Failure {
                        error: CoreError::new("realtime-timeout"),
                        handshake: greeting,
                        retry: false,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip_and_wait_for_their_end() {
        let mut frame = Frame::new(
            "SEND",
            &[("destination", "/q/a:b\nc\\"), ("content-length", "3")],
        );
        frame.body = vec![b'a', 0, b'b'];
        for version in ["1.1", "1.2"] {
            let bytes = frame.render(version);
            let mut buffer = b"\n\r\n".to_vec();
            for byte in &bytes[..bytes.len() - 1] {
                buffer.push(*byte);
                assert_eq!(Frame::take(&mut buffer, version).unwrap(), None);
            }
            buffer.extend(b"\0\nMESSAGE\n\nx\0");
            assert_eq!(Frame::take(&mut buffer, version).unwrap().unwrap(), frame);
            let next = Frame::take(&mut buffer, version).unwrap().unwrap();
            assert_eq!(
                (next.command.as_str(), next.body.as_slice()),
                ("MESSAGE", &b"x"[..])
            );
            assert_eq!(Frame::take(&mut buffer, version).unwrap(), None);
        }
        let hostile = Frame::new("CONNECT", &[("login", "a\npasscode:b")]);
        assert_eq!(hostile.render("1.0"), b"CONNECT\nlogin:a passcode:b\n\n\0");
        assert!(Frame::take(&mut b"SEND\nx\n\n\0".to_vec(), "1.2").is_err());
        assert!(Frame::take(&mut b"SEND\ncontent-length:1\n\nab\0".to_vec(), "1.2").is_err());
    }

    #[test]
    fn heart_beats_are_the_slowest_wish() {
        let ms = Duration::from_millis;
        assert_eq!(beats(ms(100), "0,500"), (Some(ms(500)), None));
        assert_eq!(beats(ms(100), "50,0"), (None, Some(ms(100))));
        assert_eq!(beats(ms(0), "50,50"), (None, None));
    }
}
