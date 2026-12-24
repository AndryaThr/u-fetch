//! Client MCP (plan 51) : cycle de vie, reprise et en-têtes par le SDK officiel
//! `rmcp`. Les octets passent par nous : le moteur HTTP garde ses réglages (auth,
//! proxy, TLS), et le journal montre chaque message JSON-RPC tel qu'il a circulé.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::stream::BoxStream;
use http::{HeaderName, HeaderValue};
use rmcp::RoleClient;
use rmcp::model::{
    ClientCapabilities, ClientConfig, ClientJsonRpcMessage, ClientNotification, ClientRequest,
    CustomNotification, CustomRequest, ErrorData, Implementation, ProtocolVersion,
    ServerJsonRpcMessage,
};
use rmcp::service::{
    ClientInitializeError, ClientLifecycleMode, ClientServiceExt, Peer, PeerRequestOptions,
    RunningService, RxJsonRpcMessage, ServiceError, TxJsonRpcMessage,
};
use rmcp::transport::Transport;
use rmcp::transport::streamable_http_client::{
    SseError, StreamableHttpClient, StreamableHttpClientTransport,
    StreamableHttpClientTransportConfig, StreamableHttpError, StreamableHttpPostResponse,
};
use serde_json::{Value, json};
use sse_stream::Sse;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{Notify, mpsc};
use uf_model::CoreError;

use super::sse::{Incoming, Signal};
use super::{
    Adapter, Command, Data, Direction, Ended, Event, Failure, Handshake, Link, Options, OutMessage,
    RealtimeEngine, Running, Session, Update, handshake_of, now_ms, system,
};
use crate::http::{
    ExecEvent, Header, HttpEngine, RequestBody, ResolvedRequest, ResponseMeta, is_event_stream,
};

/// Délai laissé au serveur pour finir quand son entrée se ferme.
const EXIT_GRACE: Duration = Duration::from_secs(2);
/// Délai de départ d'un message déjà remis au transport.
const SENT_GRACE: Duration = Duration::from_secs(10);

/// Appels clos gardés avant un ménage.
const MAX_ANSWERED: usize = 1000;

/// Serveur à joindre.
#[derive(Debug, Clone)]
pub struct McpConnection {
    pub http: Arc<HttpEngine>,
    /// Adresse, en-têtes, auth et réglages ; sans effet avec `process`.
    pub request: ResolvedRequest,
    pub process: Option<McpProcess>,
    /// Version visée ; absente : la plus récente, puis celles à `initialize`.
    pub version: Option<String>,
    pub max_message: usize,
}

/// Serveur lancé par nous (stdio).
#[derive(Debug, Clone)]
pub struct McpProcess {
    pub command: String,
    pub args: Vec<String>,
    /// En plus de l'environnement de l'application.
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

impl RealtimeEngine {
    pub fn open_mcp(
        &self,
        connection: McpConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        self.open(Box::new(connection), options, sink)
    }
}

/// Appel envoyé : son numéro dans le journal, son heure et sa méthode.
#[derive(Debug, Clone)]
struct Sent {
    seq: u32,
    at: f64,
    method: String,
    /// La réponse est au journal ; peut précéder le retour de l'envoi.
    answered: bool,
}

#[derive(Debug, Default)]
struct WireState {
    sent: HashMap<String, Sent>,
    /// Dernière réponse HTTP, pour montrer un refus ou l'ouverture.
    last: Option<Handshake>,
}

/// Fil de la connexion : écrit au journal ce qui passe et relie les réponses.
#[derive(Clone)]
struct Wire {
    session: Arc<Session>,
    state: Arc<Mutex<WireState>>,
    written: Arc<Notify>,
}

impl Wire {
    fn new(session: Arc<Session>) -> Self {
        Self {
            session,
            state: Arc::default(),
            written: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, WireState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sent(&self, raw: &str) {
        let message: Value = serde_json::from_str(raw).unwrap_or_default();
        let method = message["method"].as_str().map(str::to_owned);
        let mut event = Event::new(Direction::Sent, "text", Data::Text(raw.to_owned()));
        event.name.clone_from(&method);
        let at = event.at;
        let seq = self.session.push(event);
        if let (Some(method), Some(id)) = (method, message.get("id")) {
            let mut state = self.lock();
            if state.sent.len() > MAX_ANSWERED {
                state.sent.retain(|_, call| !call.answered);
            }
            state.sent.insert(
                id.to_string(),
                Sent {
                    seq,
                    at,
                    method,
                    answered: false,
                },
            );
            drop(state);
            self.written.notify_waiters();
        }
    }

    fn received(&self, raw: &str) {
        let message: Value = serde_json::from_str(raw).unwrap_or_default();
        let mut event = Event::new(Direction::Received, "text", Data::Text(raw.to_owned()));
        match message["method"].as_str() {
            Some(method) => event.name = Some(method.to_owned()),
            None => {
                let call = message
                    .get("id")
                    .and_then(|id| self.answered(&id.to_string()));
                if let Some(call) = call {
                    event.reply_to = Some(call.seq);
                    event.latency_ms = Some((event.at - call.at).max(0.0));
                    event.name = Some(call.method);
                }
            }
        }
        self.session.push(event);
    }

    /// Clôt l'appel `id` ; `None` s'il est inconnu ou déjà clos.
    fn answered(&self, id: &str) -> Option<Sent> {
        let mut state = self.lock();
        let call = state.sent.get_mut(id).filter(|call| !call.answered)?;
        call.answered = true;
        Some(call.clone())
    }

    /// Un appel sans réponse : dit pourquoi, à la place de la réponse.
    fn failed(&self, id: &str, error: &str) {
        let Some(call) = self.answered(id) else {
            return;
        };
        let mut event = Event::new(Direction::Received, "error", Data::Text(error.to_owned()));
        event.reply_to = Some(call.seq);
        event.latency_ms = Some((now_ms() - call.at).max(0.0));
        event.name = Some(call.method);
        self.session.push(event);
    }

    /// Numéro au journal de l'appel `id`, une fois parti.
    async fn seq_of(&self, id: &str) -> Option<u32> {
        let wait = async {
            loop {
                let written = self.written.notified();
                tokio::pin!(written);
                written.as_mut().enable();
                if let Some(call) = self.lock().sent.get(id) {
                    return call.seq;
                }
                written.await;
            }
        };
        tokio::time::timeout(SENT_GRACE, wait).await.ok()
    }
}

// --- HTTP streamable, par le moteur HTTP -----------------------------------

type HttpError = StreamableHttpError<CoreError>;

/// Moteur HTTP vu par `rmcp`.
#[derive(Clone)]
struct Backend {
    http: Arc<HttpEngine>,
    request: ResolvedRequest,
    wire: Wire,
    max_message: usize,
}

/// Réponse HTTP : un flux ouvert, ou un body complet.
enum Answer {
    Stream(Box<Incoming>, Vec<Header>),
    Whole(Box<ResponseMeta>, Vec<u8>),
}

fn find<'a>(headers: &'a [Header], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| &*h.value)
}

impl Backend {
    /// Requête du protocole : en-têtes du fichier, puis ceux du SDK, qui priment.
    fn compose(
        &self,
        method: &str,
        body: Option<Vec<u8>>,
        session: Option<&str>,
        custom: &HashMap<HeaderName, HeaderValue>,
    ) -> ResolvedRequest {
        let mut request = self.request.clone();
        request.method = method.to_owned();
        // Un appel d'outil dure ce qu'il dure ; l'appelant a sa propre limite.
        request.settings.timeout_ms = None;
        request.settings.decompress = Some(false);
        let mut own = vec![Header::new("Accept", "application/json, text/event-stream")];
        if body.is_some() {
            own.push(Header::new("Content-Type", "application/json"));
        }
        own.extend(session.map(|id| Header::new("Mcp-Session-Id", id)));
        own.extend(
            custom
                .iter()
                .filter_map(|(name, value)| Some(Header::new(name.as_str(), value.to_str().ok()?))),
        );
        request.headers.retain(|h| {
            !h.name.eq_ignore_ascii_case("accept-encoding") && find(&own, &h.name).is_none()
        });
        request.headers.extend(own);
        request.body = body.map_or(RequestBody::None, RequestBody::Bytes);
        request
    }

    async fn exchange(&self, request: ResolvedRequest) -> Result<Answer, HttpError> {
        let sent = request.headers.clone();
        let url = request.url.clone();
        let mut incoming = Incoming::open(self.http.clone(), request);
        loop {
            match incoming.next().await {
                Some(Signal::Event(event)) => match *event {
                    ExecEvent::Headers {
                        status, headers, ..
                    } if is_event_stream(status, &headers) => {
                        self.wire.lock().last = Some(Handshake {
                            url,
                            status,
                            request_headers: sent,
                            headers: headers.clone(),
                            ..Handshake::default()
                        });
                        return Ok(Answer::Stream(Box::new(incoming), headers));
                    }
                    ExecEvent::Done { meta } => {
                        let body = incoming.body(self.max_message);
                        if body.len() as f64 != meta.size {
                            return Err(StreamableHttpError::ResponseBodyTooLarge {
                                max_size: self.max_message,
                            });
                        }
                        self.wire.lock().last = Some(handshake_of(&meta, &sent, &body));
                        return Ok(Answer::Whole(Box::new(meta), body));
                    }
                    ExecEvent::Failed { error } => return Err(StreamableHttpError::Client(error)),
                    ExecEvent::Cancelled => {
                        return Err(StreamableHttpError::TransportChannelClosed);
                    }
                    _ => {}
                },
                Some(Signal::Chunk(_)) => {}
                None => return Err(StreamableHttpError::TransportChannelClosed),
            }
        }
    }

    /// Événements d'un flux ouvert, notés au journal au passage.
    fn events(&self, incoming: Incoming) -> BoxStream<'static, Result<Sse, SseError>> {
        struct State {
            incoming: Incoming,
            parser: super::SseParser,
            ready: std::collections::VecDeque<Sse>,
            wire: Wire,
            limit: usize,
        }
        let state = State {
            incoming,
            parser: super::SseParser::default(),
            ready: std::collections::VecDeque::new(),
            wire: self.wire.clone(),
            limit: self.max_message,
        };
        let failed = |message: String| SseError::Body(message.into());
        Box::pin(futures::stream::unfold(
            Some(state),
            move |state| async move {
                let mut state = state?;
                loop {
                    if let Some(event) = state.ready.pop_front() {
                        return Some((Ok(event), Some(state)));
                    }
                    match state.incoming.next().await {
                        Some(Signal::Chunk(chunk)) => {
                            for event in state.parser.push(&chunk) {
                                match event {
                                    super::SseEvent::Message { event, data, id } => {
                                        if !data.trim().is_empty() {
                                            state.wire.received(&data);
                                        }
                                        let mut sse = Sse::default().event(event).data(data);
                                        if !id.is_empty() {
                                            sse = sse.id(id);
                                        }
                                        state.ready.push_back(sse);
                                    }
                                    super::SseEvent::Retry(ms) => {
                                        let wait = Duration::from_millis(ms);
                                        state.ready.push_back(Sse::default().retry_duration(wait));
                                    }
                                    super::SseEvent::Comment(_) => {}
                                }
                            }
                            if state.parser.held() > state.limit {
                                let error =
                                    CoreError::new("realtime-too-large").arg("limit", state.limit);
                                return Some((Err(failed(error.to_string())), None));
                            }
                            state.wire.session.breathe().await;
                        }
                        Some(Signal::Event(event)) => match *event {
                            ExecEvent::Failed { error } => {
                                return Some((Err(failed(error.to_string())), None));
                            }
                            ExecEvent::Done { .. } | ExecEvent::Cancelled => return None,
                            _ => {}
                        },
                        None => return None,
                    }
                }
            },
        ))
    }
}

/// Refus HTTP, dans les termes du SDK.
fn refusal(meta: &ResponseMeta, body: &[u8], in_session: bool) -> HttpError {
    match meta.status {
        404 if in_session => StreamableHttpError::SessionExpired,
        405 => StreamableHttpError::ServerDoesNotSupportSse,
        status => {
            let text = String::from_utf8_lossy(&body[..body.len().min(2000)]);
            StreamableHttpError::UnexpectedServerResponse(Cow::Owned(format!(
                "HTTP {status}: {text}"
            )))
        }
    }
}

impl StreamableHttpClient for Backend {
    type Error = CoreError;

    async fn post_message(
        &self,
        _uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        _auth: Option<String>,
        custom: HashMap<HeaderName, HeaderValue>,
    ) -> Result<StreamableHttpPostResponse, HttpError> {
        let raw = serde_json::to_string(&message)?;
        self.wire.sent(&raw);
        let request = self.compose(
            "POST",
            Some(raw.into_bytes()),
            session_id.as_deref(),
            &custom,
        );
        let (meta, body) = match self.exchange(request).await? {
            Answer::Stream(incoming, headers) => {
                let session = find(&headers, "mcp-session-id").map(str::to_owned);
                return Ok(StreamableHttpPostResponse::Sse(
                    self.events(*incoming),
                    session,
                ));
            }
            Answer::Whole(meta, body) => (meta, body),
        };
        let asked = match &message {
            ClientJsonRpcMessage::Request(request) => Some(request),
            _ => None,
        };
        let success = (200..300).contains(&meta.status);
        let answer = serde_json::from_slice::<ServerJsonRpcMessage>(&body).ok();
        if answer.is_some() {
            self.wire.received(&String::from_utf8_lossy(&body));
        }
        if success && asked.is_none() {
            return Ok(StreamableHttpPostResponse::Accepted);
        }
        let session = find(&meta.headers, "mcp-session-id").map(str::to_owned);
        // Un serveur d'avant `server/discover` le refuse à sa façon : le SDK revient
        // alors à `initialize`, s'il reconnaît l'appel.
        if let Some(asked) = asked
            && matches!(asked.request, ClientRequest::DiscoverRequest(_))
            && session_id.is_none()
            && (400..500).contains(&meta.status)
            && !matches!(meta.status, 401 | 403)
        {
            let error = match answer {
                Some(ServerJsonRpcMessage::Error(error)) => error.error,
                _ => ErrorData::invalid_request(format!("HTTP {}", meta.status), None),
            };
            return Ok(StreamableHttpPostResponse::Json(
                ServerJsonRpcMessage::error(error, Some(asked.id.clone())),
                None,
            ));
        }
        match answer {
            Some(answer) if success || matches!(answer, ServerJsonRpcMessage::Error(_)) => {
                Ok(StreamableHttpPostResponse::Json(answer, session))
            }
            _ => Err(refusal(&meta, &body, session_id.is_some())),
        }
    }

    async fn delete_session(
        &self,
        _uri: Arc<str>,
        session_id: Arc<str>,
        _auth: Option<String>,
        custom: HashMap<HeaderName, HeaderValue>,
    ) -> Result<(), HttpError> {
        let request = self.compose("DELETE", None, Some(&session_id), &custom);
        match self.exchange(request).await? {
            Answer::Whole(meta, body) if meta.status >= 400 && meta.status != 405 => {
                Err(refusal(&meta, &body, false))
            }
            _ => Ok(()),
        }
    }

    async fn get_stream(
        &self,
        _uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        _auth: Option<String>,
        mut custom: HashMap<HeaderName, HeaderValue>,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, HttpError> {
        if let Some(id) = last_event_id.and_then(|id| HeaderValue::from_str(&id).ok()) {
            custom.insert(HeaderName::from_static("last-event-id"), id);
        }
        let request = self.compose("GET", None, session_id.as_deref(), &custom);
        match self.exchange(request).await? {
            Answer::Stream(incoming, _) => Ok(self.events(*incoming)),
            Answer::Whole(meta, _) if (200..300).contains(&meta.status) => {
                Err(StreamableHttpError::ServerDoesNotSupportSse)
            }
            Answer::Whole(meta, body) => Err(refusal(&meta, &body, session_id.is_some())),
        }
    }
}

// --- stdio -------------------------------------------------------------------

/// Processus du serveur. Abandonné, il est tué avec ses descendants, même si
/// l'application s'arrête brutalement (Windows : Job Object ; Linux : signal de mort
/// du parent, pour le processus lui-même).
struct Server {
    child: Child,
    _tree: process::Tree,
}

/// Une ligne, ou `None` à la fin. Au-delà de `limit`, erreur.
async fn read_line(
    reader: &mut (impl AsyncBufRead + Unpin),
    limit: usize,
) -> std::io::Result<Option<String>> {
    let mut line = Vec::new();
    let read = (&mut *reader)
        .take(limit as u64 + 1)
        .read_until(b'\n', &mut line)
        .await?;
    if read == 0 {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') && read > limit {
        return Err(std::io::Error::other("too large"));
    }
    Ok(Some(String::from_utf8_lossy(&line).trim_end().to_owned()))
}

impl Server {
    /// Lance le serveur ; sa sortie d'erreur va au journal.
    fn start(spec: &McpProcess, wire: &Wire, limit: usize) -> Result<(Self, Pipe), CoreError> {
        let failed = |message: String| {
            CoreError::new("mcp-spawn")
                .arg("command", spec.command.as_str())
                .arg("message", message)
        };
        let mut command = tokio::process::Command::new(process::program(&spec.command));
        command
            .args(&spec.args)
            .envs(spec.env.iter().map(|(name, value)| (name, value)))
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        process::prepare(&mut command);
        let mut child = command.spawn().map_err(|e| failed(e.to_string()))?;
        let tree = process::Tree::hold(&child).map_err(|e| failed(e.to_string()))?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(failed("stdio".into()));
        };
        let log = wire.session.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            while let Ok(Some(line)) = read_line(&mut reader, 64 * 1024).await {
                if !line.is_empty() {
                    log.push(system("stderr", line));
                }
                log.breathe().await;
            }
        });
        let (tx, lines) = mpsc::channel(16);
        let log = wire.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_line(&mut reader, limit).await {
                    Ok(Some(line)) if line.is_empty() => {}
                    Ok(Some(line)) => {
                        log.received(&line);
                        log.session.breathe().await;
                        // Une ligne qui n'est pas du JSON-RPC se voit au journal.
                        if let Ok(message) = serde_json::from_str(&line)
                            && tx.send(message).await.is_err()
                        {
                            return;
                        }
                    }
                    Ok(None) => return,
                    Err(_) => {
                        log.session.system_error(
                            &CoreError::new("realtime-too-large").arg("limit", limit),
                        );
                        return;
                    }
                }
            }
        });
        let pipe = Pipe {
            stdin: Arc::new(tokio::sync::Mutex::new(Some(stdin))),
            lines,
            wire: wire.clone(),
        };
        let server = Self { child, _tree: tree };
        Ok((server, pipe))
    }

    /// Entrée déjà fermée : attend la fin, puis tue ce qui reste.
    async fn stop(mut self) -> Option<i32> {
        let status = tokio::time::timeout(EXIT_GRACE, self.child.wait()).await;
        status.ok()?.ok()?.code()
    }
}

/// Transport stdio : un message par ligne.
struct Pipe {
    stdin: Arc<tokio::sync::Mutex<Option<ChildStdin>>>,
    lines: mpsc::Receiver<ServerJsonRpcMessage>,
    wire: Wire,
}

impl Transport<RoleClient> for Pipe {
    type Error = std::io::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleClient>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        let (stdin, wire) = (self.stdin.clone(), self.wire.clone());
        // Une tâche à part : l'envoi va au bout même si l'appelant renonce.
        let write = tokio::spawn(async move {
            let mut line = serde_json::to_string(&item)?;
            let mut stdin = stdin.lock().await;
            let pipe = stdin.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
            wire.sent(&line);
            line.push('\n');
            pipe.write_all(line.as_bytes()).await?;
            pipe.flush().await
        });
        async move { write.await.map_err(std::io::Error::other)? }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleClient>> {
        self.lines.recv().await
    }

    async fn close(&mut self) -> Result<(), Self::Error> {
        // Un serveur qui ne lit plus garde le verrou : il sera tué.
        if let Ok(mut stdin) = tokio::time::timeout(EXIT_GRACE, self.stdin.lock()).await {
            stdin.take();
        }
        Ok(())
    }
}

// --- Session -------------------------------------------------------------------

/// Ce que nous annonçons au serveur : aucune capacité facultative, donc ni
/// `sampling`, ni `elicitation`, ni `roots`.
fn client() -> ClientConfig {
    ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("u-fetch", env!("CARGO_PKG_VERSION")),
    )
}

fn lifecycle(version: Option<&str>) -> (ClientConfig, ClientLifecycleMode) {
    let parsed = version.and_then(|v| serde_json::from_value::<ProtocolVersion>(json!(v)).ok());
    match parsed {
        Some(version) if version.has_initialize() => (
            client().with_protocol_version(version),
            ClientLifecycleMode::Initialize,
        ),
        Some(version) => (
            client(),
            ClientLifecycleMode::Discover {
                preferred_versions: vec![version],
            },
        ),
        None => (
            client(),
            ClientLifecycleMode::Auto {
                preferred_versions: vec![ProtocolVersion::LATEST],
                legacy_version: Some(ProtocolVersion::LATEST_WITH_INITIALIZE),
            },
        ),
    }
}

/// Message écrit par l'utilisateur, `{ method, params }`.
enum Outgoing {
    Request(Box<ClientRequest>),
    Notification(ClientNotification),
}

fn outgoing(text: &str) -> Result<Outgoing, CoreError> {
    let invalid = || CoreError::new("mcp-message-invalid");
    let message: Value = serde_json::from_str(text).map_err(|_| invalid())?;
    let method = message["method"].as_str().ok_or_else(invalid)?.to_owned();
    let params = message.get("params").cloned();
    let mut bare = json!({ "method": method });
    if let Some(params) = &params {
        bare["params"] = params.clone();
    }
    // Un appel mal formé part tel quel : c'est au serveur de le refuser.
    Ok(if method.starts_with("notifications/") {
        Outgoing::Notification(serde_json::from_value(bare).unwrap_or_else(|_| {
            ClientNotification::CustomNotification(CustomNotification::new(method, params))
        }))
    } else {
        Outgoing::Request(Box::new(serde_json::from_value(bare).unwrap_or_else(
            |_| ClientRequest::CustomRequest(CustomRequest::new(method, params)),
        )))
    })
}

impl Adapter for McpConnection {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

type Service = RunningService<RoleClient, ClientConfig>;

impl McpConnection {
    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        let wire = Wire::new(link.session.clone());
        let (info, mode) = lifecycle(self.version.as_deref());
        if let Some(spec) = &self.process {
            let (server, pipe) = Server::start(spec, &wire, self.max_message)?;
            let begun = std::time::Instant::now();
            let handshake = Handshake {
                url: std::iter::once(&spec.command)
                    .chain(&spec.args)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" "),
                ..Handshake::default()
            };
            let service = match info.serve_with_lifecycle(pipe, mode).await {
                Ok(service) => service,
                Err(error) => {
                    let code = server.stop().await.filter(|code| *code != 0);
                    return Err(Failure {
                        error: code.map_or_else(|| initialize_error(&error), exited),
                        handshake: Some(Box::new(handshake)),
                        retry: false,
                    });
                }
            };
            let mut handshake = handshake;
            handshake.timings.total = begun.elapsed().as_secs_f64() * 1000.0;
            let wanted = self.serve(link, &wire, service, handshake).await;
            let code = server.stop().await;
            return match code.filter(|code| *code != 0 && !wanted) {
                Some(code) => Err(Failure {
                    error: exited(code),
                    handshake: None,
                    retry: false,
                }),
                None => Ok(Ended::default()),
            };
        }
        let backend = Backend {
            http: self.http.clone(),
            request: self.request.clone(),
            wire: wire.clone(),
            max_message: self.max_message,
        };
        let config = StreamableHttpClientTransportConfig::with_uri(self.request.url.as_str());
        let transport = StreamableHttpClientTransport::with_client(backend, config);
        let served = info.serve_with_lifecycle(transport, mode).await;
        let handshake = wire.lock().last.take();
        match served {
            Ok(service) => {
                let handshake = handshake.unwrap_or_default();
                self.serve(link, &wire, service, handshake).await;
                Ok(Ended::default())
            }
            Err(error) => {
                let refused = handshake.as_ref().map(|h| h.status).filter(|s| *s >= 400);
                Err(Failure {
                    error: match refused {
                        Some(status) => CoreError::new("realtime-refused").arg("status", status),
                        None => initialize_error(&error),
                    },
                    handshake: handshake.map(Box::new),
                    retry: false,
                })
            }
        }
    }

    /// Session ouverte, jusqu'à sa fin ; `true` si elle est voulue.
    async fn serve(
        &self,
        link: &mut Link,
        wire: &Wire,
        service: Service,
        mut handshake: Handshake,
    ) -> bool {
        let peer = service.peer().clone();
        if let Some(info) = peer.peer_info() {
            handshake.protocol = Some(info.protocol_version.to_string());
            handshake.body = serde_json::to_string_pretty(&*info).unwrap_or_default();
        }
        link.opened(handshake);
        let stop = service.cancellation_token();
        let ended = service.waiting();
        tokio::pin!(ended);
        loop {
            tokio::select! {
                _ = &mut ended => return false,
                command = link.commands.recv() => match command {
                    Some(Command::Send(message, reply)) => {
                        let _ = reply.send(send(&peer, wire, message).await);
                    }
                    Some(Command::Close(..)) | None => {
                        stop.cancel();
                        let _ = tokio::time::timeout(EXIT_GRACE, &mut ended).await;
                        return true;
                    }
                },
            }
        }
    }
}

async fn send(peer: &Peer<RoleClient>, wire: &Wire, message: OutMessage) -> Result<u32, CoreError> {
    let text = match message {
        OutMessage::Text(text) => text,
        OutMessage::Ping => json!({ "method": "ping" }).to_string(),
        _ => return Err(super::ws::unsupported()),
    };
    let lost =
        |error: ServiceError| CoreError::new("realtime-protocol").arg("message", error.to_string());
    match outgoing(&text)? {
        Outgoing::Notification(notification) => {
            peer.send_notification(notification).await.map_err(lost)?;
            Ok(wire.session.last_seq())
        }
        Outgoing::Request(request) => {
            let handle = peer
                .send_cancellable_request(*request, PeerRequestOptions::no_options())
                .await
                .map_err(lost)?;
            let id = serde_json::to_string(&handle.id).unwrap_or_default();
            let answered = wire.clone();
            let call = id.clone();
            tokio::spawn(async move {
                if let Err(error) = handle.await_response().await {
                    // Une erreur du serveur est déjà au journal, l'appel y est clos.
                    answered.failed(&call, &error.to_string());
                }
            });
            wire.seq_of(&id)
                .await
                .ok_or_else(|| CoreError::new("realtime-timeout"))
        }
    }
}

fn exited(code: i32) -> CoreError {
    CoreError::new("mcp-exited").arg("code", code)
}

fn initialize_error(error: &ClientInitializeError) -> CoreError {
    CoreError::new("mcp-initialize").arg("message", error.to_string())
}

/// Arbre de processus du serveur : `npx` et consorts en lancent d'autres.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Job Object de Windows, sans équivalent dans la bibliothèque standard"
)]
mod process {
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;

    use tokio::process::{Child, Command};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    /// Pas de console à l'écran.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn prepare(command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW);
    }

    /// `npx` désigne `npx.cmd` : Windows n'essaie de lui-même que `.exe`.
    pub fn program(name: &str) -> OsString {
        let path = Path::new(name);
        if path.extension().is_none() && path.components().count() == 1 {
            let dirs = std::env::var_os("PATH").unwrap_or_default();
            for dir in std::env::split_paths(&dirs) {
                for extension in ["exe", "cmd", "bat"] {
                    let candidate = dir.join(name).with_extension(extension);
                    if candidate.is_file() {
                        return candidate.into_os_string();
                    }
                }
            }
        }
        name.into()
    }

    /// Job qui tue ses membres à la fermeture de sa dernière poignée, la nôtre :
    /// le système la ferme aussi quand l'application meurt.
    pub struct Tree {
        _job: OwnedHandle,
    }

    impl Tree {
        pub fn hold(child: &Child) -> io::Result<Self> {
            let process = child.raw_handle().ok_or(io::ErrorKind::NotFound)?;
            // SAFETY : pointeurs nuls permis ; la poignée rendue est à nous seuls.
            let job = unsafe {
                let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if raw.is_null() {
                    return Err(io::Error::last_os_error());
                }
                OwnedHandle::from_raw_handle(raw)
            };
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY : `limits` vit pendant l'appel et sa taille est la sienne ; les
            // deux poignées sont ouvertes.
            let held = unsafe {
                SetInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                ) != 0
                    && AssignProcessToJobObject(job.as_raw_handle(), process) != 0
            };
            if held {
                Ok(Self { _job: job })
            } else {
                Err(io::Error::last_os_error())
            }
        }
    }
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "signaux aux groupes de processus")]
mod process {
    use std::ffi::OsString;
    use std::io;

    use tokio::process::{Child, Command};

    pub fn prepare(command: &mut Command) {
        command.process_group(0);
        // SAFETY : `prctl` est sûr entre `fork` et `exec`.
        #[cfg(target_os = "linux")]
        unsafe {
            command.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) == 0 {
                    Ok(())
                } else {
                    Err(io::Error::last_os_error())
                }
            });
        }
    }

    pub fn program(name: &str) -> OsString {
        name.into()
    }

    /// Groupe du serveur et de ses descendants.
    pub struct Tree(libc::pid_t);

    impl Tree {
        pub fn hold(child: &Child) -> io::Result<Self> {
            let id = child.id().ok_or(io::ErrorKind::NotFound)?;
            Ok(Self(id as libc::pid_t))
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            // SAFETY : aucun pointeur ; un groupe déjà vide rend une erreur ignorée.
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }
    }
}
