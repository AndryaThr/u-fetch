//! Serveur MCP (plan 52) : la collection exposée aux agents, en local seulement.
//!
//! Chaque outil appelle la façade `uf-core`, comme l'application et le CLI. Tout
//! ce qui sort passe par [`Shared::shown`], qui masque les secrets.
//!
//! Les descriptions des outils et de leurs paramètres s'adressent au modèle : elles
//! sont en anglais, quelle que soit la langue de l'utilisateur.

mod handler;
mod http;
mod output;
mod prompts;
mod resources;
mod runs;
mod tools;
mod workspace;

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::Duration;

use rmcp::ServiceExt as _;
use serde_json::Value;
use uf_core::CoreError;
use uf_core::i18n::{Lang, Localizer};
use uf_model::collection::McpMode;

pub use handler::Agent;
pub use http::HttpServer;
pub use workspace::Workspace;

/// Taille d'une sortie d'outil (octets).
pub const MAX_OUTPUT: usize = 16 << 10;
/// Port proposé pour le transport HTTP.
pub const DEFAULT_PORT: u16 = 7341;

/// Action à confirmer par l'utilisateur.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub client: String,
    pub collection: String,
    pub tool: String,
    /// Paramètres de l'appel, secrets masqués.
    pub summary: String,
}

/// Demande l'accord de l'utilisateur dans l'application ; `None` : aucune fenêtre
/// ne peut la poser, le client MCP s'en charge.
pub type Confirm = dyn Fn(&Ask) -> Option<bool> + Send + Sync;

/// Reçoit l'identifiant d'une collection.
pub type Written = dyn Fn(&str) + Send + Sync;

/// Choix de l'utilisateur, au-dessus du manifeste.
#[derive(Clone, Default)]
pub struct Options {
    pub mode: Option<McpMode>,
    pub lang: Option<Lang>,
    /// Taille d'une sortie d'outil ; [`MAX_OUTPUT`] par défaut.
    pub max_output: Option<usize>,
    pub confirm: Option<Arc<Confirm>>,
    /// Appelé avec l'identifiant de la collection où un agent vient d'écrire.
    pub written: Option<Arc<Written>>,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("mode", &self.mode)
            .field("lang", &self.lang)
            .finish_non_exhaustive()
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ce qui a pu changer pour les abonnés.
#[derive(Debug, Clone)]
pub(crate) enum Changed {
    /// Un fichier d'une collection : chacun compare ce qu'il suit.
    Files,
    /// Une ressource précise.
    Uri(String),
}

/// État commun à toutes les sessions MCP.
pub(crate) struct Shared {
    workspaces: RwLock<Vec<Arc<Workspace>>>,
    pub options: Options,
    pub bodies: output::Bodies,
    pub runs: runs::Runs,
    pub live: Mutex<HashMap<String, tools::realtime::Connection>>,
    /// Schémas GraphQL déjà demandés, par collection, requête et environnement.
    pub schemas: Mutex<HashMap<String, String>>,
    /// Secrets appris en route : jetons obtenus, extraits d'une automatisation.
    learned: Mutex<BTreeSet<String>>,
    /// Appels qui attendent l'accord de l'utilisateur (protocole sans session).
    pub waiting: Mutex<HashMap<String, String>>,
    pub changes: tokio::sync::broadcast::Sender<Changed>,
}

impl Shared {
    pub fn workspaces(&self) -> Vec<Arc<Workspace>> {
        self.workspaces
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Collection désignée par son identifiant ou son nom, sinon la première.
    pub fn workspace(&self, wanted: Option<&str>) -> Result<Arc<Workspace>, CoreError> {
        let all = self.workspaces();
        let found = match wanted {
            None => all.first(),
            Some(wanted) => all.iter().find(|ws| ws.id == wanted || ws.name() == wanted),
        };
        found.cloned().ok_or_else(|| {
            let known: Vec<String> = all.iter().map(|ws| ws.name()).collect();
            CoreError::new("mcp-collection-unknown")
                .arg("collection", wanted.unwrap_or_default())
                .arg("known", known.join(", "))
        })
    }

    pub fn learn(&self, secrets: impl IntoIterator<Item = String>) {
        // Même seuil que les variables secrètes : un texte plus court masquerait tout.
        lock(&self.learned).extend(secrets.into_iter().filter(|secret| secret.len() >= 4));
    }

    /// Secrets à masquer dans une sortie, toutes collections confondues.
    pub fn secrets(&self) -> Result<Vec<String>, CoreError> {
        use base64::Engine as _;
        let mut all = lock(&self.learned).clone();
        for ws in self.workspaces() {
            all.extend(ws.secret_values()?);
        }
        let encoded: Vec<String> = all
            .iter()
            .map(|secret| base64::engine::general_purpose::STANDARD_NO_PAD.encode(secret))
            .collect();
        all.extend(encoded);
        Ok(all.into_iter().collect())
    }

    /// Seule sortie vers l'agent : secrets masqués, taille bornée.
    pub fn shown(&self, value: Value) -> Result<Value, CoreError> {
        let limit = self.options.max_output.unwrap_or(MAX_OUTPUT);
        Ok(output::fit(
            output::mask_value(value, &self.secrets()?),
            limit,
        ))
    }

    pub fn words(&self) -> Localizer {
        Localizer::new(self.options.lang.unwrap_or(Lang::En))
    }

    pub fn changed(&self, change: Changed) {
        // Sans abonné, personne à prévenir.
        let _ = self.changes.send(change);
    }
}

/// Serveur : partagé par tous les transports et toutes les sessions.
#[derive(Clone)]
pub struct Server {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("workspaces", &self.shared.workspaces())
            .finish_non_exhaustive()
    }
}

impl Server {
    pub fn new(workspaces: Vec<Workspace>, options: Options) -> Self {
        Self {
            shared: Arc::new(Shared {
                workspaces: RwLock::new(workspaces.into_iter().map(Arc::new).collect()),
                options,
                bodies: output::Bodies::default(),
                runs: runs::Runs::default(),
                live: Mutex::default(),
                schemas: Mutex::default(),
                learned: Mutex::default(),
                waiting: Mutex::default(),
                changes: tokio::sync::broadcast::channel(64).0,
            }),
        }
    }

    /// Remplace les collections exposées (l'application en ouvre une autre).
    pub fn expose(&self, workspaces: Vec<Workspace>) {
        *self
            .shared
            .workspaces
            .write()
            .unwrap_or_else(PoisonError::into_inner) =
            workspaces.into_iter().map(Arc::new).collect();
        self.files_changed();
    }

    /// À appeler quand un fichier d'une collection a changé.
    pub fn files_changed(&self) {
        self.shared.changed(Changed::Files);
    }

    /// Une session MCP.
    pub fn agent(&self) -> Agent {
        Agent::new(self.shared.clone())
    }

    /// Sert un client sur l'entrée et la sortie standard, jusqu'à ce qu'il parte.
    pub fn serve_stdio(&self) -> Result<(), CoreError> {
        let runtime = runtime()?;
        let agent = self.agent();
        let result = runtime.block_on(async {
            let running = agent
                .serve(rmcp::transport::stdio())
                .await
                .map_err(failed)?;
            running.waiting().await.map_err(failed)
        });
        self.stop();
        // La lecture de stdin ne s'interrompt pas : ne pas l'attendre.
        runtime.shutdown_timeout(Duration::from_millis(200));
        result.map(drop)
    }

    /// Sert les clients HTTP de cette machine ; rend la main aussitôt.
    pub fn serve_http(&self, port: u16) -> Result<HttpServer, CoreError> {
        HttpServer::start(self.clone(), port)
    }

    /// Arrête les exécutions et ferme les connexions ouvertes par des agents.
    pub fn stop(&self) {
        self.shared.runs.cancel_all();
        let open: Vec<_> = lock(&self.shared.live).drain().collect();
        for (_, connection) in open {
            connection.live.finish();
        }
    }
}

fn failed(error: impl std::fmt::Display) -> CoreError {
    CoreError::new("mcp-server-failed").arg("message", error.to_string())
}

fn runtime() -> Result<tokio::runtime::Runtime, CoreError> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("uf-mcp")
        .enable_all()
        .build()
        .map_err(failed)
}

// ---------------------------------------------------------------- assistant (plan 63)

impl uf_core::assistant::Host for Server {
    fn tools(
        &self,
        collection: Option<&str>,
    ) -> Result<Vec<uf_core::assistant::ToolSpec>, CoreError> {
        let workspace = self.shared.workspace(collection)?;
        let policy = workspace.policy(&self.shared.options)?;
        Ok(tools::assistant_tools(&policy))
    }

    fn call(
        &self,
        collection: Option<&str>,
        name: &str,
        arguments: &Value,
    ) -> Result<Value, CoreError> {
        let workspace = self.shared.workspace(collection)?;
        let policy = workspace.policy(&self.shared.options)?;
        let def = tools::find(name)
            .ok_or_else(|| CoreError::new("mcp-tool-unknown").arg("name", name))?;
        if !def.allowed(&policy) {
            return Err(CoreError::new("mcp-mode")
                .arg("tool", def.name)
                .arg("mode", def.level.as_str()));
        }
        if def.level == McpMode::Write {
            return Err(CoreError::new("assistant-write-tool").arg("tool", def.name));
        }
        let mut args = arguments
            .as_object()
            .cloned()
            .ok_or_else(|| CoreError::new("mcp-arguments").arg("message", "object"))?;
        args.remove("collection");
        if let Some(confirm) = &def.confirm
            && policy.confirm.contains(confirm)
        {
            return Err(CoreError::new("assistant-confirm-required").arg("tool", def.name));
        }
        if def.sends {
            let wanted = args.get("environment").and_then(Value::as_str);
            let access = workspace.access(&policy, wanted)?;
            if access.protected
                && policy
                    .confirm
                    .contains(&uf_model::collection::McpConfirm::Protected)
            {
                return Err(CoreError::new("assistant-confirm-required").arg("tool", def.name));
            }
            if let Some(environment) = access.name {
                args.insert("environment".into(), environment.into());
            }
        }
        let call = tools::Call {
            shared: self.shared.clone(),
            ws: workspace,
            policy,
            origin: "assistant".to_owned(),
            session: "assistant".to_owned(),
            cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            progress: Box::new(|_, _, _| {}),
        };
        let value = (def.run)(&call, Value::Object(args))?;
        self.shared.shown(value)
    }

    fn read(&self, collection: Option<&str>, path: &str) -> Result<Option<String>, CoreError> {
        let workspace = self.shared.workspace(collection)?;
        let storage = workspace.tree.storage();
        if !storage.exists(path) {
            return Ok(None);
        }
        let bytes = storage.read(path).map_err(|error| {
            CoreError::new("io")
                .arg("path", path)
                .arg("message", error.to_string())
        })?;
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| CoreError::new("file-not-utf8").arg("path", path))
    }

    fn check(
        &self,
        _collection: Option<&str>,
        path: &str,
        content: &str,
    ) -> Result<Vec<String>, CoreError> {
        uf_core::assistant::check_draft(path, content)
    }
}
