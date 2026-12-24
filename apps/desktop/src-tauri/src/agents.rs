//! Serveur MCP de l'application (plan 52) : démarré par les paramètres, il expose les
//! collections ouvertes et demande l'accord de l'utilisateur dans la fenêtre.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use serde::Serialize;
use tauri::Manager as _;
use tauri::ipc::Channel;
use uf_core::CoreError;
use uf_core::db::AgentCall;
use uf_core::i18n::Lang;
use uf_mcp::{Ask, HttpServer, Options, Server, Workspace};
use uf_model::collection::McpMode;

use crate::{
    AppSecrets, CollectionsState, Http, LiveSessions, Scripting, Settings, Trees, blocking,
    open_tree,
};

/// Temps laissé à l'utilisateur pour répondre ; ensuite, c'est non.
const PATIENCE: Duration = Duration::from_secs(120);

/// Message aux fenêtres.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum AgentEvent {
    /// Un agent attend un accord.
    Ask {
        id: String,
        client: String,
        collection: String,
        tool: String,
        /// Paramètres en JSON, secrets masqués.
        summary: String,
    },
    /// La demande `id` a sa réponse, ou n'en attend plus.
    Done { id: String },
}

#[derive(Default)]
struct Asks {
    windows: Mutex<Vec<Channel<AgentEvent>>>,
    waiting: Mutex<HashMap<String, mpsc::Sender<bool>>>,
}

impl Asks {
    /// Prévient chaque fenêtre ; faux s'il n'y en a plus.
    fn tell(&self, event: &AgentEvent) -> bool {
        let mut windows = self.windows.lock().expect("verrou");
        windows.retain(|window| window.send(event.clone()).is_ok());
        !windows.is_empty()
    }

    fn ask(&self, ask: &Ask) -> Option<bool> {
        let id = uf_core::collections::new_id();
        let (answer, answered) = mpsc::channel();
        self.waiting
            .lock()
            .expect("verrou")
            .insert(id.clone(), answer);
        let shown = self.tell(&AgentEvent::Ask {
            id: id.clone(),
            client: ask.client.clone(),
            collection: ask.collection.clone(),
            tool: ask.tool.clone(),
            summary: ask.summary.clone(),
        });
        let allowed = shown.then(|| answered.recv_timeout(PATIENCE).unwrap_or(false));
        self.waiting.lock().expect("verrou").remove(&id);
        self.tell(&AgentEvent::Done { id });
        allowed
    }
}

/// Réglages avec lesquels le serveur tourne.
#[derive(PartialEq, Clone, Copy)]
struct Config {
    mode: Option<McpMode>,
    port: u16,
    lang: Lang,
}

struct Running {
    config: Config,
    server: Server,
    http: HttpServer,
}

#[derive(Default)]
pub(crate) struct Agents {
    asks: Arc<Asks>,
    running: Mutex<Option<Running>>,
}

/// Adresse et jeton du serveur en marche.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub(crate) struct AgentServer {
    url: String,
    token: String,
}

/// Collections ouvertes et toujours connues, avec les moteurs de l'application.
pub(crate) fn exposed(app: &tauri::AppHandle) -> Vec<Workspace> {
    let collections = &app.state::<CollectionsState>().inner().collections;
    let http = app.state::<Http>();
    let trees = app.state::<Trees>();
    let open = trees.open.lock().expect("verrou");
    let mut out: Vec<Workspace> = open
        .iter()
        .filter(|(id, _)| collections.row(id).is_ok())
        .map(|(id, opened)| Workspace {
            id: id.clone(),
            tree: opened.tree.clone(),
            settings: app.state::<Settings>().store.clone(),
            collections: collections.clone(),
            secrets: app.state::<AppSecrets>().store.clone(),
            engine: http.engine.clone(),
            realtime: app.state::<LiveSessions>().realtime.clone(),
            pool: app.state::<Scripting>().pool.clone(),
            overrides: uf_core::runner::Overrides::default(),
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// À appeler quand une collection s'ouvre ou quitte la liste.
pub(crate) fn expose(app: &tauri::AppHandle) {
    let agents = app.state::<Agents>();
    let server = agents
        .running
        .lock()
        .expect("verrou")
        .as_ref()
        .map(|running| running.server.clone());
    if let Some(server) = server {
        server.expose(exposed(app));
    }
}

/// À appeler quand un fichier d'une collection a changé.
pub(crate) fn files_changed(app: &tauri::AppHandle) {
    let agents = app.state::<Agents>();
    if let Some(running) = agents.running.lock().expect("verrou").as_ref() {
        running.server.files_changed();
    }
}

fn wanted(app: &tauri::AppHandle) -> Option<Config> {
    let settings = app.state::<Settings>().store.resolve().settings;
    let lang = Lang::from_settings(&settings);
    let server = settings.mcp_server?;
    server.enabled.unwrap_or(false).then(|| Config {
        mode: server.mode,
        port: server
            .port
            .and_then(|port| u16::try_from(port).ok())
            .unwrap_or(uf_mcp::DEFAULT_PORT),
        lang,
    })
}

/// Met le serveur en accord avec les paramètres : il démarre, change ou s'arrête.
#[tauri::command]
pub(crate) async fn agent_server_sync(
    app: tauri::AppHandle,
) -> Result<Option<AgentServer>, CoreError> {
    blocking(move || {
        let config = wanted(&app);
        let workspaces = exposed(&app);
        let agents = app.state::<Agents>();
        let mut running = agents.running.lock().expect("verrou");
        if running.as_ref().map(|running| running.config) != config {
            // Libère le port avant de le reprendre.
            *running = None;
            if let Some(config) = config {
                let (asks, handle) = (agents.asks.clone(), app.clone());
                let options = Options {
                    mode: config.mode,
                    lang: Some(config.lang),
                    confirm: Some(Arc::new(move |ask| asks.ask(ask))),
                    written: Some(Arc::new(move |id| refresh(&handle, id))),
                    ..Options::default()
                };
                let server = Server::new(workspaces, options);
                let http = server.serve_http(config.port)?;
                *running = Some(Running {
                    config,
                    server,
                    http,
                });
            }
        }
        Ok(running.as_ref().map(|running| AgentServer {
            url: running.http.url(),
            token: running.http.token().to_owned(),
        }))
    })
    .await
}

/// Montre aux fenêtres ce qu'un agent vient d'écrire.
fn refresh(app: &tauri::AppHandle, id: &str) {
    if let Some(opened) = app.state::<Trees>().open.lock().expect("verrou").get(id) {
        crate::broadcast(&opened.subscribers, &opened.tree.snapshot());
    }
}

/// Abonne la fenêtre aux demandes d'accord.
#[tauri::command]
pub(crate) fn agent_server_watch(agents: tauri::State<'_, Agents>, on_event: Channel<AgentEvent>) {
    agents.asks.windows.lock().expect("verrou").push(on_event);
}

/// Réponse de l'utilisateur à la demande `id`.
#[tauri::command]
pub(crate) fn agent_server_answer(agents: tauri::State<'_, Agents>, id: String, allow: bool) {
    if let Some(waiting) = agents.asks.waiting.lock().expect("verrou").remove(&id) {
        // La demande a pu expirer entre-temps.
        let _ = waiting.send(allow);
    }
}

/// Derniers appels des agents sur une collection.
#[tauri::command]
pub(crate) async fn agent_calls(
    app: tauri::AppHandle,
    collection_id: String,
) -> Result<Vec<AgentCall>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::db::LocalDb::open(&tree.root().join(".ufetch").join("local.db"))?.agent_calls(50)
    })
    .await
}
