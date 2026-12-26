//! Envoi HTTP : requête résolue, événements et réponse, communs à tous les
//! moteurs. Le réseau est celui de [`Backend`] : libcurl et HTTP/3
//! (`native.rs`), ou le navigateur (`web.rs`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::settings::RequestDefaults;

use crate::body::{BodySink, BodyStore, Destination, Kept, MAX_WHOLE};
use crate::codec::Codec;
use crate::incremental::{self, Parts};
use crate::inspect::{ConnectionInfo, Inspection, Inspections, Recorder, TlsInfo};
use crate::llm::{LlmReader, LlmReply, LlmSend};
use crate::name::file_name;
#[cfg(not(target_os = "wasi"))]
use crate::native::Backend;
use crate::proxy::SystemProxy;
use crate::realtime::sse::{self, SseEvent, SseParser};
use crate::realtime::{DEFAULT_MAX_MESSAGE, Data, Direction, Event};
#[cfg(target_os = "wasi")]
use crate::web::Backend;

/// Identifiant d'un envoi, unique pour la durée du moteur.
pub type ExecId = u32;

/// Intervalle minimal entre deux événements `Progress`.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);
/// Attente avant d'afficher un texte qui arrive par morceaux : une réponse courte
/// n'en a pas besoin. Le navigateur n'a pas d'horloge pour rattraper un reste.
const LIVE_AFTER: Duration = Duration::from_millis(if cfg!(target_os = "wasi") { 0 } else { 300 });
/// Texte gardé entre deux événements `Text`, en octets.
const LIVE_MAX: usize = 256 * 1024;
/// Seuil par défaut du body en mémoire (1 Mo).
const DEFAULT_MEMORY_MB: u32 = 1;

/// Header HTTP envoyé ou reçu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Header {
    pub name: String,
    pub value: String,
}

impl Header {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

/// Partie d'un body form-data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PartValue {
    Text(String),
    /// Fichier lu à l'envoi.
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormPart {
    pub name: String,
    pub value: PartValue,
    pub content_type: Option<String>,
}

/// Body prêt à envoyer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum RequestBody {
    #[default]
    None,
    Bytes(Vec<u8>),
    /// Fichier envoyé tel quel (binaire), lu en flux.
    File(PathBuf),
    Form(Vec<FormPart>),
}

/// Requête entièrement résolue (variables, auth, headers implicites) : il ne
/// reste qu'à la transmettre à libcurl.
#[derive(Debug, Clone)]
pub struct ResolvedRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: RequestBody,
    /// Réglages fusionnés ; un champ absent prend la valeur de libcurl.
    pub settings: RequestDefaults,
    /// CA supplémentaire (PEM), pour les tests.
    /// Autorités ajoutées à celles du système (PEM).
    pub ca_files: Vec<PathBuf>,
    /// Identifiants Digest à négocier par libcurl (vide sinon).
    pub digest: Option<crate::auth::DigestAuth>,
    /// Certificat client choisi par motif d'hôte (plan 29).
    pub client_cert: Option<ClientCert>,
    /// Proxy structuré (prioritaire sur `settings.proxy`).
    pub proxy: Option<uf_model::settings::ProxyConfig>,
    /// Particularités d'une réponse GraphQL (plan 45).
    pub graphql: Option<Box<GraphqlSend>>,
    /// Réécriture d'une réponse complète (enveloppe d'une réponse MTOM, plan 46).
    pub decode: Option<BodyDecoder>,
    /// Garder les octets échangés ([`HttpEngine::inspection`]), sans ces valeurs
    /// secrètes (plan 49).
    pub inspect: Option<Vec<String>>,
    /// Réponse d'un modèle de langage, à réunir (plan 50).
    pub llm: Option<LlmSend>,
    pub reception: Reception,
}

/// Façon de recevoir la réponse (plan 82). Par défaut, personne n'attend devant :
/// rien n'est demandé, et une réponse interrompue est perdue.
#[derive(Debug, Clone, Default)]
pub struct Reception {
    /// `timeoutMs` n'a pas été choisi : une fois les en-têtes reçus, il ne compte
    /// plus que le temps sans aucune donnée.
    pub idle: bool,
    /// Durée totale à ne pas dépasser, en plus de `timeoutMs`.
    pub deadline: Option<Duration>,
    /// Taille au-delà de laquelle la réception attend [`HttpEngine::accept`].
    pub ask_over: Option<u64>,
    /// Quelqu'un regarde : le texte arrive au fil de l'eau, et une réponse
    /// interrompue est gardée.
    pub attended: bool,
    /// Suite d'une réponse interrompue, posée par [`HttpEngine::unfinished`].
    pub after: Option<After>,
}

#[derive(Debug, Clone)]
/// Place d'une suite dans la réponse qu'elle complète.
pub struct After {
    store: BodyStore,
    id: ExecId,
    offset: u64,
}

/// `(Content-Type, body)` → body à garder à la place ; `None` : inchangé.
pub type BodyDecoder = fn(&str, &[u8]) -> Option<Vec<u8>>;

/// Envoi GraphQL : une réponse incrémentale est lue en flux et réunie.
#[derive(Debug, Clone, Default)]
pub struct GraphqlSend {
    /// Requête complète, envoyée à la place si le serveur ne connaît pas
    /// l'empreinte de la requête persistée.
    pub fallback: Option<ResolvedRequest>,
}

/// Certificat client résolu (PEM ou PKCS#12).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClientCert {
    pub cert: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub pfx: Option<PathBuf>,
    pub passphrase: Option<String>,
}

/// Temps écoulés depuis le début de l'envoi, en millisecondes.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Timings {
    pub namelookup: f64,
    pub connect: f64,
    pub appconnect: f64,
    pub pretransfer: f64,
    pub starttransfer: f64,
    pub total: f64,
}

/// Réponse qui n'est pas arrivée en entier.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Interruption {
    /// Cause ; `None` : arrêtée par l'utilisateur.
    pub error: Option<CoreError>,
    /// Taille annoncée du body.
    pub expected: Option<f64>,
    /// La suite peut être demandée ([`HttpEngine::unfinished`]).
    pub resumable: bool,
}

/// Réponse terminée ; le body se lit dans le [`BodyStore`] avec l'`ExecId`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ResponseMeta {
    pub status: u16,
    pub reason: String,
    /// `HTTP/1.1`, `HTTP/2`…
    pub version: String,
    pub headers: Vec<Header>,
    /// Taille du body reçu (décompressé), en octets.
    pub size: f64,
    pub timings: Timings,
    pub remote_ip: Option<String>,
    /// URL finale, après redirections.
    pub url: String,
    pub redirects: u32,
    /// Body écrit sur disque (au-delà de `maxResponseInMemoryMb`).
    pub on_disk: bool,
    /// Taille du body sur le fil quand il a été décompressé (`None` sans codage).
    pub compressed_size: Option<f64>,
    /// Tous les `Set-Cookie` reçus, redirections comprises (plan 19).
    pub set_cookies: Vec<Header>,
    /// Reçue en HTTPS sans vérifier le certificat (`verifyTls: false`, plan 29).
    pub tls_unverified: bool,
    /// Réponse réunie d'un modèle de langage (plan 50).
    pub llm: Option<Box<LlmReply>>,
    /// Nom proposé pour l'enregistrer (plan 82).
    pub file_name: String,
    /// Fichier où elle a été écrite directement ; le [`BodyStore`] ne l'a pas.
    pub saved: Option<String>,
    pub partial: Option<Interruption>,
    /// La suite était demandée, mais le serveur a tout renvoyé depuis le début.
    pub restarted: bool,
}

/// Événement d'un envoi, dans l'ordre où il survient.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
// Un événement à la fois, jamais gardé en nombre : la taille de `Done` ne pèse pas.
#[allow(clippy::large_enum_variant)]
pub enum ExecEvent {
    Dns {
        ms: f64,
    },
    Connected {
        ms: f64,
    },
    Tls {
        ms: f64,
    },
    Headers {
        status: u16,
        version: String,
        headers: Vec<Header>,
    },
    /// Événements reçus d'une réponse `text/event-stream` (plan 43) ; le body
    /// est aussi gardé. Ou parties d'une réponse GraphQL incrémentale (plan 45),
    /// réunies dans le body. Ou morceaux d'une réponse LLM (plan 50).
    Stream {
        events: Vec<crate::realtime::Event>,
        /// Texte ajouté à la réponse d'un modèle ; vide hors d'une requête LLM.
        text: String,
    },
    Progress {
        down: f64,
        up: f64,
        /// Taille annoncée, début déjà reçu compris.
        total: Option<f64>,
    },
    /// Gros fichier : la réception attend [`HttpEngine::accept`] ou une annulation.
    Large {
        name: String,
        kind: String,
        size: Option<f64>,
        received: f64,
    },
    /// Suite d'un texte de longueur inconnue, dont seule la fin compte à l'écran.
    Text {
        text: String,
    },
    Done {
        meta: ResponseMeta,
    },
    Failed {
        error: CoreError,
    },
    Cancelled,
}

pub(crate) type Sink = Box<dyn Fn(ExecEvent) + Send>;

/// Reçoit un flux d'événements au fil de l'eau. `false` : appelant débordé, le
/// morceau est refusé et la réception s'arrête jusqu'à [`HttpEngine::resume`].
type Tap = Box<dyn FnMut(&[u8]) -> bool + Send>;

/// Lecture en continu d'une réponse `text/event-stream`.
pub(crate) struct Live {
    tap: Tap,
    /// Garder aussi le body dans le [`BodyStore`].
    keep: bool,
    /// Toute réponse passe par `tap`, et pas seulement un flux d'événements.
    all: bool,
    /// La réponse en cours passe par `tap`.
    active: bool,
}

/// Temps accordé à un envoi. Une réception en pause ne le consomme pas.
#[derive(Debug, Clone)]
pub(crate) struct Clock(Arc<Mutex<Times>>);

#[derive(Debug)]
struct Times {
    /// Durée totale, depuis `begun`.
    total: Option<Duration>,
    /// Durée sans rien recevoir, depuis `last`.
    idle: Option<Duration>,
    begun: Instant,
    last: Instant,
    paused: Option<Instant>,
    /// Temps passé en pause.
    waited: Duration,
}

impl Clock {
    fn new(request: &ResolvedRequest) -> Self {
        let limit = request
            .settings
            .timeout_ms
            .filter(|ms| *ms > 0)
            .map(Duration::from_millis);
        let (total, idle) = if request.reception.idle {
            (None, limit)
        } else {
            (limit, None)
        };
        let now = Instant::now();
        Self(Arc::new(Mutex::new(Times {
            total: total.into_iter().chain(request.reception.deadline).min(),
            idle,
            begun: now,
            last: now,
            paused: None,
            waited: Duration::ZERO,
        })))
    }

    fn times(&self) -> MutexGuard<'_, Times> {
        self.0.lock().expect("verrou")
    }

    /// Temps restant, `None` sans limite ou en pause ; zéro : délai dépassé.
    pub fn left(&self) -> Option<Duration> {
        let times = self.times();
        if times.paused.is_some() {
            return None;
        }
        let of = |limit: Option<Duration>, since: Instant| {
            limit.map(|limit| limit.saturating_sub(since.elapsed()))
        };
        of(times.total, times.begun)
            .into_iter()
            .chain(of(times.idle, times.last))
            .min()
    }

    pub fn expired(&self) -> bool {
        self.left() == Some(Duration::ZERO)
    }

    fn pause(&self) {
        self.times().paused.get_or_insert_with(Instant::now);
    }

    /// Le serveur a répondu quelque chose.
    fn alive(&self) {
        let mut times = self.times();
        if let Some(paused) = times.paused.take() {
            let waited = paused.elapsed();
            times.begun += waited;
            times.waited += waited;
        }
        times.last = Instant::now();
    }
}

/// Texte de longueur inconnue, montré pendant qu'il arrive.
struct LiveText {
    pending: Vec<u8>,
    next: Instant,
}

impl LiveText {
    fn new() -> Self {
        Self {
            pending: Vec::new(),
            next: Instant::now() + LIVE_AFTER,
        }
    }

    fn push(&mut self, data: &[u8]) {
        self.pending.extend_from_slice(data);
        if self.pending.len() > LIVE_MAX {
            self.pending.drain(..self.pending.len() - LIVE_MAX);
        }
    }

    /// Texte à montrer maintenant ; un caractère coupé attend sa suite.
    fn due(&mut self) -> Option<String> {
        if self.pending.is_empty() || Instant::now() < self.next {
            return None;
        }
        self.next = Instant::now() + PROGRESS_EVERY;
        let whole = match std::str::from_utf8(&self.pending) {
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            _ => self.pending.len(),
        };
        let rest = self.pending.split_off(whole);
        let text = String::from_utf8_lossy(&self.pending).into_owned();
        self.pending = rest;
        (!text.is_empty()).then_some(text)
    }
}

/// Où en est la question posée avant un gros fichier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    /// Rien à demander, ou réponse déjà acceptée.
    Open,
    Over(u64),
    Asked,
}

/// Réponse `text/event-stream` lisible au fil de l'eau (non compressée).
pub fn is_event_stream(status: u16, headers: &[Header]) -> bool {
    let value = |name: &str| {
        headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.trim().to_ascii_lowercase())
    };
    (200..300).contains(&status)
        && value("content-type").is_some_and(|v| v.starts_with("text/event-stream"))
        && content_encoding(headers).is_none()
        && value("content-encoding").is_none_or(|v| v.is_empty() || v == "identity")
}

/// Moteur HTTP partagé par toute l'application.
pub struct HttpEngine {
    backend: Backend,
    next: AtomicU32,
    store: BodyStore,
    inspections: Inspections,
}

impl std::fmt::Debug for HttpEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpEngine").finish_non_exhaustive()
    }
}

impl HttpEngine {
    /// Démarre le moteur de la plateforme.
    pub fn start() -> Self {
        crate::body::sweep();
        let store = BodyStore::default();
        let inspections = Inspections::default();
        Self {
            backend: Backend::start(store.clone(), inspections.clone()),
            next: AtomicU32::new(1),
            store,
            inspections,
        }
    }

    /// Bodies des réponses terminées.
    pub fn store(&self) -> &BodyStore {
        &self.store
    }

    /// Ce qui s'est passé sur le réseau pendant l'envoi `id`, s'il l'avait demandé.
    pub fn inspection(&self, id: ExecId) -> Option<Inspection> {
        self.inspections.get(id)
    }

    /// Lance l'envoi et rend la main aussitôt ; les événements arrivent sur `sink`
    /// (depuis le thread du moteur), le dernier étant `Done`, `Failed` ou `Cancelled`.
    pub fn send(
        &self,
        request: ResolvedRequest,
        sink: impl Fn(ExecEvent) + Send + 'static,
    ) -> ExecId {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.backend.send(id, request, Box::new(sink), None);
        id
    }

    /// Renvoie sous l'identifiant d'un envoi terminé : sa réponse est remplacée.
    /// Sert au renvoi unique après un 401 (plan 28).
    pub fn resend(
        &self,
        id: ExecId,
        request: ResolvedRequest,
        sink: impl Fn(ExecEvent) + Send + 'static,
    ) {
        self.store.remove(id);
        self.backend.send(id, request, Box::new(sink), None);
    }

    /// Comme [`send`](Self::send) ; si la réponse est un flux d'événements, ses
    /// octets passent aussi par `tap`, au fil de l'eau. Sans `keep`, ils ne sont
    /// pas gardés : un flux peut ne jamais finir.
    pub fn stream(
        &self,
        request: ResolvedRequest,
        keep: bool,
        sink: impl Fn(ExecEvent) + Send + 'static,
        tap: impl FnMut(&[u8]) -> bool + Send + 'static,
    ) -> ExecId {
        self.tapped(request, sink, tap, keep, false)
    }

    /// Comme [`stream`](Self::stream), pour toute réponse : aucune n'est gardée,
    /// quelle que soit sa taille.
    pub fn relay(
        &self,
        request: ResolvedRequest,
        sink: impl Fn(ExecEvent) + Send + 'static,
        tap: impl FnMut(&[u8]) -> bool + Send + 'static,
    ) -> ExecId {
        self.tapped(request, sink, tap, false, true)
    }

    fn tapped(
        &self,
        request: ResolvedRequest,
        sink: impl Fn(ExecEvent) + Send + 'static,
        tap: impl FnMut(&[u8]) -> bool + Send + 'static,
        keep: bool,
        all: bool,
    ) -> ExecId {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let live = Live {
            tap: Box::new(tap),
            keep,
            all,
            active: false,
        };
        self.backend.send(id, request, Box::new(sink), Some(live));
        id
    }

    /// Répond à [`ExecEvent::Large`] : la suite est reçue, dans le fichier choisi
    /// s'il y en a un.
    pub fn accept(&self, id: ExecId, destination: Option<Destination>) {
        self.backend.accept(id, destination);
    }

    /// Requête qui demande la suite d'une réponse interrompue. Si le serveur ne sait
    /// pas la donner, il renvoie tout : `ask_over` s'applique alors de nouveau.
    pub fn unfinished(&self, id: ExecId) -> Option<ResolvedRequest> {
        let mut request = self.store.unfinished(id)?;
        let offset = self.store.len(id)?;
        request
            .headers
            .push(Header::new("Range", format!("bytes={offset}-")));
        request.reception.after = Some(After {
            store: self.store.clone(),
            id,
            offset,
        });
        Some(request)
    }

    /// Reprend une réception que `tap` avait suspendue.
    pub fn resume(&self, id: ExecId) {
        self.backend.resume(id);
    }

    /// Interrompt l'envoi `id` (sans effet s'il est terminé).
    pub fn cancel(&self, id: ExecId) {
        self.backend.cancel(id);
    }
}

/// Événements d'un flux, numérotés.
#[derive(Default)]
struct SseReader {
    parser: SseParser,
    seq: u32,
    /// Un événement démesuré : le flux n'est plus lu, son body reste gardé.
    stopped: bool,
}

impl SseReader {
    fn read(&mut self, data: &[u8]) -> Vec<Event> {
        if self.stopped {
            return Vec::new();
        }
        let mut out = Vec::new();
        for event in self.parser.push(data) {
            if let SseEvent::Message { event, data, id } = event {
                self.seq += 1;
                let mut line = sse::message(event, data, &id);
                line.seq = self.seq;
                out.push(line);
            }
        }
        self.stopped = self.parser.held() > DEFAULT_MAX_MESSAGE;
        out
    }
}

/// Parties d'une réponse GraphQL incrémentale.
struct PartsReader {
    parts: Parts,
    seq: u32,
    stopped: bool,
}

impl PartsReader {
    fn read(&mut self, data: &[u8]) -> Vec<Event> {
        if self.stopped {
            return Vec::new();
        }
        let mut out = Vec::new();
        for part in self.parts.push(data) {
            self.seq += 1;
            let text = String::from_utf8_lossy(&part).trim().to_owned();
            let mut line = Event::new(Direction::Received, "event", Data::Text(text));
            line.seq = self.seq;
            out.push(line);
        }
        self.stopped = self.parts.held() > DEFAULT_MAX_MESSAGE;
        out
    }
}

/// Un document JSON par ligne (Ollama).
#[derive(Default)]
struct LinesReader {
    line: Vec<u8>,
    seq: u32,
    stopped: bool,
}

impl LinesReader {
    fn read(&mut self, data: &[u8]) -> Vec<Event> {
        if self.stopped {
            return Vec::new();
        }
        self.line.extend_from_slice(data);
        let mut out = Vec::new();
        if let Some(end) = self.line.iter().rposition(|byte| *byte == b'\n') {
            let rest = self.line.split_off(end + 1);
            for line in String::from_utf8_lossy(&self.line).lines() {
                if line.trim().is_empty() {
                    continue;
                }
                self.seq += 1;
                let mut event =
                    Event::new(Direction::Received, "event", Data::Text(line.to_owned()));
                event.seq = self.seq;
                out.push(event);
            }
            self.line = rest;
        }
        self.stopped = self.line.len() > DEFAULT_MAX_MESSAGE;
        out
    }
}

/// Flux lu au fil de l'eau, selon le type de la réponse.
enum StreamReader {
    Sse(SseReader),
    Parts(PartsReader),
    Lines(LinesReader),
}

impl StreamReader {
    fn of(status: u16, headers: &[Header], graphql: bool, llm: bool, lines: bool) -> Option<Self> {
        if is_event_stream(status, headers) {
            return Some(StreamReader::Sse(SseReader::default()));
        }
        if content_encoding(headers).is_some() {
            return None;
        }
        if (llm || lines) && content_type(headers).is_some_and(is_lines) {
            return Some(StreamReader::Lines(LinesReader::default()));
        }
        if !graphql {
            return None;
        }
        Some(StreamReader::Parts(PartsReader {
            parts: Parts::new(&incremental_boundary(headers)?),
            seq: 0,
            stopped: false,
        }))
    }

    fn read(&mut self, data: &[u8]) -> Vec<Event> {
        match self {
            StreamReader::Sse(reader) => reader.read(data),
            StreamReader::Parts(reader) => reader.read(data),
            StreamReader::Lines(reader) => reader.read(data),
        }
    }
}

fn content_type(headers: &[Header]) -> Option<&str> {
    headers
        .iter()
        .rev()
        .find(|header| header.name.eq_ignore_ascii_case("content-type"))
        .map(|header| header.value.as_str())
}

/// Un document JSON par ligne.
fn is_lines(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    ["ndjson", "jsonl", "stream+json", "jsonlines"]
        .iter()
        .any(|known| kind.contains(known))
}

fn is_text(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    kind.starts_with("text/")
        || ["json", "xml", "yaml", "javascript"]
            .iter()
            .any(|known| kind.contains(known))
}

/// Validateur d'une reprise : sans lui, la suite pourrait être celle d'un autre
/// fichier (RFC 9110, §13.1.5). Un `ETag` faible ne le permet pas.
fn validator(headers: &[Header]) -> Option<&str> {
    let of = |name: &str| {
        headers
            .iter()
            .rev()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value.trim())
    };
    if of("accept-ranges").is_some_and(|value| value.eq_ignore_ascii_case("none")) {
        return None;
    }
    of("etag").filter(|tag| tag.starts_with('"')).or_else(|| {
        // Le navigateur cache la compression, dont dépend la position demandée.
        of("last-modified").filter(|date| !date.is_empty() && !cfg!(target_os = "wasi"))
    })
}

fn incremental_boundary(headers: &[Header]) -> Option<String> {
    incremental::boundary(content_type(headers)?)
}

/// Requête complète d'une requête persistée, et le proxy du premier envoi.
#[derive(Default)]
pub(crate) struct GraphqlTransfer {
    pub fallback: Option<(ResolvedRequest, Option<SystemProxy>)>,
}

/// Suite à donner à un morceau reçu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Received {
    Taken,
    /// Refusé : à représenter après [`HttpEngine::resume`].
    Pause,
    /// Body impossible à garder ; l'erreur est notée.
    Stop,
}

/// Réponse en cours de réception, alimentée par le moteur qui la transporte.
pub(crate) struct Transfer {
    pub sink: Sink,
    pub live: Option<Live>,
    /// Lecture d'un flux d'événements reçu par un envoi ordinaire.
    events: Option<StreamReader>,
    pub graphql: Option<GraphqlTransfer>,
    llm: Option<(LlmSend, LlmReader)>,
    decode: Option<BodyDecoder>,
    body: Option<BodySink>,
    pub recorder: Option<Recorder>,
    pub status: u16,
    pub reason: String,
    version: String,
    pub headers: Vec<Header>,
    redirects: u32,
    write_error: Option<CoreError>,
    last_progress: Instant,
    /// Phases déjà signalées : 1 DNS, 2 connexion, 3 TLS.
    phase: u8,
    pub https: bool,
    verify: bool,
    decompress: bool,
    codec: Option<Codec>,
    /// Octets reçus, avant décompression.
    raw: u64,
    /// Décompressé, mais refusé par `tap`.
    held: Option<Vec<u8>>,
    limit: u64,
    pub set_cookies: Vec<Header>,
    pub clock: Clock,
    gate: Gate,
    attended: bool,
    text: Option<LiveText>,
    after: Option<After>,
    /// Début déjà reçu par l'envoi que celui-ci poursuit.
    already: u64,
    restarted: bool,
    /// Requête d'origine d'un `GET`, pour en demander la suite.
    origin: Option<Box<ResolvedRequest>>,
    id: ExecId,
    url: String,
}

impl Transfer {
    pub fn new(
        id: ExecId,
        req: &mut ResolvedRequest,
        proxy: Option<SystemProxy>,
        sink: Sink,
        live: Option<Live>,
    ) -> Self {
        let graphql = req.graphql.take().map(|graphql| GraphqlTransfer {
            fallback: graphql.fallback.map(|full| (full, proxy)),
        });
        let limit = u64::from(
            req.settings
                .max_response_in_memory_mb
                .unwrap_or(DEFAULT_MEMORY_MB),
        ) * 1024
            * 1024;
        let origin = (req.reception.attended
            && req.method.trim().eq_ignore_ascii_case("get")
            && req.body == RequestBody::None)
            .then(|| Box::new(req.clone()));
        Self {
            clock: Clock::new(req),
            gate: req.reception.ask_over.map_or(Gate::Open, Gate::Over),
            attended: req.reception.attended,
            text: None,
            after: req.reception.after.take(),
            already: 0,
            restarted: false,
            origin,
            id,
            url: req.url.clone(),
            codec: None,
            raw: 0,
            held: None,
            sink,
            live,
            events: None,
            graphql,
            llm: req.llm.map(|send| (send, LlmReader::default())),
            decode: req.decode,
            body: Some(BodySink::new(id, limit)),
            recorder: req.inspect.clone().map(Recorder::new),
            status: 0,
            reason: String::new(),
            version: String::new(),
            headers: Vec::new(),
            redirects: 0,
            write_error: None,
            last_progress: Instant::now(),
            phase: 0,
            https: req
                .url
                .get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("https://")),
            verify: req.settings.verify_tls.unwrap_or(true),
            decompress: req.settings.decompress.unwrap_or(true),
            limit,
            set_cookies: Vec::new(),
        }
    }

    /// Suite du body.
    pub fn receive(&mut self, data: &[u8]) -> Received {
        self.clock.alive();
        let received = self.take_in(data);
        if received == Received::Pause {
            self.clock.pause();
        }
        received
    }

    fn take_in(&mut self, data: &[u8]) -> Received {
        if self.write_error.is_some() {
            return Received::Stop;
        }
        if self.ask(data.len() as u64) {
            return Received::Pause;
        }
        let decoded = match (self.held.take(), self.codec.as_mut()) {
            (Some(held), _) => Ok(Some(held)),
            (None, Some(codec)) => codec.push(data).map(Some),
            (None, None) => Ok(None),
        };
        let taken = match &decoded {
            Ok(decoded) => self.deliver(decoded.as_deref().unwrap_or(data)),
            Err(error) => {
                self.write_error = Some(error.clone());
                Received::Stop
            }
        };
        match taken {
            Received::Pause => self.held = decoded.ok().flatten(),
            Received::Taken => self.raw += data.len() as u64,
            Received::Stop => {}
        }
        taken
    }

    /// Vrai s'il faut attendre une réponse avant de recevoir la suite.
    fn ask(&mut self, more: u64) -> bool {
        let limit = match self.gate {
            Gate::Asked => return true,
            Gate::Over(limit) if (200..300).contains(&self.status) => limit,
            _ => return false,
        };
        let size = self.expected();
        let received = self.body.as_ref().map_or(0, BodySink::len);
        if limit > 0 && size.unwrap_or(0).max(received + more) <= limit {
            return false;
        }
        self.gate = Gate::Asked;
        (self.sink)(ExecEvent::Large {
            name: file_name(&self.headers, &self.url),
            kind: content_type(&self.headers).unwrap_or_default().to_owned(),
            size: size.map(|size| size as f64),
            received: received as f64,
        });
        true
    }

    /// Réponse à la question ; la réception est à reprendre.
    pub fn accept(&mut self, destination: Option<Destination>) {
        self.gate = Gate::Open;
        if let (Some(destination), Some(body)) = (destination, self.body.as_mut())
            && let Err(e) = body.divert(destination)
        {
            self.write_error = Some(write_failed(&e));
        }
    }

    /// Taille annoncée du body, début déjà reçu compris.
    fn expected(&self) -> Option<u64> {
        let length = self
            .headers
            .iter()
            .rev()
            .find(|header| header.name.eq_ignore_ascii_case("content-length"))?;
        Some(self.already + length.value.trim().parse::<u64>().ok()?)
    }

    fn deliver(&mut self, data: &[u8]) -> Received {
        if let Some(live) = self.live.as_mut().filter(|live| live.active) {
            if !data.is_empty() && !(live.tap)(data) {
                return Received::Pause;
            }
            if !live.keep {
                return Received::Taken;
            }
        }
        if let Some(reader) = self.events.as_mut() {
            let events = reader.read(data);
            if !events.is_empty() {
                let text = self.llm.as_mut().map_or_else(String::new, |(_, reader)| {
                    events
                        .iter()
                        .map(|event| reader.push(&event.text))
                        .collect()
                });
                (self.sink)(ExecEvent::Stream { events, text });
            }
        }
        if let Some(text) = self.text.as_mut() {
            text.push(data);
            self.tick();
        }
        let Some(body) = self.body.as_mut() else {
            return Received::Taken;
        };
        match body.write(data) {
            Ok(()) => Received::Taken,
            Err(e) => {
                self.write_error = Some(write_failed(&e));
                Received::Stop
            }
        }
    }

    /// À appeler de temps en temps : montre le texte resté en attente.
    pub fn tick(&mut self) {
        if let Some(text) = self.text.as_mut().and_then(LiveText::due) {
            (self.sink)(ExecEvent::Text { text });
        }
    }

    /// Délai dépassé, avec ce qui était arrivé.
    pub fn timed_out(&self) -> CoreError {
        let received = self.body.as_ref().map_or(0, BodySink::len).max(self.raw);
        CoreError::new("http-timeout").arg("received", received)
    }

    /// Ligne d'en-tête ; une ligne vide les termine.
    pub fn header(&mut self, data: &[u8]) {
        let line = String::from_utf8_lossy(data);
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(rest) = line.strip_prefix("HTTP/") {
            let mut parts = rest.splitn(3, ' ');
            let version = parts.next().unwrap_or_default();
            if !self.version.is_empty() && (300..400).contains(&self.status) {
                self.redirects += 1;
            }
            self.version = format!("HTTP/{version}");
            self.status = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            self.reason = parts.next().unwrap_or_default().to_owned();
            self.headers.clear();
        } else if line.is_empty() {
            self.headed();
        } else if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("set-cookie") {
                self.set_cookies
                    .push(Header::new("Set-Cookie", value.trim()));
            }
            self.headers.push(Header::new(name.trim(), value.trim()));
        }
    }

    /// En-têtes complets : choisit comment lire la suite, et prévient.
    pub fn headed(&mut self) {
        self.clock.alive();
        if self.status < 200 {
            return;
        }
        self.codec = None;
        if self.decompress
            && let Some(encoding) = content_encoding(&self.headers)
        {
            match Codec::new(&encoding) {
                Ok(codec) => self.codec = Some(codec),
                Err(error) => self.write_error = Some(error),
            }
        }
        // Une redirection suivie a ses propres en-têtes : la suite est à la dernière.
        if !matches!(self.status, 301 | 302 | 303 | 307 | 308)
            && let Some(after) = self.after.take()
        {
            self.follow_on(&after);
        }
        let stream = is_event_stream(self.status, &self.headers);
        let unknown = self.attended && self.expected().is_none();
        match self.live.as_mut() {
            Some(live) => live.active = live.all || stream,
            None => {
                self.events = StreamReader::of(
                    self.status,
                    &self.headers,
                    self.graphql.is_some(),
                    self.llm.is_some(),
                    unknown,
                );
            }
        }
        self.text = (unknown
            && self.events.is_none()
            && self.llm.is_none()
            && content_type(&self.headers).is_some_and(is_text))
        .then(LiveText::new);
        (self.sink)(ExecEvent::Headers {
            status: self.status,
            version: self.version.clone(),
            headers: self.headers.clone(),
        });
    }

    /// Réponse à une demande de suite.
    fn follow_on(&mut self, after: &After) {
        let refused = |status: u16| CoreError::new("http-resume-refused").arg("status", status);
        match self.status {
            206 => {
                // Le navigateur ne montre pas toujours cet en-tête ; `If-Range` suffit.
                let start = self
                    .headers
                    .iter()
                    .find(|header| header.name.eq_ignore_ascii_case("content-range"))
                    .map(|header| {
                        let range = header.value.trim().strip_prefix("bytes ")?;
                        range.split('-').next()?.trim().parse::<u64>().ok()
                    });
                if start.is_some_and(|start| start != Some(after.offset)) || self.codec.is_some() {
                    self.write_error = Some(refused(206));
                    return;
                }
                match BodySink::again(self.id, self.limit, &after.store, after.id) {
                    Ok(body) => {
                        self.already = body.len();
                        self.body = Some(body);
                    }
                    Err(e) => self.write_error = Some(write_failed(&e)),
                }
            }
            200 => self.restarted = true,
            status => self.write_error = Some(refused(status)),
        }
    }

    /// Ne garde rien de l'échange : une poignée au repos peut durer.
    pub fn clear(&mut self) {
        self.sink = Box::new(|_| {});
        self.live = None;
        self.events = None;
        self.graphql = None;
        self.body = None;
        self.recorder = None;
        self.codec = None;
        self.held = None;
        self.text = None;
        self.origin = None;
        self.headers.clear();
        self.set_cookies.clear();
    }

    /// Octets reçus et envoyés jusqu'ici.
    pub fn progress(&mut self, down: f64, up: f64) {
        // En attente d'une réponse, rien n'avance.
        if self.gate != Gate::Asked && self.last_progress.elapsed() >= PROGRESS_EVERY {
            self.last_progress = Instant::now();
            let total = self.expected().map(|total| total as f64);
            let down = down + self.already as f64;
            (self.sink)(ExecEvent::Progress { down, up, total });
        }
    }
}

fn write_failed(e: &std::io::Error) -> CoreError {
    CoreError::new("http-body-write").arg("message", e.to_string())
}

pub(crate) fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

pub(crate) fn body_file_error(path: &std::path::Path, e: &std::io::Error) -> CoreError {
    CoreError::new("http-body-file")
        .arg("path", path.display().to_string())
        .arg("message", e.to_string())
}

/// Vrai si le serveur ne connaît pas encore la requête persistée.
fn persisted_unknown(store: &BodyStore, id: ExecId) -> bool {
    const LIMIT: u64 = 64 * 1024;
    store.len(id).is_some_and(|len| len <= LIMIT)
        && store
            .read(id, 0, LIMIT)
            .and_then(Result::ok)
            .is_some_and(|body| {
                let text = String::from_utf8_lossy(&body);
                text.contains("PersistedQueryNotFound")
                    || text.contains("PERSISTED_QUERY_NOT_FOUND")
            })
}

/// Signale DNS, connexion et TLS dès que libcurl les a mesurés.
pub(crate) fn report_phases(transfer: &mut Transfer, steps: [Option<Duration>; 3]) {
    for (i, time) in steps.into_iter().enumerate() {
        let step = i as u8 + 1;
        if transfer.phase >= step || (step == 3 && !transfer.https) {
            continue;
        }
        let Some(time) = time.filter(|t| !t.is_zero()) else {
            break;
        };
        transfer.phase = step;
        let ms = ms(time);
        (transfer.sink)(match step {
            1 => ExecEvent::Dns { ms },
            2 => ExecEvent::Connected { ms },
            _ => ExecEvent::Tls { ms },
        });
    }
}

/// Mesures d'un échange, quel que soit le moteur.
#[derive(Debug, Default)]
pub(crate) struct Measured {
    pub timings: Timings,
    pub remote_ip: Option<String>,
    pub url: String,
    pub redirects: u32,
    pub connection: ConnectionInfo,
    pub tls: Option<TlsInfo>,
}

/// Requête complète à renvoyer, et le proxy du premier envoi.
pub(crate) type Resend = (ResolvedRequest, Option<SystemProxy>);

/// Fin d'un échange : range le body et compose le dernier événement. `Err(None)` :
/// arrêté par l'utilisateur. Avec une requête à renvoyer, l'événement est à ignorer.
pub(crate) fn conclude(
    id: ExecId,
    transfer: &mut Transfer,
    result: Result<(), Option<CoreError>>,
    measured: Measured,
    store: &BodyStore,
) -> (ExecEvent, Option<Resend>) {
    let result = result.and_then(|()| finish_decoding(transfer).map_err(Some));
    let started = transfer.attended && transfer.body.as_ref().is_some_and(|body| body.len() > 0);
    let interrupted = match (transfer.write_error.take(), result) {
        (Some(error), _) => return (ExecEvent::Failed { error }, None),
        (None, Ok(())) => None,
        (None, Err(error)) if started => Some(error),
        (None, Err(Some(error))) => return (ExecEvent::Failed { error }, None),
        (None, Err(None)) => return (ExecEvent::Cancelled, None),
    };
    let meta = match arrived(id, transfer, interrupted, measured, store) {
        Ok(meta) => meta,
        Err(error) => return (ExecEvent::Failed { error }, None),
    };
    let fallback = transfer.graphql.take().and_then(|graphql| graphql.fallback);
    if meta.partial.is_none()
        && let Some(full) = fallback
        && persisted_unknown(store, id)
    {
        store.remove(id);
        transfer.set_cookies.clone_from(&meta.set_cookies);
        return (ExecEvent::Done { meta }, Some(full));
    }
    (ExecEvent::Done { meta }, None)
}

/// Fin de la décompression : un flux coupé est une erreur.
fn finish_decoding(transfer: &mut Transfer) -> Result<(), CoreError> {
    // Une réponse sans body (`HEAD`, 304) annonce parfois une compression.
    let Some(mut codec) = transfer.codec.take().filter(|_| transfer.raw > 0) else {
        return Ok(());
    };
    let rest = codec.finish()?;
    if let Some(live) = transfer.live.as_mut().filter(|live| live.active)
        && !rest.is_empty()
    {
        (live.tap)(&rest);
    }
    match transfer.body.as_mut() {
        Some(body) => body.write(&rest).map_err(|e| write_failed(&e)),
        None => Ok(()),
    }
}

/// Range le body reçu ; `interrupted` : ce qui l'a coupé, `None` s'il est complet.
fn arrived(
    id: ExecId,
    transfer: &mut Transfer,
    interrupted: Option<Option<CoreError>>,
    measured: Measured,
    store: &BodyStore,
) -> Result<ResponseMeta, CoreError> {
    let Measured {
        mut timings,
        remote_ip,
        url,
        redirects,
        ..
    } = measured;
    let waited = ms(transfer.clock.times().waited);
    timings.total = (timings.total - waited).max(timings.starttransfer);
    let body = transfer.body.take().expect("body");
    let mut size = body.len();
    let kept = if interrupted.is_some() {
        body.keep(store)?
    } else {
        body.finish(store)?
    };
    let mut on_disk = kept == Kept::Disk;
    let encoded = transfer.decompress && content_encoding(&transfer.headers).is_some();
    let whole = interrupted.is_none() && size <= MAX_WHOLE && !matches!(kept, Kept::Saved(_));
    // Une réponse incrémentale devient la réponse complète.
    if whole
        && transfer.graphql.is_some()
        && let Some(boundary) = incremental_boundary(&transfer.headers)
        && let Some(Ok(parts)) = store.read(id, 0, size)
        && let Some(merged) = incremental::merged(&boundary, &parts)
    {
        size = merged.len() as u64;
        on_disk = replace_body(store, id, &merged, transfer.limit)?;
    }
    if whole
        && let Some(decode) = transfer.decode
        && let Some(kind) = content_type(&transfer.headers).map(str::to_owned)
        && kind.to_ascii_lowercase().contains("multipart/")
        && let Some(Ok(received)) = store.read(id, 0, size)
        && let Some(decoded) = decode(&kind, &received)
    {
        size = decoded.len() as u64;
        on_disk = replace_body(store, id, &decoded, transfer.limit)?;
    }
    let llm = transfer.llm.take().and_then(|(send, reader)| {
        reader.finish(
            || store.read(id, 0, size.min(MAX_WHOLE)).and_then(Result::ok),
            send,
        )
    });
    let partial = interrupted.map(|error| {
        let origin = transfer.origin.take().filter(|_| {
            matches!(transfer.status, 200 | 206) && content_encoding(&transfer.headers).is_none()
        });
        let next = origin.zip(validator(&transfer.headers).map(str::to_owned));
        let resumable = next.is_some();
        if let Some((mut request, validator)) = next {
            request.headers.retain(|header| {
                !["range", "if-range", "accept-encoding"]
                    .contains(&header.name.to_ascii_lowercase().as_str())
            });
            request.headers.push(Header::new("If-Range", validator));
            if !cfg!(target_os = "wasi") {
                request
                    .headers
                    .push(Header::new("Accept-Encoding", "identity"));
            }
            store.resumable(id, *request);
        }
        Interruption {
            error,
            expected: transfer.expected().map(|size| size as f64),
            resumable,
        }
    });
    Ok(ResponseMeta {
        llm: llm.map(Box::new),
        file_name: file_name(&transfer.headers, &url),
        saved: match kept {
            Kept::Saved(path) => Some(path.to_string_lossy().into_owned()),
            _ => None,
        },
        partial,
        restarted: transfer.restarted,
        status: transfer.status,
        reason: transfer.reason.clone(),
        version: transfer.version.clone(),
        headers: std::mem::take(&mut transfer.headers),
        size: size as f64,
        timings,
        remote_ip,
        url,
        redirects: redirects.max(transfer.redirects),
        on_disk,
        compressed_size: encoded.then_some(transfer.raw as f64),
        set_cookies: std::mem::take(&mut transfer.set_cookies),
        tls_unverified: transfer.https && !transfer.verify,
    })
}

/// Remplace le body reçu par `bytes` ; vrai s'il est sur disque.
fn replace_body(
    store: &BodyStore,
    id: ExecId,
    bytes: &[u8],
    limit: u64,
) -> Result<bool, CoreError> {
    store.remove(id);
    let mut sink = BodySink::new(id, limit);
    sink.write(bytes).map_err(|e| write_failed(&e))?;
    Ok(sink.finish(store)? == Kept::Disk)
}

/// Content-Encoding final, s'il faut décompresser (vide/identity ignorés).
fn content_encoding(headers: &[Header]) -> Option<String> {
    let value = headers
        .iter()
        .rev()
        .find(|header| header.name.eq_ignore_ascii_case("content-encoding"))?
        .value
        .trim();
    if value.is_empty() || value.eq_ignore_ascii_case("identity") {
        None
    } else {
        Some(value.to_owned())
    }
}
