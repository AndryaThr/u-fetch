//! gRPC (plan 47) : tout appel est une session, unary compris. Le journal porte
//! les messages en JSON, puis une ligne `status` ; le schéma vient des `.proto`
//! ([`uf_proto`]) ou de la server reflection, sur la même connexion.

use std::collections::VecDeque;
use std::future::poll_fn;
use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use bytes::{Buf, Bytes, BytesMut};
use h2::client::{ResponseFuture, SendRequest};
use h2::{Reason, RecvStream, SendStream};
use http::{HeaderMap, HeaderName, HeaderValue};
use uf_model::CoreError;
use uf_proto::{
    Answer, Method, REFLECTION_SERVICES, Reflection, RpcStatus, Schema, code_name, http_status,
};

use super::{
    Adapter, Command, Data, Direction, Ended, Failure, Handshake, Link, Options, OutMessage,
    RealtimeEngine, Running, Session, Update,
};
use crate::http::{Header, ResolvedRequest, Timings};
use crate::net;

/// Octets reçus d'avance, par appel.
const WINDOW: u32 = 1024 * 1024;
/// Attente du statut après une fermeture demandée, puis annulation.
const CLOSE_WAIT: Duration = Duration::from_secs(2);
/// Octets gardés d'une réponse qui n'est pas du gRPC.
const REFUSAL_BODY: usize = 64 * 1024;
/// Attente d'une réponse de la server reflection.
const REFLECTION_TIMEOUT: Duration = Duration::from_secs(15);

/// Appel à ouvrir ; l'URL de `request` est `http(s)://hôte/paquet.Service/Methode`.
#[derive(Debug, Clone)]
pub struct GrpcConnection {
    pub request: ResolvedRequest,
    /// Absent : demandé au serveur.
    pub schema: Option<Arc<Schema>>,
    pub service: String,
    pub method: String,
    /// Message JSON d'un appel sans streaming client.
    pub message: String,
    /// Messages d'un streaming client, envoyés puis terminés ; vide : l'appel
    /// reste ouvert aux envois.
    pub messages: Vec<String>,
    pub deadline: Option<Duration>,
    pub max_message: usize,
}

impl RealtimeEngine {
    pub fn open_grpc(
        &self,
        connection: GrpcConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        self.open(Box::new(connection), options, sink)
    }

    /// Schéma complet du serveur de `request`. À n'appeler que hors du runtime.
    pub fn reflect(&self, request: &ResolvedRequest) -> Result<Schema, CoreError> {
        self.handle().block_on(async {
            let mut channel = Channel::open(request).await?;
            channel.reflect(request, None).await
        })
    }
}

impl Adapter for GrpcConnection {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

fn broken(error: impl std::fmt::Display) -> CoreError {
    CoreError::new("realtime-protocol").arg("message", error.to_string())
}

/// Connexion HTTP/2, fermée quand elle est abandonnée.
struct Channel {
    send: SendRequest<Bytes>,
    /// Schéma et hôte de l'URL.
    origin: String,
    timings: Timings,
    remote_ip: Option<String>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Call {
    outbox: Outbox,
    inbox: Inbox,
    headers: Vec<Header>,
}

impl Channel {
    async fn open(request: &ResolvedRequest) -> Result<Self, CoreError> {
        let url = url::Url::parse(&request.url)
            .map_err(|_| CoreError::new("url-invalid").arg("url", request.url.as_str()))?;
        // Une clé d'API dans l'URL ou un Digest n'existent pas en gRPC : le dire
        // plutôt que d'appeler sans eux.
        if request.digest.is_some() || url.query().is_some() {
            return Err(CoreError::new("realtime-auth-unsupported"));
        }
        let connected = net::connect(request, &[b"h2"]).await?;
        let (send, connection) = h2::client::Builder::new()
            .initial_window_size(WINDOW)
            .initial_connection_window_size(WINDOW * 2)
            .enable_push(false)
            .handshake::<_, Bytes>(connected.stream)
            .await
            .map_err(broken)?;
        let task = tokio::spawn(async move {
            let _ = connection.await;
        });
        Ok(Self {
            send,
            origin: url[..url::Position::BeforePath].to_owned(),
            timings: connected.timings,
            remote_ip: connected.remote_ip,
            task,
        })
    }

    async fn call(
        &mut self,
        request: &ResolvedRequest,
        path: &str,
        deadline: Option<Duration>,
        max: usize,
    ) -> Result<Call, CoreError> {
        let mut headers = vec![
            Header::new("content-type", "application/grpc"),
            Header::new("te", "trailers"),
            Header::new("grpc-accept-encoding", "identity,gzip"),
        ];
        if let Some(deadline) = deadline {
            // Huit chiffres au plus : en secondes au-delà d'un jour.
            let ms = deadline.as_millis();
            let value = if ms < 100_000_000 {
                format!("{ms}m")
            } else {
                format!("{}S", (ms / 1000).min(99_999_999))
            };
            headers.push(Header::new("grpc-timeout", value));
        }
        for header in &request.headers {
            let name = header.name.to_ascii_lowercase();
            // Ceux du transport ne sont pas des métadonnées.
            if matches!(
                &*name,
                "host"
                    | "content-type"
                    | "content-length"
                    | "te"
                    | "connection"
                    | "transfer-encoding"
                    | "accept-encoding"
                    | "grpc-accept-encoding"
                    | "grpc-timeout"
            ) {
                continue;
            }
            headers.push(Header::new(name, header.value.clone()));
        }
        let uri: http::Uri = format!("{}{path}", self.origin)
            .parse()
            .map_err(|_| CoreError::new("url-invalid").arg("url", request.url.as_str()))?;
        let mut outgoing = http::Request::new(());
        *outgoing.method_mut() = http::Method::POST;
        *outgoing.uri_mut() = uri;
        *outgoing.version_mut() = http::Version::HTTP_2;
        for header in &headers {
            let invalid =
                || CoreError::new("grpc-metadata-invalid").arg("name", header.name.as_str());
            outgoing.headers_mut().append(
                HeaderName::from_bytes(header.name.as_bytes()).map_err(|_| invalid())?,
                HeaderValue::from_str(&header.value).map_err(|_| invalid())?,
            );
        }
        poll_fn(|cx| self.send.poll_ready(cx))
            .await
            .map_err(broken)?;
        let (response, out) = self.send.send_request(outgoing, false).map_err(broken)?;
        Ok(Call {
            outbox: Outbox {
                out,
                queue: VecDeque::new(),
                ending: false,
                ended: false,
            },
            inbox: Inbox {
                response: Some(response),
                body: None,
                refusal: None,
                buffer: BytesMut::new(),
                gzip: false,
                max,
            },
            headers,
        })
    }

    /// Schéma d'un service, ou de tous.
    async fn reflect(
        &mut self,
        request: &ResolvedRequest,
        service: Option<&str>,
    ) -> Result<Schema, CoreError> {
        for name in REFLECTION_SERVICES {
            let call = self
                .call(
                    request,
                    &format!("/{name}/ServerReflectionInfo"),
                    None,
                    super::DEFAULT_MAX_MESSAGE,
                )
                .await?;
            let asked = tokio::time::timeout(REFLECTION_TIMEOUT, gather(call, service))
                .await
                .map_err(|_| CoreError::new("http-timeout"))??;
            if let Some(schema) = asked {
                return Ok(schema);
            }
        }
        Err(CoreError::new("grpc-reflection-unavailable"))
    }
}

/// Pose une question, rend la réponse ; `None` : service absent du serveur.
async fn question(call: &mut Call, bytes: &[u8]) -> Result<Option<Vec<u8>>, CoreError> {
    call.outbox.push(bytes);
    loop {
        tokio::select! {
            sent = call.outbox.pump(), if call.outbox.is_busy() => sent.map_err(broken)?,
            got = call.inbox.next() => match got {
                Got::Headers(_) => {}
                Got::Message { bytes, .. } => return Ok(Some(bytes)),
                Got::End { status, .. } if status.code == 12 => return Ok(None),
                Got::End { status, .. } => return Err(CoreError::new("grpc-reflection-failed")
                    .arg("message", format!("{} {}", code_name(status.code), status.message))),
                Got::Refused { status, .. } => return Err(CoreError::new("grpc-not-grpc")
                    .arg("status", status)),
                Got::Broken(error) => return Err(error),
            },
        }
    }
}

async fn gather(mut call: Call, service: Option<&str>) -> Result<Option<Schema>, CoreError> {
    let mut found = Reflection::default();
    let services = match service {
        Some(service) => vec![service.to_owned()],
        None => {
            let Some(bytes) = question(&mut call, &Reflection::list_services()).await? else {
                return Ok(None);
            };
            match found.read(&bytes)? {
                Answer::Services(list) => list
                    .into_iter()
                    .filter(|name| !REFLECTION_SERVICES.contains(&&**name))
                    .collect(),
                Answer::Files => Vec::new(),
            }
        }
    };
    let (mut known, mut failure) = (false, None);
    for name in &services {
        let Some(bytes) = question(&mut call, &Reflection::file_of(name)).await? else {
            return Ok(None);
        };
        // Un service listé mais non décrit ne cache pas les autres.
        match found.read(&bytes) {
            Ok(_) => known = true,
            Err(error) => failure = Some(error),
        }
    }
    if let Some(error) = failure.filter(|_| !known) {
        return Err(error);
    }
    loop {
        let missing = found.missing();
        if missing.is_empty() {
            return found.finish().map(Some);
        }
        for name in missing {
            let Some(bytes) = question(&mut call, &Reflection::file(&name)).await? else {
                return Ok(None);
            };
            found.read(&bytes)?;
        }
    }
}

/// Messages en partance. Ils partent pendant que la réception continue : un
/// serveur qui attend qu'on le lise ne bloque pas l'envoi.
struct Outbox {
    out: SendStream<Bytes>,
    queue: VecDeque<Bytes>,
    /// Plus rien à envoyer après la file.
    ending: bool,
    ended: bool,
}

impl Outbox {
    fn push(&mut self, message: &[u8]) {
        let mut frame = Vec::with_capacity(message.len() + 5);
        frame.push(0);
        frame.extend(
            u32::try_from(message.len())
                .unwrap_or(u32::MAX)
                .to_be_bytes(),
        );
        frame.extend(message);
        self.queue.push_back(frame.into());
    }

    fn is_busy(&self) -> bool {
        !self.queue.is_empty() || (self.ending && !self.ended)
    }

    /// Avance d'une étape ; peut être abandonné entre deux sans rien perdre.
    async fn pump(&mut self) -> Result<(), h2::Error> {
        let Some(front) = self.queue.front_mut() else {
            self.ended = true;
            return self.out.send_data(Bytes::new(), true);
        };
        self.out.reserve_capacity(front.len());
        let room = match poll_fn(|cx| self.out.poll_capacity(cx)).await {
            Some(room) => room?,
            // Le serveur a déjà fini : son statut arrive par la réception.
            None => {
                self.queue.clear();
                self.ending = true;
                self.ended = true;
                return Ok(());
            }
        };
        let part = front.split_to(room.min(front.len()));
        if front.is_empty() {
            self.queue.pop_front();
        }
        self.out.send_data(part, false)
    }
}

enum Got {
    /// Métadonnées du début de la réponse.
    Headers(HeaderMap),
    Message {
        bytes: Vec<u8>,
        /// Taille sur le fil.
        wire: usize,
    },
    End {
        status: RpcStatus,
        /// `grpc-status-details-bin`.
        details: Option<Vec<u8>>,
        trailers: HeaderMap,
    },
    /// Réponse qui n'est pas du gRPC (proxy, serveur web).
    Refused {
        status: u16,
        headers: HeaderMap,
        body: String,
    },
    /// Connexion perdue avant toute réponse : ce n'est pas un serveur HTTP/2, ou
    /// il est tombé.
    Broken(CoreError),
}

struct Inbox {
    response: Option<ResponseFuture>,
    body: Option<RecvStream>,
    /// Statut et headers d'une réponse qui n'est pas du gRPC, le temps de lire
    /// son contenu.
    refusal: Option<(u16, HeaderMap)>,
    buffer: BytesMut,
    gzip: bool,
    max: usize,
}

/// Statut d'un flux interrompu (table de la spécification).
fn interrupted(error: &h2::Error) -> Got {
    let code = match error.reason() {
        Some(Reason::REFUSED_STREAM) | None => 14,
        Some(Reason::CANCEL) => 1,
        Some(Reason::ENHANCE_YOUR_CALM) => 8,
        Some(Reason::INADEQUATE_SECURITY) => 7,
        Some(_) => 13,
    };
    local(code, error.to_string())
}

/// Fin décidée ici, sans trailers du serveur.
fn local(code: u32, message: String) -> Got {
    Got::End {
        status: RpcStatus::new(code, message),
        details: None,
        trailers: HeaderMap::new(),
    }
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Valeur d'une métadonnée `-bin` : base64, bourrage facultatif.
fn decode_bin(text: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(text.trim_end_matches('='))
        .ok()
}

fn end_of(trailers: HeaderMap) -> Got {
    // Sans `grpc-status`, la spécification impose UNKNOWN.
    let code = text(&trailers, "grpc-status").and_then(|code| code.parse().ok());
    let message = text(&trailers, "grpc-message").map(percent_decode);
    Got::End {
        status: RpcStatus::new(code.unwrap_or(2), message.unwrap_or_default()),
        details: text(&trailers, "grpc-status-details-bin").and_then(decode_bin),
        trailers,
    }
}

impl Inbox {
    /// Suite de la réponse ; peut être abandonné entre deux sans rien perdre.
    async fn next(&mut self) -> Got {
        if let Some(response) = &mut self.response {
            let response = match response.await {
                Ok(response) => response,
                Err(error) if error.is_reset() => return interrupted(&error),
                Err(error) => return Got::Broken(broken(error)),
            };
            self.response = None;
            let (parts, body) = response.into_parts();
            let grpc = text(&parts.headers, "content-type")
                .is_some_and(|kind| kind.starts_with("application/grpc"));
            if parts.status != http::StatusCode::OK || !grpc {
                self.refusal = Some((parts.status.as_u16(), parts.headers));
            } else if parts.headers.contains_key("grpc-status") {
                // Réponse faite des seuls trailers.
                return end_of(parts.headers);
            } else {
                self.gzip = text(&parts.headers, "grpc-encoding") == Some("gzip");
                self.body = Some(body);
                return Got::Headers(parts.headers);
            }
            self.body = Some(body);
        }
        let Some(body) = &mut self.body else {
            return local(2, String::new());
        };
        if self.refusal.is_some() {
            while self.buffer.len() < REFUSAL_BODY
                && let Some(Ok(chunk)) = body.data().await
            {
                let _ = body.flow_control().release_capacity(chunk.len());
                self.buffer.extend_from_slice(&chunk);
            }
            let (status, headers) = self.refusal.take().unwrap_or_default();
            return Got::Refused {
                status,
                headers,
                body: String::from_utf8_lossy(&self.buffer).into_owned(),
            };
        }
        loop {
            if self.buffer.len() >= 5 {
                let size = u32::from_be_bytes([
                    self.buffer[1],
                    self.buffer[2],
                    self.buffer[3],
                    self.buffer[4],
                ]) as usize;
                if size > self.max {
                    return local(8, format!("message: {size} > {}", self.max));
                }
                if self.buffer.len() >= size + 5 {
                    let compressed = self.buffer[0] == 1;
                    self.buffer.advance(5);
                    let bytes = self.buffer.split_to(size);
                    if !compressed {
                        return Got::Message {
                            bytes: bytes.to_vec(),
                            wire: size,
                        };
                    }
                    if !self.gzip {
                        return local(13, "grpc-encoding".into());
                    }
                    let mut out = Vec::new();
                    let limit = self.max as u64 + 1;
                    let read = flate2::read::GzDecoder::new(&bytes[..])
                        .take(limit)
                        .read_to_end(&mut out);
                    return match read {
                        Err(error) => local(13, error.to_string()),
                        Ok(_) if out.len() > self.max => {
                            local(8, format!("message > {}", self.max))
                        }
                        Ok(_) => Got::Message {
                            bytes: out,
                            wire: size,
                        },
                    };
                }
            }
            match body.data().await {
                Some(Ok(chunk)) => {
                    let _ = body.flow_control().release_capacity(chunk.len());
                    self.buffer.extend_from_slice(&chunk);
                }
                Some(Err(error)) => return interrupted(&error),
                None => {
                    return match body.trailers().await {
                        Ok(trailers) => end_of(trailers.unwrap_or_default()),
                        Err(error) => interrupted(&error),
                    };
                }
            }
        }
    }
}

fn rows(headers: &HeaderMap) -> Vec<Header> {
    headers
        .iter()
        .map(|(name, value)| Header::new(name.as_str(), String::from_utf8_lossy(value.as_bytes())))
        .collect()
}

/// Métadonnées de l'application, sans celles du transport.
fn custom(headers: &HeaderMap) -> String {
    rows(headers)
        .iter()
        .filter(|header| {
            !header.name.starts_with("grpc-")
                && !matches!(&*header.name, "content-type" | "date" | "accept-encoding")
        })
        .map(|header| format!("{}: {}\n", header.name, header.value))
        .collect()
}

fn fatal(error: CoreError) -> Failure {
    Failure {
        error,
        handshake: None,
        retry: false,
    }
}

impl GrpcConnection {
    fn find(&self) -> Result<Option<Method>, CoreError> {
        self.schema
            .as_ref()
            .map(|schema| schema.method(&self.service, &self.method))
            .transpose()
    }

    /// Messages envoyés à l'ouverture, avec leur protobuf.
    fn opening(&self, method: &Method) -> Result<Vec<(String, Vec<u8>)>, CoreError> {
        let texts = if method.is_client_streaming() {
            self.messages.clone()
        } else {
            vec![self.message.clone()]
        };
        texts
            .into_iter()
            .map(|text| method.encode(&text).map(|bytes| (text, bytes)))
            .collect()
    }

    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        let started = Instant::now();
        // Une erreur du message ou du schéma se voit avant de se connecter.
        let known = self.find().map_err(fatal)?;
        if let Some(method) = &known {
            self.opening(method).map_err(fatal)?;
        }
        let mut channel = Channel::open(&self.request).await.map_err(fatal)?;
        let method = match known {
            Some(method) => method,
            None => {
                let schema = channel
                    .reflect(&self.request, Some(&self.service))
                    .await
                    .map_err(fatal)?;
                self.schema = Some(Arc::new(schema));
                self.find().map_err(fatal)?.expect("schéma lu à l'instant")
            }
        };
        let opening = self.opening(&method).map_err(fatal)?;
        let Call {
            mut outbox,
            mut inbox,
            headers,
        } = channel
            .call(
                &self.request,
                &format!("/{}/{}", self.service, self.method),
                self.deadline,
                self.max_message,
            )
            .await
            .map_err(fatal)?;
        let expires = tokio::time::Instant::now() + self.deadline.unwrap_or_default();
        link.opened(Handshake {
            url: self.request.url.clone(),
            request_headers: headers,
            protocol: Some(
                match (method.is_client_streaming(), method.is_server_streaming()) {
                    (false, false) => "unary",
                    (false, true) => "server",
                    (true, false) => "client",
                    (true, true) => "bidi",
                }
                .to_owned(),
            ),
            timings: channel.timings,
            remote_ip: channel.remote_ip.clone(),
            ..Handshake::default()
        });
        let interactive = method.is_client_streaming() && opening.is_empty();
        for (text, bytes) in opening {
            outbox.push(&bytes);
            say(link, text, bytes.len());
        }
        outbox.ending = !interactive;
        // Échéance d'une fermeture demandée.
        let mut closing: Option<tokio::time::Instant> = None;
        let ms = || started.elapsed().as_secs_f64() * 1000.0;
        let end = loop {
            tokio::select! {
                got = inbox.next() => match got {
                    Got::Headers(headers) => {
                        let text = custom(&headers);
                        if !text.is_empty() {
                            link.push(link.event(Direction::Received, "metadata", Data::Text(text)));
                        }
                        link.handshake(|handshake| {
                            handshake.headers = rows(&headers);
                            handshake.timings.starttransfer = ms();
                        });
                    }
                    Got::Message { bytes, wire } => {
                        let mut event = match method.decode(&bytes) {
                            Ok(text) => link.event(Direction::Received, "text", Data::Text(text)),
                            Err(error) => {
                                link.system("error", error.to_string());
                                link.event(Direction::Received, "binary", Data::Binary(&bytes))
                            }
                        };
                        event.wire_size = u32::try_from(wire).ok();
                        link.push(event);
                        link.breathe().await;
                    }
                    Got::Refused { status, headers, body } => {
                        let mut handshake = Handshake::default();
                        link.handshake(|known| handshake = known.clone());
                        handshake.status = status;
                        handshake.headers = rows(&headers);
                        handshake.body = body;
                        return Err(Failure {
                            error: CoreError::new("grpc-not-grpc").arg("status", status),
                            handshake: Some(Box::new(handshake)),
                            retry: false,
                        });
                    }
                    Got::Broken(error) => return Err(fatal(error)),
                    end => break end,
                },
                sent = outbox.pump(), if outbox.is_busy() => {
                    // Le statut du serveur, s'il y en a un, dit mieux ce qui s'est passé.
                    if sent.is_err() {
                        outbox.queue.clear();
                        (outbox.ending, outbox.ended) = (true, true);
                    }
                }
                command = link.commands.recv(), if outbox.queue.is_empty() => match command {
                    None => break local(1, String::new()),
                    Some(Command::Close(..)) => {
                        if outbox.ending {
                            break local(1, String::new());
                        }
                        link.push(link.event(Direction::Sent, "end", Data::Text(String::new())));
                        outbox.ending = true;
                        closing = Some(tokio::time::Instant::now() + CLOSE_WAIT);
                    }
                    Some(Command::Send(message, reply)) => {
                        let sent = match message {
                            _ if outbox.ending => Err(CoreError::new("grpc-stream-ended")),
                            OutMessage::End => {
                                outbox.ending = true;
                                let event = link.event(Direction::Sent, "end", Data::Text(String::new()));
                                Ok(link.push(event))
                            }
                            OutMessage::Text(text) => method.encode(&text).map(|bytes| {
                                outbox.push(&bytes);
                                say(link, text, bytes.len())
                            }),
                            // Message protobuf déjà encodé.
                            OutMessage::Binary(bytes) => method.decode_input(&bytes).map(|text| {
                                outbox.push(&bytes);
                                say(link, text, bytes.len())
                            }),
                            _ => Err(super::ws::unsupported()),
                        };
                        let _ = reply.send(sent);
                    }
                },
                () = tokio::time::sleep_until(expires), if self.deadline.is_some() => {
                    break local(4, String::new());
                }
                () = tokio::time::sleep_until(closing.unwrap_or(expires)), if closing.is_some() => {
                    break local(1, String::new());
                }
            }
        };
        let Got::End {
            status,
            details,
            trailers,
        } = end
        else {
            unreachable!("seule une fin sort de la boucle")
        };
        if trailers.is_empty() {
            outbox.out.send_reset(Reason::CANCEL);
        }
        let schema = self.schema.as_deref().expect("schéma connu");
        let status = uf_proto::status(status.code, status.message, details.as_deref(), schema);
        link.handshake(|handshake| {
            handshake.status = http_status(status.code);
            handshake.reason = code_name(status.code).to_owned();
            handshake.headers.extend(rows(&trailers));
            handshake.timings.total = ms();
        });
        let mut event = link.event(
            Direction::Received,
            "status",
            Data::Text(status.to_json().to_string()),
        );
        event.name = Some("status".into());
        event.detail = Some(status.to_json().to_string());
        let trailers = custom(&trailers);
        if !trailers.is_empty() {
            link.push(link.event(Direction::Received, "metadata", Data::Text(trailers)));
        }
        link.push(event);
        Ok(Ended::default())
    }
}

/// Ligne d'un message envoyé.
fn say(link: &Link, text: String, wire: usize) -> u32 {
    let mut event = link.event(Direction::Sent, "text", Data::Text(text));
    event.wire_size = u32::try_from(wire).ok();
    link.push(event)
}
