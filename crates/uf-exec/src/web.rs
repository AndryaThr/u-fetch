//! Réseau du navigateur : `fetch` et `WebSocket`, tenus par la page (plan 66).
//!
//! L'hôte JavaScript (`apps/web/src/core/net.ts`) reçoit les demandes par les
//! imports `uf` et rend les nouvelles par les exports `uf_*`, depuis le worker du
//! cœur. Un export ne bloque jamais : c'est lui qui débloque les autres threads.
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uf_model::CoreError;

use crate::body::{BodyStore, Destination};
use crate::http::{
    ExecEvent, ExecId, Header, Live, Measured, RequestBody, ResolvedRequest, Sink, Timings,
    Transfer, conclude,
};
use crate::inspect::{ConnectionInfo, InspectKind, Inspections};
use crate::payload::{Piece, pieces};

#[link(wasm_import_module = "uf")]
unsafe extern "C" {
    fn fetch(call: u32, head: *const u8, head_len: usize, body: *const u8, body_len: usize);
    fn fetch_resume(call: u32);
    fn fetch_abort(call: u32);
    fn socket_open(call: u32, options: *const u8, len: usize);
    fn socket_send(call: u32, binary: u32, data: *const u8, len: usize);
    fn socket_close(call: u32, code: u32, reason: *const u8, len: usize);
}

/// Réserve `len` octets que l'hôte remplit, puis rend par un autre export.
#[unsafe(no_mangle)]
extern "C" fn uf_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// Reprend un bloc de [`uf_alloc`].
///
/// # Safety
/// `data` vient de `uf_alloc(len)` et n'a pas encore été repris.
pub unsafe fn take(data: *mut u8, len: usize) -> Vec<u8> {
    // SAFETY : garanti par l'appelant.
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, len)) }.into_vec()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

static NEXT_CALL: AtomicU32 = AtomicU32::new(1);

// --- fetch ---------------------------------------------------------------------

struct Active {
    id: ExecId,
    transfer: Transfer,
    store: BodyStore,
    inspections: Inspections,
    calls: Calls,
    down: usize,
    up: usize,
    url: String,
}

/// Un échange, sorti de la table pendant qu'une nouvelle est traitée : ce
/// qu'elle déclenche peut l'annuler ou en lancer un autre sans se bloquer.
enum Slot {
    Idle(Box<Active>),
    Busy {
        cancelled: bool,
        /// Réponse à la question posée avant un gros fichier.
        accepted: Option<Option<Destination>>,
    },
}

static ACTIVE: LazyLock<Mutex<HashMap<u32, Slot>>> = LazyLock::new(Mutex::default);

/// Appel en cours de chaque envoi.
type Calls = Arc<Mutex<HashMap<ExecId, u32>>>;

/// Requête telle que l'attend `fetch`.
#[derive(Serialize)]
struct Head<'a> {
    method: String,
    url: &'a str,
    headers: Vec<(&'a str, &'a str)>,
    body: bool,
    follow: bool,
    timeout: Option<u64>,
    /// Le délai ne compte plus, après les en-têtes, que le temps sans donnée.
    idle: bool,
}

/// En-têtes de la réponse.
#[derive(Deserialize)]
struct Answer {
    status: u16,
    reason: String,
    headers: Vec<(String, String)>,
}

/// Fin de l'échange. Les mesures manquent si le serveur ne les autorise pas
/// (`Timing-Allow-Origin`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct End {
    url: String,
    redirected: bool,
    timings: Timings,
}

/// Le navigateur choisit son proxy et n'en dit rien.
pub fn has_proxy(_request: &ResolvedRequest) -> bool {
    true
}

pub(crate) struct Backend {
    store: BodyStore,
    inspections: Inspections,
    calls: Calls,
}

impl Backend {
    pub fn start(store: BodyStore, inspections: Inspections) -> Self {
        Self {
            store,
            inspections,
            calls: Calls::default(),
        }
    }

    pub fn send(&self, id: ExecId, mut request: ResolvedRequest, sink: Sink, live: Option<Live>) {
        // Le navigateur décompresse lui-même.
        request.settings.decompress = Some(false);
        let transfer = Transfer::new(id, &mut request, None, sink, live);
        launch(
            Active {
                id,
                transfer,
                store: self.store.clone(),
                inspections: self.inspections.clone(),
                calls: self.calls.clone(),
                down: 0,
                up: 0,
                url: request.url.clone(),
            },
            &request,
        );
    }

    pub fn resume(&self, id: ExecId) {
        if let Some(call) = lock(&self.calls).get(&id) {
            // SAFETY : aucun pointeur.
            unsafe { fetch_resume(*call) }
        }
    }

    pub fn accept(&self, id: ExecId, destination: Option<Destination>) {
        let Some(call) = lock(&self.calls).get(&id).copied() else {
            return;
        };
        match lock(&ACTIVE).get_mut(&call) {
            Some(Slot::Busy { accepted, .. }) => *accepted = Some(destination),
            Some(Slot::Idle(held)) => held.transfer.accept(destination),
            None => return,
        }
        // SAFETY : aucun pointeur.
        unsafe { fetch_resume(call) }
    }

    pub fn cancel(&self, id: ExecId) {
        let Some(call) = lock(&self.calls).get(&id).copied() else {
            return;
        };
        let mut active = lock(&ACTIVE);
        match active.get_mut(&call) {
            Some(Slot::Busy { cancelled, .. }) => *cancelled = true,
            Some(Slot::Idle(_)) => {
                let Some(Slot::Idle(held)) = active.remove(&call) else {
                    return;
                };
                drop(active);
                cancelled(call, *held);
            }
            None => {}
        }
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let ids: Vec<ExecId> = lock(&self.calls).keys().copied().collect();
        for id in ids {
            self.cancel(id);
        }
    }
}

fn cancelled(call: u32, held: Active) {
    // SAFETY : aucun pointeur.
    unsafe { fetch_abort(call) }
    let measured = Measured {
        url: held.url.clone(),
        ..Measured::default()
    };
    over(call, held, Err(None), measured);
}

fn launch(mut held: Active, request: &ResolvedRequest) {
    match body_of(request) {
        Err(error) => (held.transfer.sink)(ExecEvent::Failed { error }),
        Ok((body, kind)) => {
            let call = NEXT_CALL.fetch_add(1, Ordering::Relaxed);
            let mut headers: Vec<(&str, &str)> = request
                .headers
                .iter()
                .filter(|h| kind.is_none() || !h.name.eq_ignore_ascii_case("content-type"))
                .map(|h| (h.name.as_str(), h.value.as_str()))
                .collect();
            if let Some(kind) = &kind {
                headers.push(("content-type", kind));
            }
            let head = Head {
                method: request.method.trim().to_ascii_uppercase(),
                url: &request.url,
                headers: headers.clone(),
                body: request.body != RequestBody::None,
                follow: request.settings.follow_redirects.unwrap_or(true),
                timeout: request.settings.timeout_ms.filter(|ms| *ms > 0),
                idle: request.reception.idle,
            };
            let head = serde_json::to_vec(&head).unwrap_or_default();
            held.up = body.len();
            if let Some(recorder) = held.transfer.recorder.as_mut() {
                let mut text = format!("{} {}\r\n", request.method, request.url);
                for (name, value) in &headers {
                    text.push_str(&format!("{name}: {value}\r\n"));
                }
                recorder.bytes(InspectKind::Headers, true, text.as_bytes());
                recorder.bytes(InspectKind::Data, true, &body);
            }
            lock(&held.calls).insert(held.id, call);
            lock(&ACTIVE).insert(call, Slot::Idle(Box::new(held)));
            // SAFETY : l'hôte copie les deux blocs avant de rendre la main.
            unsafe { fetch(call, head.as_ptr(), head.len(), body.as_ptr(), body.len()) }
        }
    }
}

/// Body entier : `fetch` n'envoie pas de flux sans HTTP/2.
fn body_of(request: &ResolvedRequest) -> Result<(Vec<u8>, Option<String>), CoreError> {
    use std::io::Read;
    if request.digest.is_some() {
        return Err(CoreError::new("browser-unsupported").arg("feature", "Digest, NTLM"));
    }
    let (pieces, kind) = pieces(&request.body)?;
    let mut out = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Bytes(bytes) => out.extend_from_slice(&bytes),
            Piece::File(mut file, _) => {
                file.read_to_end(&mut out)
                    .map_err(|e| CoreError::new("http-failed").arg("message", e.to_string()))?;
            }
        }
    }
    Ok((out, kind))
}

const HEAD: u32 = 0;
const CHUNK: u32 = 1;
const END: u32 = 2;

/// Morceau accepté, refusé pour l'instant, ou échange fini.
const TAKEN: u32 = 0;
const PAUSED: u32 = 1;
const OVER: u32 = 2;

/// Nouvelle d'un `fetch` : en-têtes, morceau du body ou fin (JSON : [`End`] ou une
/// erreur). Un morceau refusé est à représenter après `fetch_resume`.
#[unsafe(no_mangle)]
extern "C" fn uf_fetch_event(call: u32, kind: u32, data: *mut u8, len: usize) -> u32 {
    // SAFETY : l'hôte rend un bloc de `uf_alloc`, une seule fois.
    let data = unsafe { take(data, len) };
    let held = {
        let mut active = lock(&ACTIVE);
        let busy = Slot::Busy {
            cancelled: false,
            accepted: None,
        };
        match active.insert(call, busy) {
            Some(Slot::Idle(held)) => held,
            _ => {
                active.remove(&call);
                return OVER;
            }
        }
    };
    let mut held = held;
    let result = match kind {
        HEAD => {
            head(&mut held.transfer, &data);
            TAKEN
        }
        CHUNK => match held.transfer.receive(&data) {
            crate::http::Received::Taken => {
                held.down += data.len();
                if let Some(recorder) = held.transfer.recorder.as_mut() {
                    recorder.bytes(InspectKind::Data, false, &data);
                }
                held.transfer.progress(held.down as f64, held.up as f64);
                TAKEN
            }
            crate::http::Received::Pause => PAUSED,
            crate::http::Received::Stop => {
                end(call, *held, br#"{"code":"http-body-write"}"#);
                return OVER;
            }
        },
        END => {
            end(call, *held, &data);
            return OVER;
        }
        _ => OVER,
    };
    let mut active = lock(&ACTIVE);
    match active.get_mut(&call) {
        Some(Slot::Busy {
            cancelled: true, ..
        }) => {
            active.remove(&call);
            drop(active);
            cancelled(call, *held);
            return OVER;
        }
        Some(Slot::Busy { accepted, .. }) => {
            if let Some(destination) = accepted.take() {
                held.transfer.accept(destination);
            }
        }
        _ => {}
    }
    active.insert(call, Slot::Idle(held));
    result
}

fn head(transfer: &mut Transfer, data: &[u8]) {
    let Ok(answer) = serde_json::from_slice::<Answer>(data) else {
        return;
    };
    transfer.status = answer.status;
    transfer.reason = answer.reason;
    transfer.headers = answer
        .headers
        .into_iter()
        // Déjà décompressé : l'annoncer empêcherait de lire un flux.
        .filter(|(name, _)| !name.eq_ignore_ascii_case("content-encoding"))
        .map(|(name, value)| Header::new(name, value))
        .collect();
    if let Some(recorder) = transfer.recorder.as_mut() {
        let mut text = format!("{} {}\r\n", transfer.status, transfer.reason);
        for header in &transfer.headers {
            text.push_str(&format!("{}: {}\r\n", header.name, header.value));
        }
        recorder.bytes(InspectKind::Headers, false, text.as_bytes());
    }
    transfer.headed();
}

fn end(call: u32, held: Active, data: &[u8]) {
    let mut measured = Measured {
        url: held.url.clone(),
        ..Measured::default()
    };
    let result = match serde_json::from_slice::<End>(data) {
        Ok(end) => {
            measured.timings = end.timings;
            measured.url = end.url;
            measured.redirects = u32::from(end.redirected);
            Ok(())
        }
        Err(_) => {
            let error = serde_json::from_slice(data)
                .unwrap_or_else(|_| CoreError::new("browser-blocked").arg("url", ""));
            Err(Some(if error.code == "http-timeout" {
                held.transfer.timed_out()
            } else {
                error
            }))
        }
    };
    over(call, held, result, measured);
}

fn over(call: u32, mut held: Active, result: Result<(), Option<CoreError>>, measured: Measured) {
    lock(&ACTIVE).remove(&call);
    if let Some(recorder) = held.transfer.recorder.take() {
        let inspection = recorder.finish(ConnectionInfo::default(), None);
        held.inspections.insert(held.id, inspection);
    }
    let (event, again) = conclude(held.id, &mut held.transfer, result, measured, &held.store);
    if let Some((mut request, _)) = again {
        let sink = std::mem::replace(&mut held.transfer.sink, Box::new(|_| {}));
        let live = held.transfer.live.take();
        request.settings.decompress = Some(false);
        held.transfer = Transfer::new(held.id, &mut request, None, sink, live);
        return launch(held, &request);
    }
    lock(&held.calls).remove(&held.id);
    (held.transfer.sink)(event);
}

// --- WebSocket -------------------------------------------------------------------

/// Nouvelle d'un WebSocket.
#[derive(Debug)]
pub(crate) enum Signal {
    /// Sous-protocole choisi.
    Open(String),
    Text(String),
    Binary(Vec<u8>),
    Close(u16, String),
}

static SOCKETS: LazyLock<Mutex<HashMap<u32, mpsc::UnboundedSender<Signal>>>> =
    LazyLock::new(Mutex::default);

/// WebSocket ouvert par la page ; lâché, il se ferme.
#[derive(Debug)]
pub(crate) struct Socket(u32);

impl Socket {
    pub fn open(url: &str, protocols: &[String]) -> (Self, mpsc::UnboundedReceiver<Signal>) {
        let call = NEXT_CALL.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::unbounded_channel();
        lock(&SOCKETS).insert(call, tx);
        let options = serde_json::to_vec(&(url, protocols)).unwrap_or_default();
        // SAFETY : l'hôte copie le bloc avant de rendre la main.
        unsafe { socket_open(call, options.as_ptr(), options.len()) }
        (Self(call), rx)
    }

    pub fn send(&self, binary: bool, data: &[u8]) {
        // SAFETY : idem.
        unsafe { socket_send(self.0, u32::from(binary), data.as_ptr(), data.len()) }
    }

    pub fn close(&self, code: u16, reason: &str) {
        // SAFETY : idem.
        unsafe { socket_close(self.0, u32::from(code), reason.as_ptr(), reason.len()) }
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        lock(&SOCKETS).remove(&self.0);
        self.close(1000, "");
    }
}

/// Nouvelle d'un WebSocket : 0 ouvert, 1 texte, 2 binaire, 3 fermé (`code`).
#[unsafe(no_mangle)]
extern "C" fn uf_socket_event(call: u32, kind: u32, code: u32, data: *mut u8, len: usize) {
    // SAFETY : l'hôte rend un bloc de `uf_alloc`, une seule fois.
    let data = unsafe { take(data, len) };
    let text = |data: Vec<u8>| String::from_utf8_lossy(&data).into_owned();
    let signal = match kind {
        0 => Signal::Open(text(data)),
        1 => Signal::Text(text(data)),
        2 => Signal::Binary(data),
        _ => Signal::Close(u16::try_from(code).unwrap_or(1006), text(data)),
    };
    let mut sockets = lock(&SOCKETS);
    let over = matches!(signal, Signal::Close(..));
    if let Some(tx) = sockets.get(&call) {
        let _ = tx.send(signal);
    }
    if over {
        sockets.remove(&call);
    }
}
