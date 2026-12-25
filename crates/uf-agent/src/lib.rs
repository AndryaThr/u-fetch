//! Agent local (plan 67) : `ufetch serve` sert l'interface web et lui donne les
//! mêmes commandes que l'application de bureau.
//!
//! Une page parle à l'agent par une WebSocket (commandes, flux, dialogues) et lit
//! les réponses et les fichiers en HTTP. L'agent peut tout faire à la place de
//! l'utilisateur : il n'écoute que la machine locale, refuse toute autre origine
//! et exige le jeton affiché au démarrage.

mod files;
mod guard;
mod page;
pub mod relay;
mod socket;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tokio::sync::oneshot;
use uf_app::command::Command;
use uf_app::{App, Host};
use uf_core::CoreError;

use files::Files;
use guard::Guard;

/// Port par défaut de l'agent.
pub const DEFAULT_PORT: u16 = 7717;

/// Réglages de l'agent.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// 0 : un port libre.
    pub port: u16,
    /// Autres origines admises, comme une version web hébergée ailleurs.
    pub origins: Vec<String>,
}

/// Ce que partagent les requêtes.
struct Shared {
    app: App,
    commands: Arc<Vec<Command>>,
    guard: Guard,
    files: Arc<Files>,
}

/// Agent en marche ; il s'arrête quand on le lâche.
#[derive(Debug)]
pub struct Running {
    url: String,
    token: String,
    port: u16,
    stop: Option<oneshot::Sender<()>>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Running {
    /// Origine de l'agent, `http://127.0.0.1:<port>`.
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Adresse à ouvrir. Le jeton est dans le fragment : il ne part ni dans la
    /// requête, ni dans un journal, ni dans `Referer`.
    pub fn link(&self) -> String {
        format!("{}/#token={}", self.url, self.token)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        // Une commande bloquée (dialogue ouvert, envoi) ne retient pas la sortie.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// Démarre l'agent. `app` construit l'application pour un hôte sans page, celui
/// des tâches qui n'appartiennent à aucune.
pub fn start(
    app: impl FnOnce(Arc<dyn Host>) -> App,
    commands: Vec<Command>,
    options: Options,
) -> Result<Running, CoreError> {
    let failed = |e| start_failed(options.port, e);
    let bound = Bound::open(SocketAddr::from((Ipv4Addr::LOCALHOST, options.port)))?;
    let port = bound.address.port();
    let token = uf_core::secrets::random_token()?;
    let shared = Arc::new(Shared {
        app: app(Arc::new(uf_app::page::Nobody)),
        commands: Arc::new(commands),
        guard: Guard::new(port, token.clone(), options.origins.clone()),
        files: Arc::new(Files::new().map_err(failed)?),
    });
    let router = router(shared);
    Ok(bound.serve(router, token))
}

/// Adresse réservée, qui n'attend plus que ses routes.
struct Bound {
    runtime: tokio::runtime::Runtime,
    listener: tokio::net::TcpListener,
    address: SocketAddr,
}

impl Bound {
    fn open(address: SocketAddr) -> Result<Self, CoreError> {
        let failed = |e: std::io::Error| start_failed(address.port(), e);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(failed)?;
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind(address))
            .map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        Ok(Self {
            runtime,
            listener,
            address,
        })
    }

    fn serve(self, router: Router, token: String) -> Running {
        let (stop, stopped) = oneshot::channel::<()>();
        let listener = self.listener;
        self.runtime.spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await;
        });
        Running {
            url: format!("http://{}", self.address),
            token,
            port: self.address.port(),
            stop: Some(stop),
            runtime: Some(self.runtime),
        }
    }
}

fn start_failed(port: u16, e: std::io::Error) -> CoreError {
    CoreError::new("agent-start-failed")
        .arg("port", port.to_string())
        .arg("message", e.to_string())
}

fn router(shared: Arc<Shared>) -> Router {
    // Avec le jeton. La WebSocket le reçoit dans son premier message : un
    // navigateur ne peut pas lui donner d'en-tête.
    let private = Router::new()
        .route("/api/body/{id}", get(body))
        .route("/api/lines/{id}", get(body))
        .route("/api/files", post(files::upload))
        .route("/api/files/{id}", get(files::download))
        .layer(axum::extract::DefaultBodyLimit::disable())
        .route_layer(axum::middleware::from_fn_with_state(
            shared.clone(),
            guard::token,
        ));
    Router::new()
        .merge(private)
        .route("/api/socket", get(socket::open))
        .route("/api/{*rest}", get(|| async { StatusCode::NOT_FOUND }))
        .fallback(page::web)
        .layer(axum::middleware::from_fn_with_state(
            shared.clone(),
            guard::origin,
        ))
        .with_state(shared)
}

/// Lit une réponse, comme `uf://` dans l'application de bureau.
async fn body(State(shared): State<Arc<Shared>>, _: Path<String>, uri: Uri) -> Response {
    let read = tokio::task::spawn_blocking(move || {
        let path = uri.path().strip_prefix("/api").unwrap_or_default();
        uf_app::read_body(&shared.app, path, uri.query().unwrap_or_default())
    });
    match read.await {
        Ok(Ok(Some(chunk))) => {
            let mut headers = HeaderMap::new();
            headers.insert(
                header::CONTENT_TYPE,
                header::HeaderValue::from_static(chunk.content_type),
            );
            if let Some(size) = chunk.size {
                headers.insert("x-body-size", size.into());
            }
            (headers, chunk.bytes).into_response()
        }
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
