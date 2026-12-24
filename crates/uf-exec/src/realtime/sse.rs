//! Server-Sent Events (plan 43), au-dessus du moteur HTTP : tous ses réglages
//! (auth, proxy, TLS, cookies) s'appliquent.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::mpsc;
use uf_model::CoreError;

use super::{
    Adapter, Command, Data, Direction, Ended, Event, Failure, Handshake, Link, Options,
    RealtimeEngine, Running, Session, Update, handshake_of,
};
use crate::http::{ExecEvent, ExecId, Header, HttpEngine, ResolvedRequest, is_event_stream};

/// Octets en attente au-delà desquels la réception est suspendue.
const MAX_QUEUED: usize = 4 * 1024 * 1024;

/// Événement d'un flux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseEvent {
    Message {
        /// `message` si le serveur n'en donne pas.
        event: String,
        data: String,
        id: String,
    },
    Comment(String),
    Retry(u64),
}

/// Lecteur conforme à WHATWG, alimenté par morceaux.
#[derive(Debug, Default)]
pub struct SseParser {
    line: Vec<u8>,
    /// Le dernier octet lu était un CR : un LF qui suit ne compte pas.
    after_cr: bool,
    started: bool,
    event: String,
    data: Option<String>,
    id: String,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        let mut out = Vec::new();
        for &byte in chunk {
            let after_cr = std::mem::replace(&mut self.after_cr, byte == b'\r');
            match byte {
                b'\n' if after_cr => {}
                b'\r' | b'\n' => {
                    let line = std::mem::take(&mut self.line);
                    let line = match line.strip_prefix(b"\xEF\xBB\xBF") {
                        Some(rest) if !self.started => rest,
                        _ => &line,
                    };
                    self.started = true;
                    let line = String::from_utf8_lossy(line).into_owned();
                    self.field(&line, &mut out);
                }
                byte => self.line.push(byte),
            }
        }
        out
    }

    /// Dernier identifiant reçu, à renvoyer dans `Last-Event-ID`.
    pub fn last_id(&self) -> &str {
        &self.id
    }

    /// Octets gardés en attendant la fin d'une ligne ou d'un événement.
    pub(crate) fn held(&self) -> usize {
        self.line.len() + self.data.as_ref().map_or(0, String::len)
    }

    fn field(&mut self, line: &str, out: &mut Vec<SseEvent>) {
        if line.is_empty() {
            let event = std::mem::take(&mut self.event);
            if let Some(data) = self.data.take() {
                out.push(SseEvent::Message {
                    event: if event.is_empty() {
                        "message".into()
                    } else {
                        event
                    },
                    data,
                    id: self.id.clone(),
                });
            }
            return;
        }
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match name {
            "" => out.push(SseEvent::Comment(value.to_owned())),
            "event" => self.event = value.to_owned(),
            "data" => match &mut self.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.data = Some(value.to_owned()),
            },
            "id" if !value.contains('\0') => self.id = value.to_owned(),
            "retry" => out.extend(value.parse().ok().map(SseEvent::Retry)),
            _ => {}
        }
    }
}

/// Ligne de journal d'un message.
pub(crate) fn message(event: String, data: String, id: &str) -> Event {
    let mut line = Event::new(Direction::Received, "event", Data::Text(data));
    line.name = Some(event);
    line.detail = (!id.is_empty()).then(|| serde_json::json!({ "id": id }).to_string());
    line
}

/// Flux à ouvrir.
#[derive(Debug, Clone)]
pub struct SseConnection {
    pub http: Arc<HttpEngine>,
    pub request: ResolvedRequest,
    /// Événements gardés ; vide : tous.
    pub events: Vec<String>,
    pub last_event_id: String,
    pub comments: bool,
    pub max_message: usize,
}

impl RealtimeEngine {
    pub fn open_sse(
        &self,
        connection: SseConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        self.open(Box::new(connection), options, sink)
    }
}

/// Nouvelle d'une réponse lue au fil de l'eau.
pub(crate) enum Signal {
    Event(Box<ExecEvent>),
    Chunk(Vec<u8>),
}

/// Réponse HTTP reçue par morceaux ; abandonnée, elle est interrompue. La réception
/// est suspendue quand trop de morceaux attendent.
pub(crate) struct Incoming {
    http: Arc<HttpEngine>,
    id: ExecId,
    signals: mpsc::UnboundedReceiver<Signal>,
    queued: Arc<AtomicUsize>,
    /// Taille du dernier morceau remis, absorbé quand le suivant est demandé.
    taken: usize,
}

impl Incoming {
    pub fn open(http: Arc<HttpEngine>, request: ResolvedRequest) -> Self {
        let (tx, signals) = mpsc::unbounded_channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let (events, chunks, waiting) = (tx.clone(), tx, queued.clone());
        let id = http.stream(
            request,
            false,
            move |event| {
                let _ = events.send(Signal::Event(Box::new(event)));
            },
            move |chunk| {
                if waiting.load(Ordering::Acquire) > MAX_QUEUED {
                    // Le réveil passe par `resume` une fois la file absorbée ; si
                    // elle vient de l'être, personne ne réveillerait : on continue.
                    if waiting.fetch_or(PAUSED, Ordering::AcqRel) > MAX_QUEUED / 2 {
                        return false;
                    }
                    waiting.fetch_and(!PAUSED, Ordering::AcqRel);
                }
                waiting.fetch_add(chunk.len(), Ordering::AcqRel);
                let _ = chunks.send(Signal::Chunk(chunk.to_vec()));
                true
            },
        );
        Self {
            http,
            id,
            signals,
            queued,
            taken: 0,
        }
    }

    pub async fn next(&mut self) -> Option<Signal> {
        let taken = std::mem::take(&mut self.taken);
        if taken > 0 {
            let left = self.queued.fetch_sub(taken, Ordering::AcqRel) - taken;
            if left & PAUSED != 0 && (left & !PAUSED) < MAX_QUEUED / 2 {
                self.queued.fetch_and(!PAUSED, Ordering::AcqRel);
                self.http.resume(self.id);
            }
        }
        let signal = self.signals.recv().await;
        if let Some(Signal::Chunk(chunk)) = &signal {
            self.taken = chunk.len();
        }
        signal
    }

    /// Début du body d'une réponse finie qui n'était pas un flux.
    pub fn body(&self, limit: usize) -> Vec<u8> {
        self.http
            .store()
            .read(self.id, 0, limit as u64)
            .and_then(Result::ok)
            .unwrap_or_default()
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        self.http.cancel(self.id);
        self.http.store().remove(self.id);
    }
}

impl Adapter for SseConnection {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

impl SseConnection {
    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        let mut request = self.request.clone();
        // Un flux n'a pas de durée maximale, et se lit sans compression.
        request.settings.timeout_ms = None;
        request.settings.decompress = Some(false);
        let named = |header: &Header, name: &str| header.name.eq_ignore_ascii_case(name);
        request.headers.retain(|h| {
            !named(h, "accept-encoding")
                && (self.last_event_id.is_empty() || !named(h, "last-event-id"))
        });
        if !request.headers.iter().any(|h| named(h, "accept")) {
            request
                .headers
                .push(Header::new("Accept", "text/event-stream"));
        }
        if !self.last_event_id.is_empty() {
            request
                .headers
                .push(Header::new("Last-Event-ID", self.last_event_id.clone()));
        }
        let sent = request.headers.clone();
        let url = request.url.clone();
        let mut incoming = Incoming::open(self.http.clone(), request);
        let mut parser = SseParser {
            id: self.last_event_id.clone(),
            ..SseParser::default()
        };
        let mut wait = None;
        loop {
            let signal = tokio::select! {
                signal = incoming.next() => signal,
                command = link.commands.recv() => match command {
                    Some(Command::Send(_, reply)) => {
                        let _ = reply.send(Err(super::ws::unsupported()));
                        continue;
                    }
                    _ => return Ok(Ended::default()),
                },
            };
            match signal {
                None => return Ok(Ended::default()),
                Some(Signal::Chunk(chunk)) => {
                    for event in parser.push(&chunk) {
                        match event {
                            SseEvent::Retry(ms) => wait = Some(Duration::from_millis(ms)),
                            SseEvent::Comment(text) if self.comments => {
                                link.push(link.event(
                                    Direction::Received,
                                    "comment",
                                    Data::Text(text),
                                ));
                            }
                            SseEvent::Message { event, data, id }
                                if self.events.is_empty() || self.events.contains(&event) =>
                            {
                                link.push(message(event, data, &id));
                            }
                            _ => {}
                        }
                    }
                    self.last_event_id = parser.last_id().to_owned();
                    if parser.held() > self.max_message {
                        return Err(Failure {
                            error: CoreError::new("realtime-too-large")
                                .arg("limit", self.max_message),
                            handshake: None,
                            retry: false,
                        });
                    }
                    link.breathe().await;
                }
                Some(Signal::Event(event)) => match *event {
                    ExecEvent::Headers {
                        status, headers, ..
                    } if is_event_stream(status, &headers) => {
                        link.opened(Handshake {
                            url: url.clone(),
                            status,
                            request_headers: sent.clone(),
                            headers,
                            ..Handshake::default()
                        });
                    }
                    ExecEvent::Done { meta } => {
                        if link.opened {
                            // Le serveur a fini sa réponse : le flux est complet.
                            return Ok(Ended::default());
                        }
                        let body = incoming.body(256 * 1024);
                        let error = if (200..300).contains(&meta.status) {
                            CoreError::new("sse-not-a-stream")
                        } else {
                            CoreError::new("realtime-refused").arg("status", meta.status)
                        };
                        return Err(Failure {
                            error,
                            handshake: Some(Box::new(handshake_of(&meta, &sent, &body))),
                            retry: false,
                        });
                    }
                    ExecEvent::Failed { error } => {
                        if !link.opened {
                            return Err(error.into());
                        }
                        link.system("error", error.to_string());
                        return Ok(Ended { retry: true, wait });
                    }
                    ExecEvent::Cancelled => return Ok(Ended::default()),
                    _ => {}
                },
            }
        }
    }
}

/// Marque de réception suspendue, dans le compteur d'octets en attente.
const PAUSED: usize = 1 << (usize::BITS - 1);

#[cfg(test)]
mod tests {
    use super::*;

    fn message(event: &str, data: &str, id: &str) -> SseEvent {
        SseEvent::Message {
            event: event.into(),
            data: data.into(),
            id: id.into(),
        }
    }

    #[test]
    fn parses_every_line_ending_in_any_split() {
        let text = "\u{FEFF}: hé\nid: 1\ndata: a\ndata:b\n\nevent: x\r\ndata: c\r\n\r\n\
                    retry: 20\rdata\r\revent: vide\n\nretry: non\nid: 2\ndata: d\n\n";
        let expected = [
            SseEvent::Comment("hé".into()),
            message("message", "a\nb", "1"),
            message("x", "c", "1"),
            SseEvent::Retry(20),
            message("message", "", "1"),
            message("message", "d", "2"),
        ];
        for size in 1..text.len() {
            let mut parser = SseParser::default();
            let events: Vec<_> = text
                .as_bytes()
                .chunks(size)
                .flat_map(|chunk| parser.push(chunk))
                .collect();
            assert_eq!(events, expected, "morceaux de {size}");
            assert_eq!(parser.last_id(), "2");
        }
    }
}
