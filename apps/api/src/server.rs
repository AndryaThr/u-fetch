//! Routes, limites communes à toutes les demandes, en-têtes et journal.

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequest, MatchedPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::de::DeserializeOwned;

use crate::error::{ApiError, ApiResult};
use crate::limits::{Route, visitor};
use crate::state::{Shared, lock};
use crate::{admin, feedback, measure, retention, session, stats};

/// Un feedback rempli au maximum tient dedans.
const BODY_MAX: usize = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

/// Corps JSON d'une demande, dont l'origine a été contrôlée.
#[derive(Debug)]
pub struct Body<T>(pub T);

/// Un navigateur nomme toujours l'origine d'un `POST` : une autre page que le site
/// est refusée. L'application de bureau n'en envoie pas.
pub fn same_origin(site: &Shared, headers: &HeaderMap) -> bool {
    headers
        .get(header::ORIGIN)
        .is_none_or(|origin| origin.as_bytes() == site.config.origin.as_bytes())
}

impl<T: DeserializeOwned> FromRequest<Shared> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, site: &Shared) -> ApiResult<Self> {
        if !same_origin(site, request.headers()) {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "origin"));
        }
        let body = axum::body::Bytes::from_request(request, site)
            .await
            .map_err(|_| ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "too-long"))?;
        serde_json::from_slice(&body)
            .map(Self)
            .map_err(|_| ApiError::invalid())
    }
}

/// Toute demande passe ici : nombre en cours, durée, en-têtes, journal sans
/// adresse IP ni contenu.
async fn guard(
    State(site): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut request: Request,
    next: Next,
) -> Response {
    let start = Instant::now();
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("?", MatchedPath::as_str)
        .to_owned();
    let ip = visitor(peer, request.headers());
    request.extensions_mut().insert(ip);
    let mut response = match site.running.try_acquire() {
        Err(_) => ApiError::unavailable("busy", 5).into_response(),
        Ok(_permit) => tokio::time::timeout(TIMEOUT, next.run(request))
            .await
            .unwrap_or_else(|_| {
                ApiError::new(StatusCode::REQUEST_TIMEOUT, "timeout").into_response()
            }),
    };
    for (name, value) in [
        ("cache-control", "no-store"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("x-robots-tag", "noindex"),
    ] {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    println!(
        "{method} {route} {} {} ms",
        response.status().as_u16(),
        start.elapsed().as_millis()
    );
    response
}

async fn limited(
    State((site, route)): State<(Shared, Route)>,
    request: Request,
    next: Next,
) -> Response {
    let ip = *request
        .extensions()
        .get::<IpAddr>()
        .expect("posée par `guard`");
    let allowed = lock(&site.limits).check(route, ip, site.now());
    match allowed {
        Ok(()) => next.run(request).await,
        Err(wait) => ApiError::wait(wait).into_response(),
    }
}

async fn health(State(site): State<Shared>) -> ApiResult<&'static str> {
    site.db(|conn| Ok(conn.query_row("SELECT 1", [], |_| Ok(()))?))
        .await?;
    Ok("ok")
}

pub fn router(site: Shared) -> Router {
    let limit = |route: Route| from_fn_with_state((site.clone(), route), limited);
    let admin = Router::new()
        .route("/session", get(session::current))
        .route("/logout", post(session::logout))
        .route("/logout-all", post(session::logout_all))
        .route("/feedback", get(admin::list))
        .route("/feedback/{ticket}", get(admin::detail))
        .route("/feedback/update", post(admin::update))
        .route("/feedback/delete", post(admin::delete))
        .route("/feedback/export", post(admin::export))
        .route("/dashboard", get(stats::dashboard))
        .route("/downloads", get(stats::downloads))
        .route("/audit", get(admin::audit))
        .route_layer(from_fn_with_state(site.clone(), session::required))
        .route("/login", post(session::login))
        .layer(limit(Route::Admin));
    let missing = || async { ApiError::not_found() };
    Router::new()
        .route("/api/health", get(health).layer(limit(Route::Status)))
        .route(
            "/api/feedback/challenge",
            get(feedback::challenge).layer(limit(Route::Challenge)),
        )
        .route(
            "/api/feedback",
            post(feedback::send).layer(limit(Route::Feedback)),
        )
        .route("/api/view", post(measure::view).layer(limit(Route::View)))
        .route("/api/download/{version}/{name}", get(measure::download))
        .nest("/api/admin", admin)
        .fallback(missing)
        .method_not_allowed_fallback(missing)
        .layer(DefaultBodyLimit::max(BODY_MAX))
        .layer(from_fn_with_state(site.clone(), guard))
        .layer(from_fn(panics))
        .with_state(site)
}

/// Une panique devient une erreur 500 au lieu d'une connexion coupée.
async fn panics(request: Request, next: Next) -> Response {
    tokio::spawn(next.run(request))
        .await
        .unwrap_or_else(|error| ApiError::internal(error).into_response())
}

/// Écoute jusqu'à l'arrêt demandé par le système.
pub async fn serve(site: Shared) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(site.config.addr)
        .await
        .map_err(|e| format!("{} : {e}", site.config.addr))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    println!("u-fetch-api écoute sur http://{address}");
    let cleaner = tokio::spawn(retention::every_hour(site.clone()));
    let app = router(site).into_make_service_with_connect_info::<SocketAddr>();
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(stop())
        .await
        .map_err(|e| e.to_string());
    cleaner.abort();
    result
}

async fn stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = term.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
