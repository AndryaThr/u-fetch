//! Sessions temps réel (plan 41) : connexion, journal, reconnexion et envoi.
//!
//! Un protocole est un [`Adapter`] : il ouvre la connexion, traduit les
//! commandes et signale les messages par son [`Link`]. Tout le reste (journal,
//! lots de 16 ms, reconnexion, attente d'un message) est commun.

#[cfg(not(target_os = "wasi"))]
mod frame;
#[cfg(target_os = "wasi")]
#[path = "frame_web.rs"]
mod frame;
mod graphql;
mod grpc;
mod mcp;
mod mqtt;
mod socketio;
pub(crate) mod sse;
mod stomp;
mod ws;

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, mpsc};
use uf_model::CoreError;

use crate::http::{ExecEvent, Header, HttpEngine, ResolvedRequest, ResponseMeta, Timings};

pub use graphql::GraphqlConnection;
pub use grpc::GrpcConnection;
pub use mcp::{McpConnection, McpProcess};
pub use mqtt::{MqttConnection, Will, topic_matches};
pub use socketio::{BINARY_KEY, SioConnection, Transport};
pub use sse::{SseConnection, SseEvent, SseParser};
pub use stomp::{StompConnection, StompSubscribe};
pub use ws::WsConnection;

pub type SessionId = u32;

/// Cadence des lots envoyés à l'appelant.
const BATCH: Duration = Duration::from_millis(16);
/// Appel à vide quand rien n'arrive, pour les échéances de l'appelant.
const IDLE: Duration = Duration::from_millis(100);
/// Événements en attente de l'appelant au-delà desquels la réception patiente.
const MAX_PENDING: usize = 20_000;
/// Délai laissé à une fermeture propre.
const CLOSE_GRACE: Duration = Duration::from_secs(3);
/// Durée au-delà de laquelle une connexion a tenu : ses essais repartent de zéro.
const STABLE: Duration = Duration::from_secs(10);
/// Octets gardés en mémoire par le journal d'une session.
const MAX_LOG_BYTES: usize = 64 * 1024 * 1024;
pub const DEFAULT_LOG_SIZE: usize = 10_000;
pub const DEFAULT_MAX_MESSAGE: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Sent,
    Received,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Connecting,
    Open,
    Reconnecting,
    Closed,
    Failed,
}

impl SessionState {
    pub fn is_over(self) -> bool {
        matches!(self, SessionState::Closed | SessionState::Failed)
    }
}

/// Ligne du journal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub seq: u32,
    pub direction: Direction,
    /// Millisecondes depuis 1970.
    pub at: f64,
    /// `text`, `binary`, `ping`, `pong`, `event`, `ack`, `open`, `close`, `error`…
    pub kind: String,
    /// Nom de l'événement (SSE, Socket.IO) ou topic (MQTT).
    pub name: Option<String>,
    /// Taille du contenu, en octets.
    pub size: u32,
    /// Octets sur le fil, si le contenu a été compressé.
    pub wire_size: Option<u32>,
    pub text: String,
    /// `text` est du base64.
    pub binary: bool,
    /// Numéro du message auquel celui-ci répond, et temps écoulé.
    pub reply_to: Option<u32>,
    pub latency_ms: Option<f64>,
    /// Détails propres au protocole (QoS, statut gRPC…), en JSON.
    pub detail: Option<String>,
}

impl Event {
    /// Événement daté de maintenant ; son numéro vient avec le journal.
    pub(crate) fn new(direction: Direction, kind: &str, data: Data<'_>) -> Self {
        let (text, size, binary) = match data {
            Data::Text(text) => {
                let size = text.len();
                (text, size, false)
            }
            Data::Binary(bytes) => (
                base64::engine::general_purpose::STANDARD.encode(bytes),
                bytes.len(),
                true,
            ),
        };
        Event {
            seq: 0,
            direction,
            at: now_ms(),
            kind: kind.to_owned(),
            name: None,
            size: u32::try_from(size).unwrap_or(u32::MAX),
            wire_size: None,
            text,
            binary,
            reply_to: None,
            latency_ms: None,
            detail: None,
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        if self.binary {
            base64::engine::general_purpose::STANDARD
                .decode(&self.text)
                .unwrap_or_default()
        } else {
            self.text.clone().into_bytes()
        }
    }
}

/// Ouverture d'une connexion, telle qu'elle s'est passée.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Handshake {
    pub url: String,
    pub status: u16,
    pub reason: String,
    pub request_headers: Vec<Header>,
    pub headers: Vec<Header>,
    /// Body d'un refus, ou présentation du serveur (MCP).
    pub body: String,
    /// Sous-protocole ou transport retenu.
    pub protocol: Option<String>,
    pub compressed: bool,
    pub timings: Timings,
    pub remote_ip: Option<String>,
}

/// Nouvelles d'une session, dans l'ordre où elles surviennent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Update {
    State {
        state: SessionState,
        /// Numéro de la tentative de reconnexion.
        attempt: u32,
        handshake: Option<Box<Handshake>>,
        error: Option<CoreError>,
    },
    Events {
        events: Vec<Event>,
    },
}

/// Message à envoyer.
#[derive(Debug, Clone, PartialEq)]
pub enum OutMessage {
    Text(String),
    Binary(Vec<u8>),
    Ping,
    /// Événement Socket.IO ; `ack` : délai de l'acquittement attendu.
    Emit {
        event: String,
        args: Vec<serde_json::Value>,
        ack: Option<Duration>,
    },
    Publish {
        topic: String,
        payload: Vec<u8>,
        qos: u8,
        retain: bool,
        properties: PublishProperties,
    },
    Subscribe {
        topic: String,
        qos: u8,
    },
    Unsubscribe {
        topic: String,
    },
    StompSubscribe(StompSubscribe),
    /// Accusé STOMP du message `seq` ; `accept` faux : `NACK`.
    Acknowledge {
        seq: u32,
        accept: bool,
    },
    /// Fin des messages du client (streaming gRPC).
    End,
}

/// Propriétés MQTT 5 d'une publication.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishProperties {
    pub content_type: Option<String>,
    pub response_topic: Option<String>,
    pub correlation_data: Option<String>,
    pub message_expiry: Option<u32>,
    pub user: Vec<(String, String)>,
}

pub(crate) enum Command {
    Send(OutMessage, std::sync::mpsc::Sender<Result<u32, CoreError>>),
    Close(u16, String),
}

/// Suite donnée à une connexion terminée.
#[derive(Debug, Default)]
pub(crate) struct Ended {
    /// La coupure n'est pas voulue : se reconnecter si c'est permis.
    pub retry: bool,
    /// Attente imposée par le serveur (`retry:` de SSE).
    pub wait: Option<Duration>,
}

/// Échec d'une connexion, avec la réponse du serveur s'il a refusé.
pub(crate) struct Failure {
    pub error: CoreError,
    pub handshake: Option<Box<Handshake>>,
    /// Une nouvelle tentative a une chance d'aboutir.
    pub retry: bool,
}

impl From<CoreError> for Failure {
    fn from(error: CoreError) -> Self {
        Self {
            error,
            handshake: None,
            retry: true,
        }
    }
}

pub(crate) type Running<'a> = Pin<Box<dyn Future<Output = Result<Ended, Failure>> + Send + 'a>>;

/// Protocole : une connexion, de son ouverture à sa fin.
pub(crate) trait Adapter: Send {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a>;
}

/// Reconnexion automatique.
#[derive(Debug, Clone, PartialEq)]
pub struct Backoff {
    pub enabled: bool,
    pub max_attempts: u32,
    pub first: Duration,
    pub factor: f64,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            enabled: true,
            max_attempts: 5,
            first: Duration::from_secs(1),
            factor: 2.0,
        }
    }
}

impl Backoff {
    fn wait(&self, attempt: u32) -> Duration {
        let factor = self
            .factor
            .clamp(1.0, 10.0)
            .powi(attempt.saturating_sub(1) as i32);
        Duration::from_secs_f64((self.first.as_secs_f64() * factor).min(60.0))
    }
}

/// Réglages communs d'une session.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub reconnect: Backoff,
    pub log_size: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            reconnect: Backoff::default(),
            log_size: DEFAULT_LOG_SIZE,
        }
    }
}

struct Inner {
    state: SessionState,
    handshake: Option<Handshake>,
    error: Option<CoreError>,
    log: VecDeque<Event>,
    log_bytes: usize,
    next_seq: u32,
    /// Pas encore remis à l'appelant.
    pending: Vec<Update>,
    pending_events: usize,
    /// Plus rien n'arrivera.
    finished: bool,
}

/// Session ouverte. Se partage entre l'interface, les scripts et les étapes.
pub struct Session {
    id: SessionId,
    inner: Mutex<Inner>,
    /// Réveille les attentes ([`Session::wait_for`]) et le fil des lots.
    changed: Condvar,
    /// Réveille la réception quand l'appelant a rattrapé son retard.
    drained: Notify,
    closing: Notify,
    commands: mpsc::UnboundedSender<Command>,
    log_size: usize,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

impl Session {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn id(&self) -> SessionId {
        self.id
    }

    pub fn state(&self) -> SessionState {
        self.lock().state
    }

    pub fn handshake(&self) -> Option<Handshake> {
        self.lock().handshake.clone()
    }

    pub fn error(&self) -> Option<CoreError> {
        self.lock().error.clone()
    }

    /// Événements encore en mémoire après le numéro `seq`.
    pub fn events_after(&self, seq: u32) -> Vec<Event> {
        let inner = self.lock();
        let start = inner.log.partition_point(|event| event.seq <= seq);
        inner.log.range(start..).cloned().collect()
    }

    pub fn last_seq(&self) -> u32 {
        self.lock().next_seq
    }

    /// Envoie et attend que le message soit parti ; rend son numéro. À n'appeler
    /// que hors du runtime.
    pub fn send(&self, message: OutMessage) -> Result<u32, CoreError> {
        let closed = || CoreError::new("realtime-not-open");
        if self.state() != SessionState::Open {
            return Err(closed());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.commands
            .send(Command::Send(message, tx))
            .map_err(|_| closed())?;
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(sent) => return sent,
                Err(RecvTimeoutError::Disconnected) => return Err(closed()),
                // La session finie ne répondra plus : jamais d'attente sans fin.
                Err(RecvTimeoutError::Timeout) if self.lock().finished => {
                    return rx.try_recv().unwrap_or_else(|_| Err(closed()));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Ferme la connexion, sans reconnexion.
    pub fn close(&self, code: u16, reason: &str) {
        let _ = self.commands.send(Command::Close(code, reason.to_owned()));
        self.closing.notify_one();
    }

    /// Attend l'ouverture. Une session ouverte puis finie sans erreur, comme un
    /// appel gRPC très court, compte comme ouverte.
    pub fn wait_open(
        &self,
        limit: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), CoreError> {
        let deadline = Instant::now() + limit;
        let mut inner = self.lock();
        loop {
            match inner.state {
                SessionState::Open => return Ok(()),
                SessionState::Closed if inner.handshake.is_some() => return Ok(()),
                state if state.is_over() => {
                    return Err(inner
                        .error
                        .clone()
                        .unwrap_or_else(|| CoreError::new("realtime-not-open")));
                }
                _ => {}
            }
            inner = self.pause(inner, deadline, cancelled)?;
        }
    }

    /// Premier événement après `after` accepté par `wanted`.
    pub fn wait_for(
        &self,
        after: u32,
        limit: Duration,
        cancelled: &dyn Fn() -> bool,
        mut wanted: impl FnMut(&Event) -> bool,
    ) -> Result<Event, CoreError> {
        let deadline = Instant::now() + limit;
        let mut seen = after;
        let mut inner = self.lock();
        loop {
            let start = inner.log.partition_point(|event| event.seq <= seen);
            if let Some(event) = inner.log.range(start..).find(|event| wanted(event)) {
                return Ok(event.clone());
            }
            seen = inner.next_seq.max(seen);
            if inner.finished {
                return Err(CoreError::new("realtime-not-open"));
            }
            inner = self.pause(inner, deadline, cancelled)?;
        }
    }

    fn pause<'a>(
        &self,
        inner: MutexGuard<'a, Inner>,
        deadline: Instant,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<MutexGuard<'a, Inner>, CoreError> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(CoreError::new("realtime-timeout"));
        }
        if cancelled() {
            return Err(CoreError::new("request-cancelled"));
        }
        let (inner, _) = self
            .changed
            .wait_timeout(inner, left.min(Duration::from_millis(50)))
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(inner)
    }

    /// Patiente tant que l'appelant n'a pas absorbé les messages déjà reçus :
    /// la mémoire reste bornée sans en perdre.
    async fn breathe(&self) {
        while self.lock().pending_events > MAX_PENDING {
            let drained = self.drained.notified();
            let _ = tokio::time::timeout(BATCH, drained).await;
        }
    }

    /// Ajoute au journal une remarque sur le message `seq` (délai dépassé…).
    pub fn note(&self, kind: &str, seq: u32) {
        let mut event = system(kind, String::new());
        event.reply_to = Some(seq);
        self.push(event);
    }

    /// Ajoute une erreur au journal sans fermer la session.
    pub fn system_error(&self, error: &CoreError) {
        self.push(system("error", error.to_string()));
    }

    fn set_state(&self, state: SessionState, attempt: u32, error: Option<CoreError>) {
        let mut inner = self.lock();
        inner.state = state;
        if error.is_some() {
            inner.error.clone_from(&error);
        }
        let handshake = inner.handshake.clone().map(Box::new);
        inner.pending.push(Update::State {
            state,
            attempt,
            handshake,
            error,
        });
        inner.finished = state.is_over();
        self.changed.notify_all();
    }

    fn push(&self, mut event: Event) -> u32 {
        let mut inner = self.lock();
        inner.next_seq += 1;
        event.seq = inner.next_seq;
        let seq = event.seq;
        inner.log_bytes += event.text.len();
        inner.log.push_back(event.clone());
        while inner.log.len() > self.log_size
            || (inner.log_bytes > MAX_LOG_BYTES && inner.log.len() > 1)
        {
            if let Some(old) = inner.log.pop_front() {
                inner.log_bytes -= old.text.len();
            }
        }
        inner.pending_events += 1;
        match inner.pending.last_mut() {
            Some(Update::Events { events }) => events.push(event),
            _ => inner.pending.push(Update::Events {
                events: vec![event],
            }),
        }
        self.changed.notify_all();
        seq
    }

    /// Fil des lots : remet à l'appelant ce qui s'est accumulé.
    fn deliver(&self, mut sink: impl FnMut(Vec<Update>)) {
        loop {
            let (batch, finished) = {
                let mut inner = self.lock();
                let idle = Instant::now() + IDLE;
                while inner.pending.is_empty() && !inner.finished {
                    let left = idle.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    (inner, _) = self
                        .changed
                        .wait_timeout(inner, left)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
                inner.pending_events = 0;
                (std::mem::take(&mut inner.pending), inner.finished)
            };
            self.drained.notify_waiters();
            sink(batch);
            if finished && self.lock().pending.is_empty() {
                return;
            }
            std::thread::sleep(BATCH);
        }
    }
}

/// Ce qu'un protocole signale, et les commandes qu'il reçoit.
pub(crate) struct Link {
    session: Arc<Session>,
    pub commands: mpsc::UnboundedReceiver<Command>,
    opened: bool,
}

fn system(kind: &str, text: String) -> Event {
    Event {
        seq: 0,
        direction: Direction::System,
        at: now_ms(),
        kind: kind.to_owned(),
        name: None,
        size: u32::try_from(text.len()).unwrap_or(u32::MAX),
        wire_size: None,
        text,
        binary: false,
        reply_to: None,
        latency_ms: None,
        detail: None,
    }
}

/// Contenu d'un événement.
pub(crate) enum Data<'a> {
    Text(String),
    Binary(&'a [u8]),
}

impl Link {
    pub fn opened(&mut self, handshake: Handshake) {
        self.opened = true;
        self.session.lock().handshake = Some(handshake);
        self.system("open", String::new());
        self.session.set_state(SessionState::Open, 0, None);
    }

    /// Complète ce qui n'était pas connu à l'ouverture (réponse gRPC) ; montré avec
    /// l'état suivant.
    pub fn handshake(&self, change: impl FnOnce(&mut Handshake)) {
        change(self.session.lock().handshake.get_or_insert_default());
    }

    pub fn event(&self, direction: Direction, kind: &str, data: Data<'_>) -> Event {
        Event::new(direction, kind, data)
    }

    pub fn push(&self, event: Event) -> u32 {
        self.session.push(event)
    }

    pub fn system(&self, kind: &str, text: String) -> u32 {
        self.push(system(kind, text))
    }

    /// [`Session::breathe`].
    pub async fn breathe(&self) {
        self.session.breathe().await;
    }
}

/// Envoi interrompu s'il est abandonné avant sa fin.
struct Abort<'a>(&'a HttpEngine, crate::http::ExecId);

impl Drop for Abort<'_> {
    fn drop(&mut self) {
        self.0.cancel(self.1);
    }
}

/// Requête HTTP attendue sans bloquer le runtime.
pub(crate) async fn fetch(
    http: &HttpEngine,
    request: ResolvedRequest,
) -> Result<(ResponseMeta, Vec<u8>), CoreError> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let id = http.send(request, move |event| {
        let _ = tx.send(event);
    });
    let _abort = Abort(http, id);
    loop {
        match rx.recv().await {
            Some(ExecEvent::Done { meta }) => {
                let body = http
                    .store()
                    .read(id, 0, u64::MAX)
                    .and_then(Result::ok)
                    .unwrap_or_default();
                http.store().remove(id);
                return Ok((meta, body));
            }
            Some(ExecEvent::Failed { error }) => return Err(error),
            Some(ExecEvent::Cancelled) | None => return Err(CoreError::new("request-cancelled")),
            Some(_) => {}
        }
    }
}

/// Handshake tiré d'une réponse HTTP.
pub(crate) fn handshake_of(
    meta: &ResponseMeta,
    request_headers: &[Header],
    body: &[u8],
) -> Handshake {
    Handshake {
        url: meta.url.clone(),
        status: meta.status,
        reason: meta.reason.clone(),
        request_headers: request_headers.to_vec(),
        headers: meta.headers.clone(),
        body: String::from_utf8_lossy(body).into_owned(),
        protocol: None,
        compressed: false,
        timings: meta.timings,
        remote_ip: meta.remote_ip.clone(),
    }
}

#[cfg(not(target_os = "wasi"))]
struct Runtime(tokio::runtime::Runtime);

#[cfg(not(target_os = "wasi"))]
impl Runtime {
    fn start() -> Self {
        Self(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("uf-realtime")
                .enable_all()
                .build()
                .expect("runtime temps réel"),
        )
    }

    fn handle(&self) -> &tokio::runtime::Handle {
        self.0.handle()
    }

    fn stop(self) {
        self.0.shutdown_timeout(Duration::from_millis(500));
    }
}

/// Le navigateur n'a que le runtime à un fil : un thread le fait tourner.
#[cfg(target_os = "wasi")]
struct Runtime {
    handle: tokio::runtime::Handle,
    /// Lâché : le thread s'arrête.
    _running: tokio::sync::oneshot::Sender<()>,
}

#[cfg(target_os = "wasi")]
impl Runtime {
    fn start() -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("runtime temps réel");
        let handle = runtime.handle().clone();
        let (running, stopped) = tokio::sync::oneshot::channel::<()>();
        std::thread::spawn(move || {
            let _ = runtime.block_on(stopped);
        });
        Self {
            handle,
            _running: running,
        }
    }

    fn handle(&self) -> &tokio::runtime::Handle {
        &self.handle
    }

    fn stop(self) {}
}

/// Sessions ouvertes et leur runtime.
pub struct RealtimeEngine {
    runtime: Option<Runtime>,
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    next: AtomicU32,
}

impl std::fmt::Debug for RealtimeEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RealtimeEngine").finish_non_exhaustive()
    }
}

impl RealtimeEngine {
    pub fn start() -> Self {
        Self {
            runtime: Some(Runtime::start()),
            sessions: Mutex::default(),
            next: AtomicU32::new(1),
        }
    }

    pub fn handle(&self) -> &tokio::runtime::Handle {
        self.runtime.as_ref().expect("runtime temps réel").handle()
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<SessionId, Arc<Session>>> {
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn session(&self, id: SessionId) -> Option<Arc<Session>> {
        self.sessions().get(&id).cloned()
    }

    /// Ouvre une session et rend la main aussitôt. `sink` reçoit les nouvelles
    /// par lots, depuis un fil qui lui est propre ; un lot vide marque le temps.
    pub(crate) fn open(
        &self,
        mut adapter: Box<dyn Adapter>,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        let (tx, rx) = mpsc::unbounded_channel();
        let session = Arc::new(Session {
            id: self.next.fetch_add(1, Ordering::Relaxed),
            inner: Mutex::new(Inner {
                state: SessionState::Connecting,
                handshake: None,
                error: None,
                log: VecDeque::new(),
                log_bytes: 0,
                next_seq: 0,
                pending: vec![Update::State {
                    state: SessionState::Connecting,
                    attempt: 0,
                    handshake: None,
                    error: None,
                }],
                pending_events: 0,
                finished: false,
            }),
            changed: Condvar::new(),
            drained: Notify::new(),
            closing: Notify::new(),
            commands: tx,
            log_size: options.log_size.max(1),
        });
        let mut sessions = self.sessions();
        // Les sessions finies ne servent plus qu'à relire leur journal.
        let over: Vec<SessionId> = sessions
            .iter()
            .filter(|(_, session)| session.state().is_over())
            .map(|(id, _)| *id)
            .collect();
        if over.len() > 32 {
            for id in over {
                sessions.remove(&id);
            }
        }
        sessions.insert(session.id, session.clone());
        drop(sessions);
        let mut link = Link {
            session: session.clone(),
            commands: rx,
            opened: false,
        };
        self.handle().spawn(async move {
            drive(adapter.as_mut(), &mut link, &options.reconnect).await;
        });
        let delivered = session.clone();
        let mut sink = sink;
        std::thread::Builder::new()
            .name("uf-realtime-log".into())
            .spawn(move || delivered.deliver(|batch| sink(&delivered, batch)))
            .expect("fil du journal temps réel");
        session
    }

    /// Ferme toutes les sessions (fermeture de l'application).
    pub fn close_all(&self) {
        for session in self.sessions().values() {
            session.close(1001, "");
        }
    }
}

impl Drop for RealtimeEngine {
    fn drop(&mut self) {
        self.close_all();
        if let Some(runtime) = self.runtime.take() {
            runtime.stop();
        }
    }
}

/// Vie d'une session : connexion, puis reconnexions permises.
async fn drive(adapter: &mut dyn Adapter, link: &mut Link, backoff: &Backoff) {
    let session = link.session.clone();
    let mut attempt = 0;
    loop {
        link.opened = false;
        let started = Instant::now();
        let outcome = tokio::select! {
            outcome = adapter.run(link) => Some(outcome),
            () = async {
                session.closing.notified().await;
                // Une connexion ouverte se ferme d'elle-même ; sinon on renonce.
                if session.state() == SessionState::Open {
                    tokio::time::sleep(CLOSE_GRACE).await;
                }
            } => None,
        };
        let Some(outcome) = outcome else {
            return session.set_state(SessionState::Closed, 0, None);
        };
        // Une connexion qui retombe aussitôt garde son compte : pas de boucle sans fin.
        if link.opened && started.elapsed() > STABLE {
            attempt = 0;
        }
        let (retry, wait, error) = match outcome {
            Ok(ended) => (ended.retry, ended.wait, None),
            Err(failure) => {
                if let Some(handshake) = failure.handshake {
                    session.lock().handshake = Some(*handshake);
                }
                link.system("error", failure.error.to_string());
                // Un premier échec est montré tel quel, sans insister.
                let first = !link.opened && attempt == 0;
                (failure.retry && !first, None, Some(failure.error))
            }
        };
        if !retry || !backoff.enabled || attempt >= backoff.max_attempts {
            let state = if error.is_some() {
                SessionState::Failed
            } else {
                SessionState::Closed
            };
            return session.set_state(state, 0, error);
        }
        attempt += 1;
        let wait = wait.unwrap_or_else(|| backoff.wait(attempt));
        link.system("reconnect", wait.as_millis().to_string());
        session.set_state(SessionState::Reconnecting, attempt, error);
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            tokio::select! {
                () = tokio::time::sleep_until(deadline) => break,
                command = link.commands.recv() => match command {
                    None | Some(Command::Close(..)) => {
                        return session.set_state(SessionState::Closed, 0, None);
                    }
                    Some(Command::Send(_, reply)) => {
                        let _ = reply.send(Err(CoreError::new("realtime-not-open")));
                    }
                },
            }
        }
    }
}
