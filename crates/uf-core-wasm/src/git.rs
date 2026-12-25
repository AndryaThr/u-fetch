//! Réseau et comptes de git (plan 68) : les requêtes passent par la page, ou par son
//! relais ; les jetons sont dans le coffre.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use uf_core::ErrorArg;
use uf_core::exec::{Header, HttpEngine, RequestBody};
use uf_core::git::{HttpAnswer, HttpAsk, Web};
use uf_core::secrets::SecretStore;

pub struct Remote {
    engine: HttpEngine,
    secrets: Arc<dyn SecretStore>,
    ask: fn(Value) -> Option<Value>,
    /// Comptes déjà lus : une opération git fait plusieurs requêtes.
    known: Mutex<HashMap<String, String>>,
}

impl Remote {
    pub fn new(secrets: Arc<dyn SecretStore>, ask: fn(Value) -> Option<Value>) -> Self {
        Self {
            engine: HttpEngine::start(),
            secrets,
            ask,
            known: Mutex::default(),
        }
    }
}

impl Web for Remote {
    fn send(&self, ask: HttpAsk) -> Result<HttpAnswer, String> {
        let method = if ask.body.is_some() { "POST" } else { "GET" };
        let text = |error: uf_core::CoreError| match error.args.get("message") {
            Some(ErrorArg::Text(message)) => format!("{}: {message}", error.code),
            _ => error.code,
        };
        let mut request = uf_core::send::plain(method, &ask.url).map_err(text)?;
        request.headers = ask
            .headers
            .into_iter()
            .map(|(name, value)| Header::new(name, value))
            .collect();
        request.body = ask.body.map_or(RequestBody::None, RequestBody::Bytes);
        let answer = uf_core::send::wait(&self.engine, request).map_err(text)?;
        Ok(HttpAnswer {
            status: answer.meta.status,
            body: answer.body,
        })
    }

    fn authorization(&self, url: &str, refused: bool) -> Option<String> {
        let (scheme, rest) = url.split_once("://")?;
        let host = rest.split('/').next()?.rsplit('@').next()?;
        // Un compte vaut pour tout le serveur, comme pour les credential helpers.
        let name = format!("git:{scheme}://{host}");
        let remember = |value: &str| {
            let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            known.insert(name.clone(), value.to_owned());
        };
        let held = self
            .known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&name)
            .cloned();
        let known = held.or_else(|| self.secrets.get(&name).inspect(|value| remember(value)));
        if !refused {
            return known;
        }
        let question = json!({ "kind": "git", "host": host, "refused": known.is_some() });
        let answer = (self.ask)(question)?;
        let (user, token) = (answer[0].as_str()?, answer[1].as_str()?);
        let value = format!("Basic {}", STANDARD.encode(format!("{user}:{token}")));
        remember(&value);
        // Coffre refusé : le compte sert jusqu'à la fermeture de la page.
        let _ = self.secrets.set(&name, &value);
        Some(value)
    }
}
