//! Transport HTTP : `127.0.0.1` seulement, jeton obligatoire, `Origin` refusé.

use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http::{Request, Response, StatusCode, header};
use http_body_util::{BodyExt as _, Full, combinators::BoxBody};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio_util::sync::CancellationToken;
use uf_core::CoreError;

use crate::{Agent, Server, failed, runtime};

/// Chemin du point d'entrée.
const PATH: &str = "/mcp";

type Service = StreamableHttpService<Agent, LocalSessionManager>;

/// Serveur en marche ; il s'arrête quand on le laisse tomber.
pub struct HttpServer {
    address: SocketAddr,
    token: String,
    server: Server,
    stop: CancellationToken,
    runtime: Option<tokio::runtime::Runtime>,
}

impl std::fmt::Debug for HttpServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Le jeton n'a rien à faire dans un journal.
        f.debug_struct("HttpServer")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl HttpServer {
    pub(crate) fn start(server: Server, port: u16) -> Result<Self, CoreError> {
        let runtime = runtime()?;
        let wanted = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind(wanted))
            .map_err(|error| {
                CoreError::new("mcp-port")
                    .arg("port", port.to_string())
                    .arg("message", error.to_string())
            })?;
        let address = listener.local_addr().map_err(failed)?;
        let token = uf_core::secrets::random_token()?;
        let stop = CancellationToken::new();
        let config = StreamableHttpServerConfig::default()
            .enforce_origin_validation()
            .with_cancellation_token(stop.clone());
        let agents = server.clone();
        let service = StreamableHttpService::new(
            move || Ok(agents.agent()),
            Arc::new(LocalSessionManager::default()),
            config,
        );
        runtime.spawn(accept(
            listener,
            service,
            Arc::from(token.as_str()),
            stop.clone(),
        ));
        Ok(Self {
            address,
            token,
            server,
            stop,
            runtime: Some(runtime),
        })
    }

    pub fn url(&self) -> String {
        format!("http://{}{PATH}", self.address)
    }

    /// Jeton tiré au démarrage, attendu dans `Authorization: Bearer`.
    pub fn token(&self) -> &str {
        &self.token
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop.cancel();
        self.server.stop();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_secs(1));
        }
    }
}

async fn accept(
    listener: tokio::net::TcpListener,
    service: Service,
    token: Arc<str>,
    stop: CancellationToken,
) {
    loop {
        let stream = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            },
        };
        let (service, token) = (service.clone(), token.clone());
        tokio::spawn(async move {
            let handle = service_fn(move |request| answer(service.clone(), token.clone(), request));
            // Un client qui part au milieu d'une réponse n'est pas une erreur.
            let _ = hyper::server::conn::http1::Builder::new()
                .timer(TokioTimer::new())
                .serve_connection(TokioIo::new(stream), handle)
                .await;
        });
    }
}

fn refused(status: StatusCode) -> Response<BoxBody<Bytes, Infallible>> {
    let mut response = Response::new(Full::new(Bytes::new()).boxed());
    *response.status_mut() = status;
    if status == StatusCode::UNAUTHORIZED {
        let scheme = header::HeaderValue::from_static("Bearer");
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, scheme);
    }
    response
}

async fn answer(
    service: Service,
    token: Arc<str>,
    request: Request<Incoming>,
) -> Result<Response<BoxBody<Bytes, Infallible>>, Infallible> {
    if request.uri().path() != PATH {
        return Ok(refused(StatusCode::NOT_FOUND));
    }
    // Un navigateur envoie toujours `Origin` : aucune page web n'a affaire ici.
    if request.headers().contains_key(header::ORIGIN) {
        return Ok(refused(StatusCode::FORBIDDEN));
    }
    let given = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim());
    if !given.is_some_and(|given| same(given.as_bytes(), token.as_bytes())) {
        return Ok(refused(StatusCode::UNAUTHORIZED));
    }
    Ok(service.handle(request).await)
}

/// Comparaison à temps constant.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}
