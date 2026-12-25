//! La page web : ses fichiers, et l'hôte qu'elle est pour les commandes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use uf_app::Host;
use uf_app::command::WriteFile;
use uf_core::CoreError;

use crate::files::Files;

/// Interface web construite par `yarn web:build`, embarquée dans le binaire.
#[derive(rust_embed::RustEmbed)]
#[folder = "../../apps/web/dist"]
#[allow_missing = true]
struct Web;

const CSP: &str = "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; \
     script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'self'; \
     object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub async fn web(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        path => path,
    };
    let Some(file) = Web::get(path) else {
        let status = StatusCode::NOT_FOUND;
        return if path == "index.html" {
            (
                status,
                "web interface missing: run `yarn web:build` first\n",
            )
                .into_response()
        } else {
            status.into_response()
        };
    };
    // Vite met l'empreinte du contenu dans le nom des fichiers d'`assets/`.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, content_type(path)),
            (header::CACHE_CONTROL, cache),
            (header::CONTENT_SECURITY_POLICY, CSP),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        file.data.into_owned(),
    )
        .into_response()
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Hôte des tâches sans page : personne pour répondre à un dialogue.
pub struct Nobody;

impl Host for Nobody {
    fn pick_file(&self, _: &str, _: &[&str]) -> Option<PathBuf> {
        None
    }
    fn pick_folder(&self) -> Option<PathBuf> {
        None
    }
    fn save_file(&self, _: &str, _: WriteFile<'_>) -> Result<Option<String>, CoreError> {
        Ok(None)
    }
    fn open_window(&self, _: &str) -> Result<(), CoreError> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Err("no page is open".to_owned())
    }
}

/// Une page connectée : les dialogues s'ouvrent chez elle.
pub struct Page {
    /// Messages vers la page ; faux quand elle est partie.
    send: Box<dyn Fn(Value) -> bool + Send + Sync>,
    files: Arc<Files>,
    next: AtomicU64,
    /// Questions sans réponse. Vidé au départ de la page : l'attente s'arrête.
    waiting: Mutex<Option<HashMap<u64, mpsc::Sender<Value>>>>,
}

impl Page {
    pub fn new(send: impl Fn(Value) -> bool + Send + Sync + 'static, files: Arc<Files>) -> Self {
        Self {
            send: Box::new(send),
            files,
            next: AtomicU64::new(1),
            waiting: Mutex::new(Some(HashMap::new())),
        }
    }

    fn ask(&self, question: Value) -> Option<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (answer, received) = mpsc::channel();
        self.waiting
            .lock()
            .expect("verrou")
            .as_mut()?
            .insert(id, answer);
        if !(self.send)(json!({ "ask": id, "question": question })) {
            return None;
        }
        received.recv().ok().filter(|value| !value.is_null())
    }

    pub fn answer(&self, id: u64, value: Value) {
        let waiting = self
            .waiting
            .lock()
            .expect("verrou")
            .as_mut()
            .and_then(|waiting| waiting.remove(&id));
        if let Some(waiting) = waiting {
            let _ = waiting.send(value);
        }
    }

    /// La page est partie : les questions en attente valent « annulé ».
    pub fn leave(&self) {
        self.waiting.lock().expect("verrou").take();
    }
}

impl Host for Page {
    fn pick_file(&self, _: &str, extensions: &[&str]) -> Option<PathBuf> {
        let id = self.ask(json!({ "kind": "file", "extensions": extensions }))?;
        self.files.take(id.as_str()?)
    }

    /// Un navigateur ne donne pas le chemin d'un dossier : l'utilisateur l'écrit.
    fn pick_folder(&self) -> Option<PathBuf> {
        let mut refused = Value::Null;
        loop {
            let answer = self.ask(json!({ "kind": "folder", "refused": refused }))?;
            let typed = answer.as_str()?.trim();
            let path = uf_core::collections::expand_home(typed);
            if path.is_absolute() && path.is_dir() {
                return Some(path);
            }
            refused = typed.into();
        }
    }

    fn save_file(&self, name: &str, write: WriteFile<'_>) -> Result<Option<String>, CoreError> {
        let (id, path) = self.files.place(name).map_err(|e| {
            CoreError::new("io")
                .arg("path", name)
                .arg("message", e.to_string())
        })?;
        write(&path)?;
        self.files.publish(id.clone(), path);
        let sent = (self.send)(json!({ "save": id, "name": name }));
        Ok(sent.then(|| name.to_owned()))
    }

    fn open_window(&self, page: &str) -> Result<(), CoreError> {
        (self.send)(json!({ "open": page }));
        Ok(())
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        if (self.send)(json!({ "open": url })) {
            Ok(())
        } else {
            Err("the page is closed".to_owned())
        }
    }
}
