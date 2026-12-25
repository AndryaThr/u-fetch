//! Envoi HTTP : requête résolue, événements et réponse, communs à tous les
//! moteurs. Le réseau est celui de [`Backend`] : libcurl et HTTP/3
//! (`native.rs`), ou le navigateur (`web.rs`).

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::settings::RequestDefaults;

use crate::body::{BodySink, BodyStore};
use crate::incremental::{self, Parts};
use crate::inspect::{ConnectionInfo, Inspection, Inspections, Recorder, TlsInfo};
use crate::llm::{LlmReader, LlmReply, LlmSend};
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

/// Réponse terminée ; le body se lit dans le [`BodyStore`] avec l'`ExecId`.
#[derive(Debug, Clone, PartialEq, Serialize)]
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
}

/// Événement d'un envoi, dans l'ordre où il survient.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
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
    /// La réponse en cours est un flux d'événements.
    active: bool,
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
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let live = Live {
            tap: Box::new(tap),
            keep,
            active: false,
        };
        self.backend.send(id, request, Box::new(sink), Some(live));
        id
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
    fn of(status: u16, headers: &[Header], graphql: bool, llm: bool) -> Option<Self> {
        if is_event_stream(status, headers) {
            return Some(StreamReader::Sse(SseReader::default()));
        }
        if content_encoding(headers).is_some() {
            return None;
        }
        if llm && content_type(headers).is_some_and(|kind| kind.contains("ndjson")) {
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
    limit: u64,
    pub set_cookies: Vec<Header>,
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
        Self {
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
        if let Some(live) = self.live.as_mut().filter(|live| live.active) {
            if !(live.tap)(data) {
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
        let Some(body) = self.body.as_mut() else {
            return Received::Taken;
        };
        match body.write(data) {
            Ok(()) => Received::Taken,
            Err(e) => {
                self.write_error =
                    Some(CoreError::new("http-body-write").arg("message", e.to_string()));
                Received::Stop
            }
        }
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
        if self.status >= 200 {
            let stream = is_event_stream(self.status, &self.headers);
            match self.live.as_mut() {
                Some(live) => live.active = stream,
                None => {
                    self.events = StreamReader::of(
                        self.status,
                        &self.headers,
                        self.graphql.is_some(),
                        self.llm.is_some(),
                    );
                }
            }
            (self.sink)(ExecEvent::Headers {
                status: self.status,
                version: self.version.clone(),
                headers: self.headers.clone(),
            });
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
        self.headers.clear();
        self.set_cookies.clear();
    }

    /// Octets reçus et envoyés jusqu'ici.
    pub fn progress(&mut self, down: f64, up: f64) {
        if self.last_progress.elapsed() >= PROGRESS_EVERY {
            self.last_progress = Instant::now();
            (self.sink)(ExecEvent::Progress { down, up });
        }
    }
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

/// Fin d'un échange : range le body et compose le dernier événement. Avec une
/// requête à renvoyer, l'événement est à ignorer.
pub(crate) fn conclude(
    id: ExecId,
    transfer: &mut Transfer,
    result: Result<(), CoreError>,
    measured: Measured,
    store: &BodyStore,
) -> (ExecEvent, Option<Resend>) {
    let Measured {
        timings,
        remote_ip,
        url,
        redirects,
        ..
    } = measured;
    let event = match (result, transfer.write_error.take()) {
        (_, Some(error)) => ExecEvent::Failed { error },
        (Err(error), None) => ExecEvent::Failed { error },
        (Ok(()), None) => {
            let body = transfer.body.take().expect("body");
            let raw_size = body.len();
            let encoding = content_encoding(&transfer.headers);
            let outcome: Result<ResponseMeta, CoreError> = (|| {
                let mut on_disk = body
                    .finish(store)
                    .map_err(|e| CoreError::new("http-body-write").arg("message", e.to_string()))?;
                let mut size = raw_size;
                let mut compressed_size = None;
                if transfer.decompress && encoding.is_some() {
                    let encoded = store
                        .read(id, 0, raw_size)
                        .and_then(Result::ok)
                        .ok_or_else(|| {
                            CoreError::new("http-decompress").arg("message", "body illisible")
                        })?;
                    let decoded = decode_body(&encoded, &encoding.unwrap_or_default())?;
                    compressed_size = Some(raw_size as f64);
                    size = decoded.len() as u64;
                    on_disk = replace_body(store, id, &decoded, transfer.limit)?;
                }
                // Une réponse incrémentale devient la réponse complète.
                if transfer.graphql.is_some()
                    && let Some(boundary) = incremental_boundary(&transfer.headers)
                    && let Some(Ok(parts)) = store.read(id, 0, size)
                    && let Some(merged) = incremental::merged(&boundary, &parts)
                {
                    size = merged.len() as u64;
                    on_disk = replace_body(store, id, &merged, transfer.limit)?;
                }
                if let Some(decode) = transfer.decode
                    && let Some(kind) = content_type(&transfer.headers).map(str::to_owned)
                    && kind.to_ascii_lowercase().contains("multipart/")
                    && let Some(Ok(received)) = store.read(id, 0, size)
                    && let Some(decoded) = decode(&kind, &received)
                {
                    size = decoded.len() as u64;
                    on_disk = replace_body(store, id, &decoded, transfer.limit)?;
                }
                let llm = transfer.llm.take().and_then(|(send, reader)| {
                    reader.finish(|| store.read(id, 0, size).and_then(Result::ok), send)
                });
                Ok(ResponseMeta {
                    llm: llm.map(Box::new),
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
                    compressed_size,
                    set_cookies: std::mem::take(&mut transfer.set_cookies),
                    tls_unverified: transfer.https && !transfer.verify,
                })
            })();
            match outcome {
                Ok(meta) => ExecEvent::Done { meta },
                Err(error) => ExecEvent::Failed { error },
            }
        }
    };
    let fallback = transfer.graphql.take().and_then(|graphql| graphql.fallback);
    if let ExecEvent::Done { meta } = &event
        && let Some(full) = fallback
        && persisted_unknown(store, id)
    {
        store.remove(id);
        transfer.set_cookies.clone_from(&meta.set_cookies);
        return (event, Some(full));
    }
    (event, None)
}

/// Remplace le body reçu par `bytes` ; vrai s'il est sur disque.
fn replace_body(
    store: &BodyStore,
    id: ExecId,
    bytes: &[u8],
    limit: u64,
) -> Result<bool, CoreError> {
    let failed =
        |e: std::io::Error| CoreError::new("http-body-write").arg("message", e.to_string());
    store.remove(id);
    let mut sink = BodySink::new(id, limit);
    sink.write(bytes).map_err(failed)?;
    sink.finish(store).map_err(failed)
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

/// Décode gzip, deflate (zlib) et brotli, y compris en chaîne (`gzip, br`).
fn decode_body(encoded: &[u8], encoding: &str) -> Result<Vec<u8>, CoreError> {
    let fail = |message: String| CoreError::new("http-decompress").arg("message", message);
    let mut data = encoded.to_vec();
    for part in encoding
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .rev()
    {
        let mut out = Vec::new();
        match part.to_ascii_lowercase().as_str() {
            "identity" => continue,
            "gzip" | "x-gzip" => {
                flate2::read::GzDecoder::new(&data[..])
                    .read_to_end(&mut out)
                    .map_err(|e| fail(e.to_string()))?;
            }
            "deflate" => {
                let mut decoder = flate2::read::ZlibDecoder::new(&data[..]);
                if decoder.read_to_end(&mut out).is_err() {
                    out.clear();
                    flate2::read::DeflateDecoder::new(&data[..])
                        .read_to_end(&mut out)
                        .map_err(|e| fail(e.to_string()))?;
                }
            }
            "br" => {
                brotli::Decompressor::new(&data[..], 4096)
                    .read_to_end(&mut out)
                    .map_err(|e| fail(e.to_string()))?;
            }
            other => return Err(fail(format!("encodage inconnu : {other}"))),
        }
        data = out;
    }
    Ok(data)
}
