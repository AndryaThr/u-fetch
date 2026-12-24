//! Journal des échanges : en mémoire, bodies bornés dans un dossier temporaire
//! supprimé avec lui.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use uf_convert::har::{self, Exchange, Frame, Recognized};
use uf_model::CoreError;

/// Échanges gardés ; au-delà, les plus anciens sont oubliés.
const MAX_CAPTURES: usize = 2000;
/// Messages gardés par connexion WebSocket.
const MAX_MESSAGES: usize = 10_000;

/// Protocole d'un échange, tel que l'import le reconnaîtra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum CaptureKind {
    Http,
    Graphql,
    Soap,
    Websocket,
    Sse,
}

impl CaptureKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Graphql => "graphql",
            Self::Soap => "soap",
            Self::Websocket => "websocket",
            Self::Sse => "sse",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum CaptureState {
    /// En cours : réponse attendue, ou flux ouvert.
    Open,
    Done,
    Failed,
}

/// Ligne du journal. Les nombres sont des `f64` : l'UI n'a pas d'entier 64 bits.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Capture {
    pub id: u32,
    /// Millisecondes depuis 1970.
    pub started_at: f64,
    pub duration_ms: f64,
    pub method: String,
    pub url: String,
    pub http_version: String,
    pub status: Option<u16>,
    pub state: CaptureState,
    pub kind: CaptureKind,
    pub content_type: Option<String>,
    pub request_size: f64,
    pub response_size: f64,
    pub error: Option<String>,
}

/// Filtres ; un champ vide ne filtre pas.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CaptureQuery {
    /// Partie de l'URL.
    pub url: String,
    pub method: String,
    /// Début du statut : `4` garde toutes les erreurs 4xx.
    pub status: String,
    /// Protocole, ou partie du type de contenu de la réponse.
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CapturePage {
    /// Change à chaque écriture du journal.
    pub revision: u32,
    /// Nombre d'échanges avant filtrage.
    pub total: u32,
    /// Du plus récent au plus ancien.
    pub captures: Vec<Capture>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CaptureHeader {
    pub name: String,
    pub value: String,
}

/// Message d'un WebSocket ou d'un flux d'événements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CaptureMessage {
    pub sent: bool,
    /// Nom de l'événement (SSE).
    pub name: Option<String>,
    /// Texte, ou base64 si `binary`.
    pub content: String,
    pub binary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CaptureBody {
    /// Texte, ou base64 si `binary`.
    pub content: String,
    pub binary: bool,
    /// Coupé à la taille maximale enregistrée.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CaptureDetail {
    pub capture: Capture,
    pub request_headers: Vec<CaptureHeader>,
    pub request_body: Option<CaptureBody>,
    pub response_headers: Vec<CaptureHeader>,
    pub response_body: Option<CaptureBody>,
    pub messages: Vec<CaptureMessage>,
}

/// Côté d'un échange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Request,
    Response,
}

/// Body enregistré dans un fichier, jusqu'à la limite.
#[derive(Debug)]
struct Recorded {
    path: PathBuf,
    file: Option<File>,
    stored: u64,
    total: u64,
}

impl Recorded {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            file: None,
            stored: 0,
            total: 0,
        }
    }

    fn write(&mut self, bytes: &[u8], limit: u64) {
        // Une écriture manquée arrête l'enregistrement : la suite serait décalée.
        let open = self.stored == self.total;
        self.total += bytes.len() as u64;
        let room = usize::try_from(limit.saturating_sub(self.stored)).unwrap_or(usize::MAX);
        let kept = &bytes[..bytes.len().min(room)];
        if !open || kept.is_empty() {
            return;
        }
        if self.file.is_none() {
            self.file = File::create(&self.path).ok();
        }
        if let Some(file) = &mut self.file
            && file.write_all(kept).is_ok()
        {
            self.stored += kept.len() as u64;
        }
    }

    fn truncated(&self) -> bool {
        self.stored < self.total
    }

    fn read(&self) -> Vec<u8> {
        if self.total == 0 {
            return Vec::new();
        }
        std::fs::read(&self.path).unwrap_or_default()
    }

    fn view(&self) -> Option<CaptureBody> {
        if self.total == 0 {
            return None;
        }
        let truncated = self.truncated();
        let mut bytes = self.read();
        // Un texte coupé au milieu d'un caractère reste un texte.
        if truncated
            && let Err(error) = std::str::from_utf8(&bytes)
            && error.error_len().is_none()
        {
            let end = error.valid_up_to();
            bytes.truncate(end);
        }
        let (content, binary) = match String::from_utf8(bytes) {
            Ok(text) => (text, false),
            Err(error) => (STANDARD.encode(error.as_bytes()), true),
        };
        Some(CaptureBody {
            content,
            binary,
            truncated,
        })
    }

    fn remove(mut self) {
        self.file = None;
        if self.total > 0 {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[derive(Debug)]
struct Entry {
    capture: Capture,
    started: Instant,
    request_headers: Vec<CaptureHeader>,
    response_headers: Vec<CaptureHeader>,
    request: Recorded,
    response: Recorded,
    messages: Vec<CaptureMessage>,
}

impl Entry {
    fn remove(self) {
        self.request.remove();
        self.response.remove();
    }

    fn messages(&self) -> Vec<CaptureMessage> {
        if self.capture.kind != CaptureKind::Sse {
            return self.messages.clone();
        }
        // Lus à la demande : un flux peut rester ouvert des heures.
        har::sse_events(&String::from_utf8_lossy(&self.response.read()))
            .into_iter()
            .map(|(name, content)| CaptureMessage {
                sent: false,
                name: Some(name),
                content,
                binary: false,
            })
            .collect()
    }

    fn matches(&self, query: &CaptureQuery) -> bool {
        let contains = |text: &str, part: &str| text.to_lowercase().contains(&part.to_lowercase());
        let capture = &self.capture;
        let (url, method) = (query.url.trim(), query.method.trim());
        let (status, content) = (query.status.trim(), query.content.trim());
        (url.is_empty() || contains(&capture.url, url))
            && (method.is_empty() || capture.method.eq_ignore_ascii_case(method))
            && (status.is_empty()
                || capture
                    .status
                    .is_some_and(|s| s.to_string().starts_with(status)))
            && (content.is_empty()
                || capture.kind.as_str().eq_ignore_ascii_case(content)
                || capture
                    .content_type
                    .as_deref()
                    .is_some_and(|t| contains(t, content)))
    }
}

#[derive(Debug)]
struct Inner {
    /// Dans l'ordre des identifiants.
    entries: VecDeque<Entry>,
    next: u32,
    revision: u32,
    max_body: u64,
    dir: tempfile::TempDir,
    /// Verrou du dossier : le relâcher permet de l'effacer.
    in_use: Option<File>,
}

impl Inner {
    fn position(&self, id: u32) -> Option<usize> {
        self.entries
            .binary_search_by_key(&id, |entry| entry.capture.id)
            .ok()
    }

    /// Modifie un échange ; sans effet s'il a été oublié entre-temps.
    fn update(&mut self, id: u32, change: impl FnOnce(&mut Entry)) {
        if let Some(at) = self.position(id) {
            change(&mut self.entries[at]);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    fn entry(&self, id: u32) -> Result<&Entry, CoreError> {
        self.position(id)
            .map(|at| &self.entries[at])
            .ok_or_else(|| CoreError::new("proxy-capture-unknown"))
    }
}

const DIR_PREFIX: &str = "ufetch-capture-";
const IN_USE: &str = "in-use";

/// Efface les captures laissées par une application qui n'a pas pu se fermer :
/// personne ne tient plus leur verrou.
fn remove_abandoned(parent: &Path) {
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with(DIR_PREFIX) {
            continue;
        }
        let dir = entry.path();
        // Sans verrou, le dossier vient peut-être d'être créé : le laisser.
        let Ok(lock) = File::open(dir.join(IN_USE)) else {
            continue;
        };
        if lock.try_lock().is_ok() {
            drop(lock);
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Journal partagé entre le proxy et l'application ; il survit à l'arrêt.
#[derive(Debug, Clone)]
pub struct Journal(Arc<Mutex<Inner>>);

/// Requête qui ouvre un échange.
pub(crate) struct Opening {
    pub method: String,
    pub url: String,
    pub http_version: String,
    pub headers: Vec<CaptureHeader>,
    pub websocket: bool,
}

fn header<'a>(headers: &'a [CaptureHeader], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

impl Journal {
    pub fn new() -> Result<Self, CoreError> {
        Self::in_dir(&std::env::temp_dir())
    }

    fn in_dir(parent: &Path) -> Result<Self, CoreError> {
        let failed =
            |e: std::io::Error| CoreError::new("proxy-start-failed").arg("message", e.to_string());
        remove_abandoned(parent);
        let dir = tempfile::Builder::new()
            .prefix(DIR_PREFIX)
            .tempdir_in(parent)
            .map_err(failed)?;
        let in_use = File::create(dir.path().join(IN_USE)).map_err(failed)?;
        in_use.lock().map_err(failed)?;
        Ok(Self(Arc::new(Mutex::new(Inner {
            entries: VecDeque::new(),
            next: 1,
            revision: 0,
            max_body: u64::MAX,
            dir,
            in_use: Some(in_use),
        }))))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Taille maximale des prochains bodies, en octets.
    pub(crate) fn set_max_body(&self, bytes: u64) {
        self.lock().max_body = bytes;
    }

    pub(crate) fn open(&self, opening: Opening) -> u32 {
        let mut inner = self.lock();
        while inner.entries.len() >= MAX_CAPTURES {
            if let Some(old) = inner.entries.pop_front() {
                old.remove();
            }
        }
        let id = inner.next;
        inner.next += 1;
        inner.revision = inner.revision.wrapping_add(1);
        let file = |side: &str| inner.dir.path().join(format!("{id}-{side}"));
        let entry = Entry {
            capture: Capture {
                id,
                started_at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0.0, |d| d.as_millis() as f64),
                duration_ms: 0.0,
                method: opening.method,
                url: opening.url,
                http_version: opening.http_version,
                status: None,
                state: CaptureState::Open,
                kind: if opening.websocket {
                    CaptureKind::Websocket
                } else {
                    CaptureKind::Http
                },
                content_type: None,
                request_size: 0.0,
                response_size: 0.0,
                error: None,
            },
            started: Instant::now(),
            request_headers: opening.headers,
            response_headers: Vec::new(),
            request: Recorded::new(file("request")),
            response: Recorded::new(file("response")),
            messages: Vec::new(),
        };
        inner.entries.push_back(entry);
        id
    }

    pub(crate) fn respond(&self, id: u32, status: u16, headers: Vec<CaptureHeader>) {
        self.lock().update(id, |entry| {
            entry.capture.status = Some(status);
            entry.capture.content_type = header(&headers, "content-type").map(str::to_owned);
            entry.response_headers = headers;
            let stream = entry
                .capture
                .content_type
                .as_deref()
                .is_some_and(|t| t.starts_with("text/event-stream"));
            if stream {
                entry.capture.kind = CaptureKind::Sse;
            }
            entry.capture.duration_ms = entry.started.elapsed().as_secs_f64() * 1000.0;
        });
    }

    pub(crate) fn body(&self, id: u32, side: Side, bytes: &[u8]) {
        let mut inner = self.lock();
        let limit = inner.max_body;
        inner.update(id, |entry| match side {
            Side::Request => {
                entry.request.write(bytes, limit);
                entry.capture.request_size = entry.request.total as f64;
            }
            Side::Response => {
                entry.response.write(bytes, limit);
                entry.capture.response_size = entry.response.total as f64;
            }
        });
    }

    /// Fin d'un body ; celle de la réponse clôt l'échange.
    pub(crate) fn body_end(&self, id: u32, side: Side, error: Option<String>) {
        self.lock().update(id, |entry| {
            match side {
                Side::Request => {
                    entry.request.file = None;
                    if entry.capture.kind == CaptureKind::Http && entry.request.total > 0 {
                        let mime = header(&entry.request_headers, "content-type").unwrap_or("");
                        let body = entry.request.read();
                        let text = String::from_utf8_lossy(&body);
                        entry.capture.kind =
                            match har::recognize(&entry.capture.method, mime, &text) {
                                Recognized::Http => CaptureKind::Http,
                                Recognized::Graphql => CaptureKind::Graphql,
                                Recognized::Soap => CaptureKind::Soap,
                            };
                    }
                }
                Side::Response => {
                    entry.response.file = None;
                    close(entry, CaptureState::Done);
                }
            }
            if let Some(message) = error {
                entry.capture.error = Some(message);
                close(entry, CaptureState::Failed);
            }
        });
    }

    pub(crate) fn fail(&self, id: u32, message: String) {
        self.lock().update(id, |entry| {
            entry.capture.error = Some(message);
            close(entry, CaptureState::Failed);
        });
    }

    pub(crate) fn message(&self, id: u32, mut message: CaptureMessage) {
        let mut inner = self.lock();
        let limit = usize::try_from(inner.max_body).unwrap_or(usize::MAX);
        inner.update(id, |entry| {
            let size = message.content.len() as f64;
            if message.sent {
                entry.capture.request_size += size;
            } else {
                entry.capture.response_size += size;
            }
            if entry.messages.len() < MAX_MESSAGES {
                let end = message.content.floor_char_boundary(limit);
                message.content.truncate(end);
                entry.messages.push(message);
            }
        });
    }

    /// Connexion WebSocket fermée.
    pub(crate) fn close(&self, id: u32) {
        self.lock().update(id, |entry| {
            if entry.capture.state == CaptureState::Open {
                close(entry, CaptureState::Done);
            }
        });
    }

    /// Plus rien n'arrivera : le proxy est arrêté.
    pub(crate) fn close_all(&self) {
        let mut inner = self.lock();
        for entry in &mut inner.entries {
            if entry.capture.state == CaptureState::Open {
                close(entry, CaptureState::Done);
            }
        }
        inner.revision = inner.revision.wrapping_add(1);
    }

    /// Échanges retenus par `query` ; `None` si le journal n'a pas changé depuis
    /// la révision `known`.
    pub fn captures(&self, query: &CaptureQuery, known: Option<u32>) -> Option<CapturePage> {
        let inner = self.lock();
        if known == Some(inner.revision) {
            return None;
        }
        Some(CapturePage {
            revision: inner.revision,
            total: u32::try_from(inner.entries.len()).unwrap_or(u32::MAX),
            captures: inner
                .entries
                .iter()
                .rev()
                .filter(|entry| entry.matches(query))
                .map(|entry| entry.capture.clone())
                .collect(),
        })
    }

    pub fn detail(&self, id: u32) -> Result<CaptureDetail, CoreError> {
        let inner = self.lock();
        let entry = inner.entry(id)?;
        Ok(CaptureDetail {
            capture: entry.capture.clone(),
            request_headers: entry.request_headers.clone(),
            request_body: entry.request.view(),
            response_headers: entry.response_headers.clone(),
            response_body: entry.response.view(),
            messages: entry.messages(),
        })
    }

    pub fn clear(&self) {
        let mut inner = self.lock();
        for entry in std::mem::take(&mut inner.entries) {
            entry.remove();
        }
        inner.revision = inner.revision.wrapping_add(1);
    }

    /// Efface la capture et son dossier ; à appeler avant de quitter, car une
    /// application peut se terminer sans libérer ses états.
    pub fn erase(&self) {
        self.clear();
        let mut inner = self.lock();
        inner.in_use = None;
        let _ = std::fs::remove_dir_all(inner.dir.path());
    }

    /// HAR 1.2 des échanges `ids`, dans l'ordre de capture ; un WebSocket y porte
    /// ses messages (`_webSocketMessages`, comme Chrome).
    pub fn har(&self, ids: &[u32], version: &str) -> Result<String, CoreError> {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let exchanges = ids
            .iter()
            .map(|id| self.detail(*id).map(exchange))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(har::export(&exchanges, version))
    }

    /// HAR destiné à devenir des requêtes : refusé si le body d'une requête est
    /// incomplet, la requête importée serait fausse sans le dire.
    pub fn har_to_import(&self, ids: &[u32], version: &str) -> Result<String, CoreError> {
        {
            let inner = self.lock();
            for id in ids {
                let entry = inner.entry(*id)?;
                if entry.request.truncated() {
                    return Err(CoreError::new("proxy-request-truncated")
                        .arg("url", entry.capture.url.as_str()));
                }
            }
        }
        self.har(ids, version)
    }
}

fn close(entry: &mut Entry, state: CaptureState) {
    entry.capture.state = state;
    entry.capture.duration_ms = entry.started.elapsed().as_secs_f64() * 1000.0;
}

fn exchange(detail: CaptureDetail) -> Exchange {
    let pairs = |headers: Vec<CaptureHeader>| headers.into_iter().map(|h| (h.name, h.value));
    let request_type = header(&detail.request_headers, "content-type")
        .unwrap_or_default()
        .to_owned();
    let capture = detail.capture;
    let started =
        time::OffsetDateTime::UNIX_EPOCH + time::Duration::milliseconds(capture.started_at as i64);
    Exchange {
        started: started
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        time_ms: capture.duration_ms,
        method: capture.method,
        url: capture.url,
        http_version: capture.http_version,
        request_headers: pairs(detail.request_headers).collect(),
        // Le HAR n'a pas d'encodage pour un body de requête binaire.
        request_body: detail
            .request_body
            .filter(|body| !body.binary)
            .map(|body| (request_type, body.content)),
        status: capture.status.unwrap_or(0),
        status_text: String::new(),
        response_headers: pairs(detail.response_headers).collect(),
        response_body: detail.response_body.map(|body| {
            let mime = capture.content_type.unwrap_or_default();
            (mime, body.content, body.binary)
        }),
        frames: (capture.kind == CaptureKind::Websocket).then(|| {
            detail
                .messages
                .into_iter()
                .map(|message| Frame {
                    sent: message.sent,
                    binary: message.binary,
                    data: message.content,
                })
                .collect()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opening(url: &str) -> Opening {
        Opening {
            method: "POST".into(),
            url: url.into(),
            http_version: "HTTP/1.1".into(),
            headers: vec![CaptureHeader {
                name: "Content-Type".into(),
                value: "application/json".into(),
            }],
            websocket: false,
        }
    }

    #[test]
    fn bodies_are_cut_at_the_limit_and_cannot_be_imported() {
        let journal = Journal::new().unwrap();
        journal.set_max_body(5);
        let id = journal.open(opening("http://h.test/a"));
        journal.body(id, Side::Request, "abc".as_bytes());
        journal.body(id, Side::Request, "déf".as_bytes());
        journal.body_end(id, Side::Request, None);
        let detail = journal.detail(id).unwrap();
        let body = detail.request_body.unwrap();
        assert!(body.truncated && !body.binary);
        assert_eq!(body.content, "abcd");
        assert_eq!(detail.capture.request_size, 7.0);
        assert_eq!(
            journal.har_to_import(&[id], "1").unwrap_err().code,
            "proxy-request-truncated"
        );
        assert!(journal.har(&[id], "1").is_ok());
    }

    #[test]
    fn filters_revisions_and_eviction() {
        let journal = Journal::new().unwrap();
        for n in 0..MAX_CAPTURES + 3 {
            let id = journal.open(opening(&format!("http://h.test/{n}")));
            journal.respond(id, if n % 2 == 0 { 200 } else { 404 }, Vec::new());
        }
        let page = journal.captures(&CaptureQuery::default(), None).unwrap();
        assert_eq!(page.captures.len(), MAX_CAPTURES);
        assert_eq!(page.captures[0].url, "http://h.test/2002");
        assert!(
            journal
                .captures(&CaptureQuery::default(), Some(page.revision))
                .is_none()
        );
        let query = CaptureQuery {
            url: "/2002".into(),
            method: "post".into(),
            status: "2".into(),
            content: "HTTP".into(),
        };
        assert_eq!(journal.captures(&query, None).unwrap().captures.len(), 1);
        // Le premier a été oublié ; ce qui arrive encore pour lui est sans effet.
        journal.body(1, Side::Response, b"x");
        assert_eq!(journal.detail(1).unwrap_err().code, "proxy-capture-unknown");
        journal.clear();
        assert_eq!(journal.captures(&query, None).unwrap().total, 0);
    }

    #[test]
    fn a_capture_leaves_nothing_behind() {
        let parent = tempfile::tempdir().unwrap();
        let dirs = || std::fs::read_dir(parent.path()).unwrap().count();
        // Reste d'un plantage : le dossier existe, son verrou n'est plus tenu.
        let crashed = parent.path().join(format!("{DIR_PREFIX}old"));
        std::fs::create_dir(&crashed).unwrap();
        std::fs::write(crashed.join(IN_USE), "").unwrap();
        std::fs::write(crashed.join("1-response"), "secret").unwrap();

        let first = Journal::in_dir(parent.path()).unwrap();
        assert!(!crashed.exists());
        // La capture d'une autre application en marche reste.
        let second = Journal::in_dir(parent.path()).unwrap();
        assert_eq!(dirs(), 2);
        first.erase();
        second.erase();
        assert_eq!(dirs(), 0);
    }
}
