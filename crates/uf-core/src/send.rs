//! Envoi bloquant par le moteur HTTP : `pm.sendRequest`, téléchargements,
//! runner. L'UI garde l'envoi en flux ([`Streams`]).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::Duration;

use uf_exec::{ExecEvent, ExecId, HttpEngine, ResolvedRequest, ResponseMeta};
use uf_model::CoreError;

use crate::runner::AttachedToken;
use crate::secrets::SecretStore;

/// Période de relève d'une demande d'annulation.
const CANCEL_POLL: Duration = Duration::from_millis(50);

/// Réponse complète d'un envoi bloquant.
#[derive(Debug, Clone)]
pub struct Exchange {
    pub meta: ResponseMeta,
    pub body: Vec<u8>,
}

/// Requête sans collection : ni variables, ni auth, réglages par défaut.
pub fn plain(method: &str, url: &str) -> Result<ResolvedRequest, CoreError> {
    use uf_model::record::FromNode as _;
    let empty = uf_model::node::Node::Map(uf_model::node::Map::new());
    Ok(ResolvedRequest {
        method: method.to_owned(),
        url: url.to_owned(),
        headers: Vec::new(),
        body: uf_exec::RequestBody::None,
        settings: uf_model::settings::RequestDefaults::from_node(empty, "")?,
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
        graphql: None,
        decode: None,
        inspect: None,
        llm: None,
        reception: uf_exec::Reception::default(),
    })
}

/// Envoie `request` et attend la fin ; le body est lu puis retiré du `BodyStore`.
pub fn wait(engine: &HttpEngine, request: ResolvedRequest) -> Result<Exchange, CoreError> {
    wait_unless(engine, request, &|| false)
}

/// [`wait`], interrompu dès que `cancelled` devient vrai (`request-cancelled`).
pub fn wait_unless(
    engine: &HttpEngine,
    request: ResolvedRequest,
    cancelled: &dyn Fn() -> bool,
) -> Result<Exchange, CoreError> {
    let (tx, rx) = std::sync::mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    let mut asked = false;
    loop {
        let event = match rx.recv_timeout(CANCEL_POLL) {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Le moteur répond par `Cancelled` ; ne le demander qu'une fois.
                if !asked && cancelled() {
                    asked = true;
                    engine.cancel(id);
                }
                continue;
            }
            other => other,
        };
        match event {
            Ok(ExecEvent::Done { meta }) => {
                let body = engine
                    .store()
                    .read(id, 0, u64::MAX)
                    .and_then(Result::ok)
                    .unwrap_or_default();
                engine.store().remove(id);
                return Ok(Exchange { meta, body });
            }
            Ok(ExecEvent::Failed { error }) => {
                engine.store().remove(id);
                return Err(error);
            }
            Ok(ExecEvent::Cancelled) | Err(_) => {
                engine.store().remove(id);
                return Err(CoreError::new("request-cancelled"));
            }
            Ok(_) => {}
        }
    }
}

/// Fin d'un envoi en flux : ce qui est réellement parti, et sa réponse.
#[derive(Debug)]
pub struct Finished {
    pub exec_id: ExecId,
    pub request: ResolvedRequest,
    pub meta: ResponseMeta,
    /// Jeton obtenu en cours de route, à masquer dans l'historique.
    pub renewed_token: Option<String>,
}

/// Envois en flux de l'UI. Un jeton OAuth 2 refusé (401) est renouvelé et la
/// requête renvoyée une seule fois, sans que l'UI voie passer le refus.
#[derive(Debug, Clone)]
pub struct Streams {
    engine: Arc<HttpEngine>,
    secrets: Arc<dyn SecretStore>,
    /// Envois refusés dont le jeton est en cours de renouvellement.
    renewing: Arc<Mutex<HashSet<ExecId>>>,
}

impl Streams {
    pub fn new(engine: Arc<HttpEngine>, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            engine,
            secrets,
            renewing: Arc::default(),
        }
    }

    fn renewing(&self) -> MutexGuard<'_, HashSet<ExecId>> {
        self.renewing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Interrompt l'envoi `id` ; entre un 401 et le renvoi, renonce au renvoi.
    pub fn cancel(&self, id: ExecId) {
        if !self.renewing().remove(&id) {
            self.engine.cancel(id);
        }
    }

    /// Lance l'envoi et rend la main aussitôt. `finished` est appelé hors du
    /// thread du moteur si une réponse complète est arrivée.
    pub fn send(
        &self,
        request: ResolvedRequest,
        oauth: Option<AttachedToken>,
        sink: impl Fn(ExecEvent) + Clone + Send + 'static,
        finished: impl FnOnce(Finished) + Send + 'static,
    ) -> ExecId {
        let (done_tx, done_rx) = mpsc::channel();
        let forward = move |event: ExecEvent| {
            if let ExecEvent::Done { meta } = &event {
                let _ = done_tx.send(meta.clone());
            }
            sink(event);
        };
        // Événements d'un 401 qui sera peut-être remplacé.
        let (refused_tx, refused_rx) = mpsc::channel();
        let held = Mutex::new(Vec::new());
        let hold = oauth.is_some();
        let direct = forward.clone();
        let exec_id = self.engine.send(request.clone(), move |event| {
            let mut held = held.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match &event {
                ExecEvent::Headers { status, .. } => {
                    held.clear();
                    if hold && *status == 401 {
                        held.push(event);
                        return;
                    }
                }
                ExecEvent::Progress { .. } if !held.is_empty() => {
                    held.push(event);
                    return;
                }
                ExecEvent::Done { .. } if !held.is_empty() => {
                    held.push(event);
                    let _ = refused_tx.send(std::mem::take(&mut *held));
                    return;
                }
                _ => {}
            }
            direct(event);
        });
        let streams = self.clone();
        std::thread::spawn(move || {
            let mut request = request;
            let mut renewed_token = None;
            // L'émetteur disparaît avec l'envoi : aucune attente si rien n'est retenu.
            if let (Ok(refused), Some(attached)) = (refused_rx.recv(), oauth) {
                streams.renewing().insert(exec_id);
                let renewed = attached.renewed(streams.secrets.as_ref());
                if !streams.renewing().remove(&exec_id) {
                    streams.engine.store().remove(exec_id);
                    forward(ExecEvent::Cancelled);
                    return;
                }
                if let Some((mut resolved, token)) = renewed {
                    if let Some(secrets) = &request.inspect {
                        let mut secrets = secrets.clone();
                        secrets.push(token.clone());
                        resolved.inspect = Some(secrets);
                    }
                    request = resolved.clone();
                    renewed_token = Some(token);
                    streams.engine.resend(exec_id, resolved, forward);
                } else {
                    refused.into_iter().for_each(forward);
                }
            } else {
                drop(forward);
            }
            if let Ok(meta) = done_rx.recv() {
                finished(Finished {
                    exec_id,
                    request,
                    meta,
                    renewed_token,
                });
            }
        });
        exec_id
    }
}
