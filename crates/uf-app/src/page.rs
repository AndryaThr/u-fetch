//! Une page web pour hôte : elle appelle les commandes par messages JSON, d'un
//! navigateur à l'agent (WebSocket, plan 67) ou au cœur WASM (worker, plan 66).
//!
//! - page → cœur : `{id, command, args}` et `{answer, value}` ; un flux est un
//!   argument `{"$channel": n}` ;
//! - cœur → page : `{id, value}` ou `{id, error}`, `{channel, message}`,
//!   `{ask, question}`, `{save, name}`, `{open}`.

#![allow(missing_debug_implementations)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use uf_core::CoreError;

use crate::command::{App, Args, Command, Host, Sink, WriteFile};

/// Fichiers échangés avec la page, désignés par un identifiant.
pub trait Files: Send + Sync {
    /// Fichier choisi par l'utilisateur, déjà déposé par la page.
    fn take(&self, id: &str) -> Option<PathBuf>;
    /// Réserve un fichier à écrire sous `name`.
    fn place(&self, name: &str) -> std::io::Result<(String, PathBuf)>;
    /// Le fichier est écrit : la page peut le télécharger.
    fn publish(&self, id: &str, path: &Path);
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

/// La page connectée : les dialogues s'ouvrent chez elle.
struct Page {
    /// Messages vers la page ; faux quand elle est partie.
    out: Sink,
    files: Arc<dyn Files>,
    next: AtomicU64,
    /// Questions sans réponse. Vidé au départ de la page : l'attente s'arrête.
    waiting: Mutex<Option<HashMap<u64, mpsc::Sender<Value>>>>,
}

impl Page {
    fn send(&self, message: Value) -> bool {
        (self.out)(message.to_string())
    }

    fn ask(&self, question: Value) -> Option<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (answer, received) = mpsc::channel();
        self.waiting
            .lock()
            .expect("verrou")
            .as_mut()?
            .insert(id, answer);
        if !self.send(json!({ "ask": id, "question": question })) {
            return None;
        }
        received.recv().ok().filter(|value| !value.is_null())
    }

    fn answer(&self, id: u64, value: Value) {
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
    fn leave(&self) {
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
        self.files.publish(&id, &path);
        let sent = self.send(json!({ "save": id, "name": name }));
        Ok(sent.then(|| name.to_owned()))
    }

    fn open_window(&self, page: &str) -> Result<(), CoreError> {
        self.send(json!({ "open": page }));
        Ok(())
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        if self.send(json!({ "open": url })) {
            Ok(())
        } else {
            Err("the page is closed".to_owned())
        }
    }

    #[cfg(target_os = "wasi")]
    fn sign_in_address(&self) -> Option<String> {
        let origin = std::env::var("UF_ORIGIN").ok()?;
        Some(format!("{origin}/callback.html"))
    }

    #[cfg(target_os = "wasi")]
    fn sign_in(&self, url: &str) -> Option<String> {
        let answer = self.ask(json!({ "kind": "signIn", "url": url }))?;
        answer.as_str().map(str::to_owned)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Incoming {
    Call {
        id: u64,
        command: String,
        args: Map<String, Value>,
    },
    Answer {
        answer: u64,
        value: Value,
    },
}

/// Une page et les commandes qu'elle peut appeler.
pub struct Session {
    app: App,
    commands: Arc<Vec<Command>>,
    page: Arc<Page>,
}

impl Session {
    /// `out` porte les messages vers la page, dans l'ordre ; faux quand elle est
    /// partie.
    pub fn new(app: &App, commands: Arc<Vec<Command>>, files: Arc<dyn Files>, out: Sink) -> Self {
        let page = Arc::new(Page {
            out,
            files,
            next: AtomicU64::new(1),
            waiting: Mutex::new(Some(HashMap::new())),
        });
        Self {
            app: app.with_host(page.clone()),
            commands,
            page,
        }
    }

    /// Traite un message de la page, dans un runtime Tokio ; faux s'il est
    /// illisible.
    pub fn receive(&self, text: &str) -> bool {
        match serde_json::from_str(text) {
            Ok(Incoming::Call { id, command, args }) => self.call(id, &command, args),
            Ok(Incoming::Answer { answer, value }) => self.page.answer(answer, value),
            Err(_) => return false,
        }
        true
    }

    /// Pose une question à la page et attend sa réponse ; `None` si l'utilisateur
    /// renonce ou si la page est partie.
    pub fn ask(&self, question: Value) -> Option<Value> {
        self.page.ask(question)
    }

    /// La page est partie.
    pub fn leave(&self) {
        self.page.leave();
    }

    fn call(&self, id: u64, name: &str, args: Map<String, Value>) {
        let out = self.page.out.clone();
        let Some(command) = self.commands.iter().find(|c| c.name == name) else {
            // Le cœur du navigateur n'a ni mock, ni capture, ni assistant.
            let error = if cfg!(target_os = "wasi") {
                CoreError::new("browser-unsupported")
                    .arg("feature", name.split('_').next().unwrap_or(name))
            } else {
                CoreError::new("command-unknown").arg("name", name)
            };
            self.page.send(json!({ "id": id, "error": error }));
            return;
        };
        let messages = out.clone();
        let open = Box::new(move |value: &Value| {
            let channel = value.get("$channel")?.as_u64()?;
            let messages = messages.clone();
            let sink: Sink = Arc::new(move |text| {
                messages(format!(r#"{{"channel":{channel},"message":{text}}}"#))
            });
            Some(sink)
        });
        let reply = (command.run)(self.app.clone(), Args::new(args, open));
        tokio::spawn(async move {
            out(match reply.await {
                Ok(value) => format!(r#"{{"id":{id},"value":{value}}}"#),
                Err(error) => json!({ "id": id, "error": error }).to_string(),
            });
        });
    }
}

/// Dernier composant du nom, sans caractère interdit sous Windows.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let clean = clean.trim_matches(['.', ' ']);
    if clean.is_empty() {
        "file".to_owned()
    } else {
        clean.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_never_leaves_its_folder() {
        for (given, kept) in [
            ("a.json", "a.json"),
            ("../../etc/passwd", "passwd"),
            ("C:\\Windows\\x.txt", "x.txt"),
            ("..", "file"),
            ("a:b?.txt", "a_b_.txt"),
        ] {
            assert_eq!(safe_name(given), kept);
        }
    }
}
