//! Serveur de mock local (plan 55) : exemples et spec OpenAPI servis en HTTP,
//! GraphQL, SOAP, temps réel simulé, chaos, enregistrement puis rejeu.
//!
//! Tout ce qui précède la première requête (routes, règles, gabarits) est
//! précompilé par [`MockServer::load`] ; [`MockServer::start`] lie le port sur
//! `127.0.0.1` par défaut.

mod chaos;
mod graphql;
mod path;
mod realtime;
mod record;
mod route;
mod server;
mod source;
mod template;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use uf_core::exec::HttpEngine;
use uf_core::tree::Tree;
use uf_model::CoreError;

pub use chaos::{Chaos, Roll};
use record::Recorder;
use route::{RealtimeRoute, Route, Rule};

/// Adresse d'écoute par défaut : locale seulement.
pub const DEFAULT_HOST: &str = "127.0.0.1";
/// Port proposé pour le serveur de mock.
pub const DEFAULT_PORT: u16 = 4011;
/// Nombre de requêtes gardées dans le journal.
pub const DEFAULT_LOG_SIZE: usize = 200;
/// Aperçu du corps dans le journal (octets).
pub const MAX_BODY_PREVIEW: usize = 2048;

/// Délai laissé aux réponses en cours quand le serveur s'arrête.
const SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_millis(500);

/// Options du serveur de mock.
#[derive(Debug, Clone)]
pub struct Options {
    pub host: String,
    pub port: u16,
    /// API réelle devant laquelle se placer : chaque réponse devient un exemple.
    pub record: Option<String>,
    pub log_size: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            host: DEFAULT_HOST.to_owned(),
            port: DEFAULT_PORT,
            record: None,
            log_size: DEFAULT_LOG_SIZE,
        }
    }
}

/// État du serveur, tel que l'UI et le CLI le montrent.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MockInfo {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub record: Option<String>,
    pub routes: u32,
    pub rules: u32,
    pub realtime: u32,
    pub requests: f64,
}

/// Ligne du journal des requêtes reçues.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MockRequest {
    /// Numéro de la requête reçue, à partir de 1.
    pub seq: f64,
    /// Millisecondes depuis 1970.
    pub at: f64,
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub status: u16,
    /// Règle, exemple, spec ou temps réel qui a répondu.
    pub source: String,
    pub duration_ms: f64,
    pub bytes: f64,
    /// Début du corps, tronqué.
    pub body: Option<String>,
}

/// État partagé du serveur (routes compilées, journal, réglages).
pub(crate) struct State {
    root: PathBuf,
    options: Options,
    routes: Vec<Route>,
    /// Indices des routes par méthode, les plus spécifiques d'abord.
    routes_by_method: HashMap<String, Vec<usize>>,
    rules: Vec<Rule>,
    realtime: Vec<RealtimeRoute>,
    recorder: Option<Recorder>,
    log: Mutex<VecDeque<MockRequest>>,
    seq: AtomicU64,
}

impl State {
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn realtime_match(
        &self,
        path: &str,
    ) -> Option<(RealtimeRoute, HashMap<String, String>)> {
        self.realtime.iter().find_map(|route| {
            route
                .pattern
                .matches(path)
                .map(|params| (route.clone(), params))
        })
    }

    pub(crate) fn push_request(&self, mut entry: MockRequest) {
        entry.seq = (self.seq.fetch_add(1, Ordering::Relaxed) + 1) as f64;
        let mut log = self
            .log
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        log.push_back(entry);
        while log.len() > self.options.log_size.max(1) {
            log.pop_front();
        }
    }

    /// Journal, le plus récent d'abord.
    pub fn requests(&self, limit: usize) -> Vec<MockRequest> {
        let log = self
            .log
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        log.iter().rev().take(limit.max(1)).cloned().collect()
    }

    fn info(&self, url: &str, host: &str, port: u16) -> MockInfo {
        MockInfo {
            url: url.to_owned(),
            host: host.to_owned(),
            port,
            record: self.options.record.clone(),
            routes: self.routes.len() as u32,
            rules: self.rules.len() as u32,
            realtime: self.realtime.len() as u32,
            requests: self.seq.load(Ordering::Relaxed) as f64,
        }
    }
}

/// Serveur prêt à démarrer, construit depuis une collection.
pub struct MockServer {
    state: Arc<State>,
}

impl std::fmt::Debug for MockServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MockServer").finish_non_exhaustive()
    }
}

impl MockServer {
    /// Lit la collection et compile routes, règles et générateurs.
    pub fn load(tree: &Tree, options: Options) -> Result<Self, CoreError> {
        let built = source::load(tree)?;
        let routes = built.routes;
        let mut routes_by_method: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, route) in routes.iter().enumerate() {
            routes_by_method
                .entry(route.method.clone())
                .or_default()
                .push(index);
        }
        for list in routes_by_method.values_mut() {
            list.sort_by(|a, b| {
                routes[*b]
                    .pattern
                    .weight
                    .cmp(&routes[*a].pattern.weight)
                    .then(routes[*a].index.cmp(&routes[*b].index))
            });
        }
        // Une requête HEAD sans route propre suit la route GET.
        if let Some(get) = routes_by_method.get("GET").cloned() {
            routes_by_method.entry("HEAD".to_owned()).or_insert(get);
        }
        let recorder = options
            .record
            .as_deref()
            .map(str::trim)
            .filter(|base| !base.is_empty())
            .map(|base| Recorder::new(tree.root(), base, Arc::new(HttpEngine::start())));
        let state = State {
            root: tree.root().to_path_buf(),
            options,
            routes,
            routes_by_method,
            rules: built.rules,
            realtime: built.realtime,
            recorder,
            log: Mutex::new(VecDeque::new()),
            seq: AtomicU64::new(0),
        };
        Ok(Self {
            state: Arc::new(state),
        })
    }

    /// Renseignements sans démarrer le serveur.
    pub fn info(&self) -> MockInfo {
        let options = &self.state.options;
        let url = format!("http://{}:{}", display_host(&options.host), options.port);
        self.state.info(&url, &options.host, options.port)
    }

    pub fn requests(&self, limit: usize) -> Vec<MockRequest> {
        self.state.requests(limit)
    }

    /// Lie le port et démarre le serveur dans son fil (runtime tokio dédié).
    pub fn start(self) -> Result<Running, CoreError> {
        let state = self.state;
        let host = state.options.host.clone();
        let port = state.options.port;
        let bind_error = |message: String| {
            CoreError::new("mock-bind-failed")
                .arg("address", format!("{host}:{port}"))
                .arg("message", message)
        };
        let listener = std::net::TcpListener::bind((host.as_str(), port))
            .map_err(|error| bind_error(error.to_string()))?;
        let local = listener
            .local_addr()
            .map_err(|error| bind_error(error.to_string()))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| bind_error(error.to_string()))?;
        let actual_port = local.port();
        let url = format!("http://{}:{actual_port}", display_host(&host));
        let (stop, rx) = tokio::sync::watch::channel(false);
        let serving = state.clone();
        let thread = std::thread::Builder::new()
            .name("uf-mock".to_owned())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .worker_threads(2)
                    .build()
                else {
                    return;
                };
                runtime.block_on(async move {
                    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                        return;
                    };
                    let app = server::router(serving);
                    let stopped = |mut rx: tokio::sync::watch::Receiver<bool>| async move {
                        while !*rx.borrow() {
                            if rx.changed().await.is_err() {
                                break;
                            }
                        }
                    };
                    let serve =
                        axum::serve(listener, app).with_graceful_shutdown(stopped(rx.clone()));
                    tokio::select! {
                        _ = serve => {}
                        // Un flux SSE ouvert ne finit jamais seul : on le coupe.
                        () = async {
                            stopped(rx).await;
                            tokio::time::sleep(SHUTDOWN_GRACE).await;
                        } => {}
                    }
                });
            })
            .map_err(|error| bind_error(error.to_string()))?;
        Ok(Running {
            state,
            url,
            host,
            port: actual_port,
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

/// Adresse à afficher : `0.0.0.0` n'est pas une adresse à laquelle se connecter.
fn display_host(host: &str) -> String {
    match host {
        "0.0.0.0" | "::" => "127.0.0.1".to_owned(),
        host if host.contains(':') && !host.starts_with('[') => format!("[{host}]"),
        host => host.to_owned(),
    }
}

/// Serveur de mock en marche.
pub struct Running {
    state: Arc<State>,
    url: String,
    host: String,
    port: u16,
    stop: Option<tokio::sync::watch::Sender<bool>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Running {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Running")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

impl Running {
    /// Base URL, sans `/` final (`http://127.0.0.1:4011`).
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn info(&self) -> MockInfo {
        self.state.info(&self.url, &self.host, self.port)
    }

    pub fn requests(&self, limit: usize) -> Vec<MockRequest> {
        self.state.requests(limit)
    }

    /// Arrête le serveur et attend la fin de son fil.
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(true);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Raccourci : charger puis démarrer.
pub fn serve(tree: &Tree, options: Options) -> Result<Running, CoreError> {
    MockServer::load(tree, options)?.start()
}
