//! Moteur HTTP : un thread possède un `curl::multi::Multi` et toutes les poignées ;
//! l'API lui parle par canal et le réveille (`MultiWaker`). Connexions, cache DNS
//! et sessions TLS sont partagés par le multi entre les envois.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use curl::easy::{
    Auth as CurlAuth, Easy2, Form, Handler, HttpVersion as CurlHttp, InfoType, IpResolve, List,
    PostRedirections, ReadError, SslOpt, SslVersion, WriteError,
};
use curl::multi::{Easy2Handle, Multi, MultiWaker};
use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::settings::{HttpVersion, IpPreference, RequestDefaults, TlsVersion};

use crate::body::{BodySink, BodyStore};
use crate::http3::{Alternatives, Quic, Route};
use crate::incremental::{self, Parts};
use crate::inspect::{
    Certificate, ConnectionInfo, InspectKind, Inspection, Inspections, Recorder, TlsInfo,
};
use crate::llm::{LlmReader, LlmReply, LlmSend};
use crate::proxy::SystemProxy;
use crate::realtime::sse::{self, SseEvent, SseParser};
use crate::realtime::{DEFAULT_MAX_MESSAGE, Data, Direction, Event};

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

enum Command {
    Send(
        ExecId,
        Box<ResolvedRequest>,
        Option<SystemProxy>,
        Sink,
        Option<Live>,
    ),
    Cancel(ExecId),
    Resume(ExecId),
    Stop,
}

/// Moteur HTTP partagé par toute l'application.
pub struct HttpEngine {
    tx: mpsc::Sender<Command>,
    waker: MultiWaker,
    next: AtomicU32,
    store: BodyStore,
    inspections: Inspections,
    quic: Quic,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for HttpEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpEngine").finish_non_exhaustive()
    }
}

impl HttpEngine {
    /// Démarre le thread du moteur.
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let (waker_tx, waker_rx) = mpsc::channel();
        let store = BodyStore::default();
        let inspections = Inspections::default();
        let alternatives = Alternatives::default();
        let shared = Shared {
            store: store.clone(),
            inspections: inspections.clone(),
            alternatives: alternatives.clone(),
        };
        crate::curl_info::trace_frames();
        let thread = std::thread::Builder::new()
            .name("uf-http".into())
            .spawn(move || {
                let multi = Multi::new();
                let _ = waker_tx.send(multi.waker());
                run(multi, rx, shared);
            })
            .expect("thread du moteur HTTP");
        let waker = waker_rx.recv().expect("réveil du moteur HTTP");
        Self {
            tx,
            waker,
            next: AtomicU32::new(1),
            quic: Quic::new(store.clone(), inspections.clone(), alternatives),
            store,
            inspections,
            thread: Some(thread),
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

    fn command(&self, command: Command) {
        if self.tx.send(command).is_ok() {
            let _ = self.waker.wakeup();
        }
    }

    /// Confie l'envoi à libcurl ou à HTTP/3.
    fn start_transfer(&self, id: ExecId, request: ResolvedRequest, sink: Sink, live: Option<Live>) {
        let offered = match self.quic.route(&request) {
            Route::Quic => None,
            Route::Offered(alternative) => {
                let (tx, waker) = (self.tx.clone(), self.waker.clone());
                let back = move |request: ResolvedRequest, sink: Sink, live: Option<Live>| {
                    let proxy = system_proxy(&request);
                    let command = Command::Send(id, Box::new(request), proxy, sink, live);
                    if tx.send(command).is_ok() {
                        let _ = waker.wakeup();
                    }
                };
                Some((alternative, Box::new(back) as crate::http3::Fallback))
            }
            Route::Curl => {
                // Ici et non dans le moteur : un script PAC lent retarderait les autres envois.
                let proxy = system_proxy(&request);
                return self.command(Command::Send(id, Box::new(request), proxy, sink, live));
            }
        };
        self.quic.send(id, request, sink, live, offered);
    }

    /// Lance l'envoi et rend la main aussitôt ; les événements arrivent sur `sink`
    /// (depuis le thread du moteur), le dernier étant `Done`, `Failed` ou `Cancelled`.
    pub fn send(
        &self,
        request: ResolvedRequest,
        sink: impl Fn(ExecEvent) + Send + 'static,
    ) -> ExecId {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.start_transfer(id, request, Box::new(sink), None);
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
        self.start_transfer(id, request, Box::new(sink), None);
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
        self.start_transfer(id, request, Box::new(sink), Some(live));
        id
    }

    /// Reprend une réception que `tap` avait suspendue.
    pub fn resume(&self, id: ExecId) {
        if !self.quic.resume(id) {
            self.command(Command::Resume(id));
        }
    }

    /// Interrompt l'envoi `id` (sans effet s'il est terminé).
    pub fn cancel(&self, id: ExecId) {
        if !self.quic.cancel(id) {
            self.command(Command::Cancel(id));
        }
    }
}

impl Drop for HttpEngine {
    fn drop(&mut self) {
        self.command(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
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

/// Envoi à refaire sous le même identifiant.
struct Again {
    request: ResolvedRequest,
    proxy: Option<SystemProxy>,
    sink: Sink,
    live: Option<Live>,
    set_cookies: Vec<Header>,
}

/// État d'un transfert, possédé par sa poignée curl ou sa tâche HTTP/3.
pub(crate) struct Transfer {
    pub sink: Sink,
    pub live: Option<Live>,
    /// Lecture d'un flux d'événements reçu par un envoi ordinaire.
    events: Option<StreamReader>,
    pub graphql: Option<GraphqlTransfer>,
    llm: Option<(LlmSend, LlmReader)>,
    decode: Option<BodyDecoder>,
    body: Option<BodySink>,
    attached: Attached,
    pub recorder: Option<Recorder>,
    /// Session Schannel, lisible seulement tant que la connexion est attachée au
    /// transfert : au premier en-tête reçu.
    tls: Option<TlsInfo>,
    /// Poignée qui possède ce transfert ; nulle hors de libcurl.
    #[cfg(windows)]
    handle: crate::curl_info::Handle,
    pub status: u16,
    reason: String,
    version: String,
    headers: Vec<Header>,
    redirects: u32,
    write_error: Option<CoreError>,
    last_progress: Instant,
    /// Phases déjà signalées : 1 DNS, 2 connexion, 3 TLS.
    phase: u8,
    https: bool,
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
            attached: Attached::default(),
            recorder: req.inspect.clone().map(Recorder::new),
            tls: None,
            #[cfg(windows)]
            handle: Default::default(),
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
}

impl Handler for Transfer {
    fn debug(&mut self, kind: InfoType, data: &[u8]) {
        let Some(recorder) = self.recorder.as_mut() else {
            return;
        };
        match kind {
            InfoType::Text => recorder.info(&String::from_utf8_lossy(data)),
            InfoType::HeaderIn => recorder.bytes(InspectKind::Headers, false, data),
            InfoType::HeaderOut => recorder.bytes(InspectKind::Headers, true, data),
            InfoType::DataIn => recorder.bytes(InspectKind::Data, false, data),
            InfoType::DataOut => recorder.bytes(InspectKind::Data, true, data),
            // Les octets chiffrés n'apprennent rien de plus.
            _ => {}
        }
    }

    fn write(&mut self, data: &[u8]) -> Result<usize, WriteError> {
        if let Some(live) = self.live.as_mut().filter(|live| live.active) {
            if !(live.tap)(data) {
                return Err(WriteError::Pause);
            }
            if !live.keep {
                return Ok(data.len());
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
            return Ok(data.len());
        };
        match body.write(data) {
            Ok(()) => Ok(data.len()),
            Err(e) => {
                self.write_error =
                    Some(CoreError::new("http-body-write").arg("message", e.to_string()));
                Ok(0)
            }
        }
    }

    fn read(&mut self, data: &mut [u8]) -> Result<usize, ReadError> {
        self.attached.read(data)
    }

    fn header(&mut self, data: &[u8]) -> bool {
        let line = String::from_utf8_lossy(data);
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(rest) = line.strip_prefix("HTTP/") {
            #[cfg(windows)]
            if self.https && self.tls.is_none() {
                self.tls = crate::curl_info::schannel(&self.handle);
            }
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
        } else if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("set-cookie") {
                self.set_cookies
                    .push(Header::new("Set-Cookie", value.trim()));
            }
            self.headers.push(Header::new(name.trim(), value.trim()));
        }
        true
    }

    fn progress(&mut self, _dltotal: f64, dlnow: f64, _ultotal: f64, ulnow: f64) -> bool {
        if self.last_progress.elapsed() >= PROGRESS_EVERY {
            self.last_progress = Instant::now();
            (self.sink)(ExecEvent::Progress {
                down: dlnow,
                up: ulnow,
            });
        }
        true
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn tls_failure_code(e: &curl::Error) -> Option<&'static str> {
    if !(e.is_ssl_connect_error()
        || e.is_peer_failed_verification()
        || e.is_ssl_cacert()
        || e.is_ssl_certproblem()
        || e.is_ssl_cacert_badfile()
        || e.is_ssl_cipher())
    {
        return None;
    }
    // Fichier local illisible, ou mauvais mot de passe : le serveur n'y est pour rien.
    if e.is_ssl_certproblem() {
        return Some("tls-client-cert-invalid");
    }
    let message = format!(
        "{} {}",
        e.description(),
        e.extra_description().unwrap_or_default()
    )
    .to_ascii_lowercase()
    // Codes de Schannel : `SEC_E_UNTRUSTED_ROOT`, `SEC_E_WRONG_PRINCIPAL`…
    .replace('_', " ");
    if message.contains("expired") || message.contains("not time valid") {
        Some("tls-expired")
    } else if message.contains("client certificate") || message.contains("certificate required") {
        Some("tls-client-cert")
    } else if message.contains("self-signed")
        || message.contains("self signed")
        || message.contains("self-signed certificate in certificate chain")
        || message.contains("untrusted root")
    {
        Some("tls-self-signed")
    } else if message.contains("subject name")
        || message.contains("wrong principal")
        || message.contains("hostname")
    {
        Some("tls-hostname")
    } else if message.contains("local issuer") || message.contains("unknown ca") {
        Some("tls-unknown-ca")
    } else {
        None
    }
}

/// Erreur libcurl → code stable.
fn map_error(e: &curl::Error) -> CoreError {
    let code = if e.is_operation_timedout() {
        "http-timeout"
    } else if e.is_couldnt_resolve_host() || e.is_couldnt_resolve_proxy() {
        "http-dns"
    } else if e.is_couldnt_connect() {
        "http-connect"
    } else if e.is_ssl_connect_error()
        || e.is_peer_failed_verification()
        || e.is_ssl_cacert()
        || e.is_ssl_certproblem()
        || e.is_ssl_cacert_badfile()
        || e.is_ssl_cipher()
    {
        tls_failure_code(e).unwrap_or("http-tls")
    } else if e.is_too_many_redirects() {
        "http-too-many-redirects"
    } else {
        "http-failed"
    };
    let message = e
        .extra_description()
        .map_or_else(|| e.description().to_owned(), str::to_owned);
    CoreError::new(code).arg("message", message)
}

fn curl_error(e: curl::Error) -> CoreError {
    map_error(&e)
}

pub(crate) fn body_file_error(path: &std::path::Path, e: &std::io::Error) -> CoreError {
    CoreError::new("http-body-file")
        .arg("path", path.display().to_string())
        .arg("message", e.to_string())
}

/// Résolutions DNS forcées : `hôte[:port]` → adresse ; sans port, 80 et 443.
fn resolve_list(settings: &RequestDefaults) -> Result<Option<List>, curl::Error> {
    if settings.dns_overrides.is_empty() {
        return Ok(None);
    }
    let mut list = List::new();
    for o in &settings.dns_overrides {
        if o.host.contains(':') {
            list.append(&format!("{}:{}", o.host, o.address))?;
        } else {
            for port in [80, 443] {
                list.append(&format!("{}:{port}:{}", o.host, o.address))?;
            }
        }
    }
    Ok(Some(list))
}

/// Poignées gardées au repos pour être réutilisées (connexions, TLS, DNS).
const MAX_IDLE_HANDLES: usize = 8;

/// Parquer une poignée terminée : on coupe ses rappels et on efface ses options.
fn recycle(mut easy: Easy2<Transfer>, pool: &mut Vec<Easy2<Transfer>>) {
    let transfer = easy.get_mut();
    transfer.sink = Box::new(|_| {});
    transfer.live = None;
    transfer.events = None;
    transfer.graphql = None;
    transfer.body = None;
    transfer.recorder = None;
    transfer.tls = None;
    transfer.headers.clear();
    transfer.set_cookies.clear();
    transfer.attached = Attached::default();
    easy.reset();
    if pool.len() < MAX_IDLE_HANDLES {
        pool.push(easy);
    }
}

/// Prépare la poignée curl d'un envoi (prise dans le pool si possible).
fn configure(
    id: ExecId,
    mut req: ResolvedRequest,
    proxy: Option<SystemProxy>,
    sink: Sink,
    live: Option<Live>,
    pool: &mut Vec<Easy2<Transfer>>,
) -> Result<Easy2<Transfer>, (CoreError, Sink)> {
    let transfer = Transfer::new(id, &mut req, proxy.clone(), sink, live);
    let mut easy = match pool.pop() {
        Some(mut easy) => {
            easy.reset();
            *easy.get_mut() = transfer;
            easy
        }
        None => Easy2::new(transfer),
    };
    #[cfg(windows)]
    {
        easy.get_mut().handle = crate::curl_info::Handle::of(&easy);
    }
    let options = [
        easy.progress(true),
        easy.verbose(req.inspect.is_some()),
        // Toujours : la connexion peut resservir à un envoi inspecté.
        easy.certinfo(true),
    ];
    let attached = options
        .into_iter()
        .collect::<Result<(), _>>()
        .map_err(curl_error)
        .and_then(|()| apply(&mut easy, &req, proxy));
    match attached {
        Ok(attached) => {
            easy.get_mut().attached = attached;
            Ok(easy)
        }
        Err(error) => {
            let transfer = easy.get_mut();
            let sink = std::mem::replace(&mut transfer.sink, Box::new(|_| {}));
            Err((error, sink))
        }
    }
}

/// Ce que libcurl lit pendant un envoi, à garder avec la poignée.
#[derive(Debug, Default)]
pub struct Attached {
    upload: Option<File>,
    /// Certificat client, supprimé de Windows à la fin de l'envoi.
    #[cfg(windows)]
    identity: Option<crate::identity::Identity>,
}

impl Attached {
    /// Suite du body lu dans un fichier.
    pub fn read(&mut self, data: &mut [u8]) -> Result<usize, ReadError> {
        match self.upload.as_mut() {
            Some(file) => file.read(data).map_err(|_| ReadError::Abort),
            None => Ok(0),
        }
    }
}

/// Règle une poignée qui n'est pas celle du moteur (tests de charge, plan 62) comme
/// pour un envoi ordinaire. Le [`Attached`] rendu doit vivre aussi longtemps que la
/// poignée, et répondre à sa lecture du body.
pub fn attach<H: Handler>(
    easy: &mut Easy2<H>,
    request: &ResolvedRequest,
) -> Result<Attached, CoreError> {
    apply(easy, request, system_proxy(request))
}

/// Erreur de libcurl, avec un code stable.
pub fn error_of(error: &curl::Error) -> CoreError {
    map_error(error)
}

fn apply<H: Handler>(
    easy: &mut Easy2<H>,
    req: &ResolvedRequest,
    system: Option<SystemProxy>,
) -> Result<Attached, CoreError> {
    let mut attached = Attached::default();
    let s = &req.settings;
    if let Some(digest) = &req.digest {
        if !digest.username.is_empty() || digest.kind != crate::auth::CurlAuthKind::Negotiate {
            easy.username(&digest.username).map_err(curl_error)?;
            easy.password(&digest.password).map_err(curl_error)?;
        }
        let mut auth = CurlAuth::new();
        match digest.kind {
            crate::auth::CurlAuthKind::Digest => {
                auth.digest(true);
            }
            crate::auth::CurlAuthKind::Ntlm => {
                auth.ntlm(true);
            }
            crate::auth::CurlAuthKind::Negotiate => {
                auth.gssnegotiate(true);
            }
        }
        easy.http_auth(&auth).map_err(curl_error)?;
    }
    easy.signal(false).map_err(curl_error)?;
    easy.url(&req.url).map_err(curl_error)?;

    let mut headers = List::new();
    let mut has_expect = false;
    let mut has_accept_encoding = false;
    for h in &req.headers {
        has_expect |= h.name.eq_ignore_ascii_case("expect");
        has_accept_encoding |= h.name.eq_ignore_ascii_case("accept-encoding");
        let line = if h.value.is_empty() {
            format!("{};", h.name)
        } else {
            format!("{}: {}", h.name, h.value)
        };
        headers.append(&line).map_err(curl_error)?;
    }
    if !has_expect {
        // Pas d'attente `100-continue` : la requête part d'un bloc.
        headers.append("Expect:").map_err(curl_error)?;
    }
    // Décompression gérée par uf-exec (libcurl peut ne pas connaître brotli).
    if s.decompress.unwrap_or(true) && !has_accept_encoding {
        headers
            .append("Accept-Encoding: gzip, deflate, br")
            .map_err(curl_error)?;
    }
    easy.http_headers(headers).map_err(curl_error)?;

    let method = req.method.trim().to_ascii_uppercase();
    let has_body = req.body != RequestBody::None;
    match &req.body {
        RequestBody::None => {}
        RequestBody::Bytes(bytes) => {
            easy.post(true).map_err(curl_error)?;
            easy.post_fields_copy(bytes).map_err(curl_error)?;
        }
        RequestBody::File(path) => {
            let file = File::open(path).map_err(|e| body_file_error(path, &e))?;
            let len = file
                .metadata()
                .map_err(|e| body_file_error(path, &e))?
                .len();
            easy.post(true).map_err(curl_error)?;
            easy.post_field_size(len).map_err(curl_error)?;
            attached.upload = Some(file);
        }
        RequestBody::Form(parts) => {
            let mut form = Form::new();
            for part in parts {
                let mut p = form.part(&part.name);
                match &part.value {
                    PartValue::Text(text) => {
                        p.contents(text.as_bytes());
                    }
                    PartValue::File(path) => {
                        // Vérifié ici : libcurl ne signalerait l'absence qu'au transfert.
                        std::fs::metadata(path).map_err(|e| body_file_error(path, &e))?;
                        p.file(path);
                    }
                }
                if let Some(ct) = &part.content_type {
                    p.content_type(ct);
                }
                p.add()
                    .map_err(|e| CoreError::new("http-failed").arg("message", e.to_string()))?;
            }
            easy.httppost(form).map_err(curl_error)?;
        }
    }
    match method.as_str() {
        "HEAD" => easy.nobody(true).map_err(curl_error)?,
        "GET" if !has_body => {}
        "POST" if has_body => {}
        other => easy.custom_request(other).map_err(curl_error)?,
    }

    if let Some(t) = s.timeout_ms {
        easy.timeout(Duration::from_millis(t)).map_err(curl_error)?;
    }
    if let Some(t) = s.connect_timeout_ms {
        easy.connect_timeout(Duration::from_millis(t))
            .map_err(curl_error)?;
    }
    let follow = s.follow_redirects.unwrap_or(true);
    easy.follow_location(follow).map_err(curl_error)?;
    if let Some(max) = s.max_redirects {
        easy.max_redirections(max).map_err(curl_error)?;
    }
    let mut post_redirections = PostRedirections::new();
    post_redirections.redirect_all(s.keep_method_on_redirect.unwrap_or(false));
    easy.post_redirections(&post_redirections)
        .map_err(curl_error)?;
    easy.unrestricted_auth(s.auth_on_redirect.unwrap_or(false))
        .map_err(curl_error)?;
    // Comme Postman : pas de `Referer` automatique sur une redirection, sauf demande contraire.
    easy.autoreferer(!s.remove_referer.unwrap_or(true))
        .map_err(curl_error)?;

    let verify = s.verify_tls.unwrap_or(true);
    easy.ssl_verify_peer(verify).map_err(curl_error)?;
    easy.ssl_verify_host(verify).map_err(curl_error)?;
    if let Some(min) = s.tls_min_version {
        let min = match min {
            TlsVersion::V1_0 => SslVersion::Tlsv10,
            TlsVersion::V1_1 => SslVersion::Tlsv11,
            TlsVersion::V1_2 => SslVersion::Tlsv12,
            TlsVersion::V1_3 => SslVersion::Tlsv13,
        };
        easy.ssl_min_max_version(min, SslVersion::Default)
            .map_err(curl_error)?;
    }
    if let Some(ciphers) = s.tls_ciphers.as_deref().filter(|c| !c.is_empty()) {
        easy.ssl_cipher_list(ciphers).map_err(curl_error)?;
    }
    if !req.ca_files.is_empty() {
        easy.ssl_cainfo_blob(&crate::trust::bundle(&req.ca_files)?)
            .map_err(curl_error)?;
        // Une autorité interne n'a souvent pas de liste de révocation, que
        // Schannel exige par défaut.
        easy.ssl_options(SslOpt::new().revoke_best_effort(true))
            .map_err(curl_error)?;
    }
    #[cfg(windows)]
    if let Some(cert) = &req.client_cert {
        let identity = crate::identity::Identity::load(cert)?;
        easy.ssl_cert(&identity.location).map_err(curl_error)?;
        attached.identity = Some(identity);
    }
    #[cfg(not(windows))]
    if let Some(cert) = &req.client_cert {
        if let Some(pfx) = &cert.pfx {
            easy.ssl_cert(pfx).map_err(curl_error)?;
            easy.ssl_cert_type("P12").map_err(curl_error)?;
        } else {
            if let Some(path) = &cert.cert {
                easy.ssl_cert(path).map_err(curl_error)?;
            }
            if let Some(path) = &cert.key {
                easy.ssl_key(path).map_err(curl_error)?;
            }
        }
        if let Some(passphrase) = &cert.passphrase {
            easy.key_password(passphrase).map_err(curl_error)?;
        }
    }
    let version = match s.http_version.unwrap_or(HttpVersion::Auto) {
        HttpVersion::Auto => CurlHttp::V2TLS,
        HttpVersion::V1_1 => CurlHttp::V11,
        HttpVersion::V2 => CurlHttp::V2,
        // Parti par `http3.rs` ; arriver ici serait une erreur de routage.
        HttpVersion::V3 => {
            return Err(CoreError::new("http3-unsupported").arg("feature", "libcurl"));
        }
    };
    easy.http_version(version).map_err(curl_error)?;
    if let Some(proxy) = &req.proxy {
        match proxy.mode.as_str() {
            "system" => {}
            "none" => easy.noproxy("*").map_err(curl_error)?,
            _ => {
                if let Some(url) = proxy.url.as_deref() {
                    easy.proxy(url).map_err(curl_error)?;
                }
                if let Some(auth) = &proxy.auth {
                    easy.proxy_username(&auth.username).map_err(curl_error)?;
                    if let Some(password) = auth.password.as_deref() {
                        easy.proxy_password(password).map_err(curl_error)?;
                    }
                }
                if !proxy.exclude.is_empty() {
                    let list = proxy.exclude.iter().map(String::as_str);
                    easy.noproxy(&crate::proxy::exclusions(list, &req.url))
                        .map_err(curl_error)?;
                }
            }
        }
    } else {
        match s.proxy.as_deref() {
            None | Some("system") => {}
            Some("none") => easy.noproxy("*").map_err(curl_error)?,
            Some(url) => easy.proxy(url).map_err(curl_error)?,
        }
    }
    if let Some(proxy) = system {
        easy.proxy(&proxy.url).map_err(curl_error)?;
        let list = proxy.exclude.iter().map(String::as_str);
        easy.noproxy(&crate::proxy::exclusions(list, &req.url))
            .map_err(curl_error)?;
    }
    let ip = match s.ip_preference.unwrap_or(IpPreference::Auto) {
        IpPreference::Auto => IpResolve::Any,
        IpPreference::Ipv4 => IpResolve::V4,
        IpPreference::Ipv6 => IpResolve::V6,
    };
    easy.ip_resolve(ip).map_err(curl_error)?;
    if let Some(list) = resolve_list(s).map_err(curl_error)? {
        easy.resolve(list).map_err(curl_error)?;
    }
    Ok(attached)
}

/// Proxy des paramètres du système, si la requête les suit ; sinon, ou sans eux,
/// libcurl lit les variables `*_PROXY`.
fn system_proxy(request: &ResolvedRequest) -> Option<SystemProxy> {
    let mode = match &request.proxy {
        Some(proxy) => proxy.mode.as_str(),
        None => request.settings.proxy.as_deref().unwrap_or("system"),
    };
    (mode == "system")
        .then(|| crate::proxy::system(&request.url))
        .flatten()
}

/// Ce que le thread du moteur partage avec l'API et avec HTTP/3.
struct Shared {
    store: BodyStore,
    inspections: Inspections,
    alternatives: Alternatives,
}

/// Boucle du thread moteur.
fn run(multi: Multi, rx: mpsc::Receiver<Command>, shared: Shared) {
    // TLS de chaque connexion ouverte, par son numéro : une connexion qui
    // ressert ne refait pas sa négociation.
    let mut wires: HashMap<i64, TlsInfo> = HashMap::new();
    let mut active: HashMap<ExecId, Easy2Handle<Transfer>> = HashMap::new();
    let mut pool: Vec<Easy2<Transfer>> = Vec::new();
    loop {
        // Sans transfert en cours, on attend une commande ; sinon on les relève.
        let first = if active.is_empty() {
            match rx.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        } else {
            None
        };
        for command in first.into_iter().chain(rx.try_iter()) {
            match command {
                Command::Send(id, request, proxy, sink, live) => {
                    match configure(id, *request, proxy, sink, live, &mut pool) {
                        // `add2` n'échoue que sur une poignée déjà ajoutée : impossible ici.
                        Ok(easy) => {
                            if let Ok(mut handle) = multi.add2(easy) {
                                let _ = handle.set_token(id as usize);
                                active.insert(id, handle);
                            }
                        }
                        Err((error, sink)) => sink(ExecEvent::Failed { error }),
                    }
                }
                Command::Cancel(id) => {
                    if let Some(handle) = active.remove(&id)
                        && let Ok(easy) = multi.remove2(handle)
                    {
                        (easy.get_ref().sink)(ExecEvent::Cancelled);
                        recycle(easy, &mut pool);
                    }
                }
                Command::Resume(id) => {
                    if let Some(handle) = active.get(&id) {
                        let _ = handle.unpause_write();
                    }
                }
                Command::Stop => {
                    for (_, handle) in active.drain() {
                        if let Ok(easy) = multi.remove2(handle) {
                            (easy.get_ref().sink)(ExecEvent::Cancelled);
                        }
                    }
                    return;
                }
            }
        }
        if active.is_empty() {
            continue;
        }
        let _ = multi.perform();
        let mut finished = Vec::new();
        multi.messages(|message| {
            let Ok(token) = message.token() else { return };
            let id = token as ExecId;
            if let Some(handle) = active.get(&id)
                && let Some(result) = message.result_for2(handle)
            {
                finished.push((id, result));
            }
        });
        for (id, result) in finished {
            if let Some(handle) = active.remove(&id)
                && let Ok(easy) = multi.remove2(handle)
            {
                let Some(again) = finish(id, easy, result, &shared, &mut wires, &mut pool) else {
                    continue;
                };
                match configure(
                    id,
                    again.request,
                    again.proxy,
                    again.sink,
                    again.live,
                    &mut pool,
                ) {
                    Ok(mut easy) => {
                        easy.get_mut().set_cookies = again.set_cookies;
                        if let Ok(mut handle) = multi.add2(easy) {
                            let _ = handle.set_token(id as usize);
                            active.insert(id, handle);
                        }
                    }
                    Err((error, sink)) => sink(ExecEvent::Failed { error }),
                }
            }
        }
        for handle in active.values_mut() {
            phases(handle);
        }
        if !active.is_empty() {
            let _ = multi.poll(&mut [], Duration::from_millis(100));
        }
    }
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

fn phases(handle: &mut Easy2Handle<Transfer>) {
    let steps = [
        handle.namelookup_time().ok(),
        handle.connect_time().ok(),
        handle.appconnect_time().ok(),
    ];
    report_phases(handle.get_mut(), steps);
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

fn finish(
    id: ExecId,
    mut easy: Easy2<Transfer>,
    result: Result<(), curl::Error>,
    shared: &Shared,
    wires: &mut HashMap<i64, TlsInfo>,
    pool: &mut Vec<Easy2<Transfer>>,
) -> Option<Again> {
    // Dernières phases d'un transfert trop rapide pour la boucle.
    let steps = [
        easy.namelookup_time().ok(),
        easy.connect_time().ok(),
        easy.appconnect_time().ok(),
    ];
    report_phases(easy.get_mut(), steps);
    let timings = Timings {
        namelookup: easy.namelookup_time().map(ms).unwrap_or_default(),
        connect: easy.connect_time().map(ms).unwrap_or_default(),
        appconnect: easy.appconnect_time().map(ms).unwrap_or_default(),
        pretransfer: easy.pretransfer_time().map(ms).unwrap_or_default(),
        starttransfer: easy.starttransfer_time().map(ms).unwrap_or_default(),
        total: easy.total_time().map(ms).unwrap_or_default(),
    };
    let remote_ip = easy.primary_ip().ok().flatten().map(str::to_owned);
    let url = easy
        .effective_url()
        .ok()
        .flatten()
        .unwrap_or_default()
        .to_owned();
    let redirects = easy.redirect_count().unwrap_or_default();
    let reused = crate::curl_info::connections(easy.raw()) == Some(0);
    let measured = Measured {
        connection: ConnectionInfo {
            remote_ip: remote_ip.clone(),
            remote_port: easy.primary_port().ok().filter(|port| *port > 0),
            local_ip: easy.local_ip().ok().flatten().map(str::to_owned),
            local_port: easy.local_port().ok().filter(|port| *port > 0),
            reused,
        },
        tls: tls_of(&mut easy, wires),
        timings,
        remote_ip,
        url,
        redirects,
    };
    let transfer = easy.get_mut();
    if let Some(recorder) = transfer.recorder.take() {
        let inspection = recorder.finish(measured.connection.clone(), measured.tls.clone());
        shared.inspections.insert(id, inspection);
    }
    let result = result.map_err(curl_error);
    let (event, again) = conclude(id, transfer, result, measured, &shared.store);
    if let Some((request, proxy)) = again {
        let again = Again {
            request,
            proxy,
            sink: std::mem::replace(&mut transfer.sink, Box::new(|_| {})),
            live: transfer.live.take(),
            set_cookies: std::mem::take(&mut transfer.set_cookies),
        };
        recycle(easy, pool);
        return Some(again);
    }
    if let ExecEvent::Done { meta } = &event {
        shared.alternatives.learn(&meta.url, &meta.headers);
    }
    (transfer.sink)(event);
    recycle(easy, pool);
    None
}

/// TLS de la connexion utilisée ; `None` en clair.
fn tls_of(easy: &mut Easy2<Transfer>, wires: &mut HashMap<i64, TlsInfo>) -> Option<TlsInfo> {
    /// Au-delà, les plus anciennes connexions sont closes depuis longtemps.
    const MAX_WIRES: i64 = 256;
    let raw = easy.raw();
    let connection = crate::curl_info::connection_id(raw)?;
    let certificates: Vec<_> = crate::curl_info::certificates(raw)
        .iter()
        .filter_map(|der| Certificate::parse(der))
        .collect();
    let transfer = easy.get_mut();
    if !certificates.is_empty() {
        let read = transfer.recorder.as_ref().map(|r| r.tls.clone());
        let read = read.unwrap_or_default();
        let native = transfer.tls.take().unwrap_or_default();
        wires.retain(|id, _| connection - *id < MAX_WIRES);
        wires.insert(
            connection,
            TlsInfo {
                version: native.version.or(read.version),
                cipher: native.cipher.or(read.cipher),
                alpn: native.alpn.or(read.alpn),
                certificates,
            },
        );
    }
    wires.get(&connection).cloned()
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
