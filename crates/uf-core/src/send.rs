//! Envoi bloquant par le moteur HTTP : `pm.sendRequest`, téléchargements,
//! runner. L'UI garde l'envoi en flux (`HttpEngine::send` + événements).

use uf_exec::{ExecEvent, HttpEngine, ResolvedRequest, ResponseMeta};
use uf_model::CoreError;

/// Réponse complète d'un envoi bloquant.
#[derive(Debug, Clone)]
pub struct Exchange {
    pub meta: ResponseMeta,
    pub body: Vec<u8>,
}

/// Envoie `request` et attend la fin ; le body est lu puis retiré du `BodyStore`.
pub fn wait(engine: &HttpEngine, request: ResolvedRequest) -> Result<Exchange, CoreError> {
    let (tx, rx) = std::sync::mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    loop {
        match rx.recv() {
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
