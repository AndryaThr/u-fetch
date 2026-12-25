//! Qui peut parler à l'agent : la bonne adresse, une origine connue, le jeton.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::Shared;

pub struct Guard {
    /// Valeurs admises de `Host` : un nom étranger qui pointe vers 127.0.0.1
    /// (DNS rebinding) n'en fait pas partie.
    hosts: Vec<String>,
    origins: Vec<String>,
    token: String,
}

impl Guard {
    pub fn new(port: u16, token: String, others: Vec<String>) -> Self {
        let hosts = ["127.0.0.1", "localhost"].map(|name| format!("{name}:{port}"));
        let mut origins: Vec<String> = hosts.iter().map(|host| format!("http://{host}")).collect();
        origins.extend(
            others
                .into_iter()
                .map(|origin| origin.trim_end_matches('/').to_ascii_lowercase()),
        );
        Self {
            hosts: hosts.into(),
            origins,
            token,
        }
    }

    pub fn known_host(&self, headers: &HeaderMap) -> bool {
        text(headers, header::HOST).is_some_and(|host| self.hosts.iter().any(|h| h == host))
    }

    pub fn known_origin(&self, origin: &str) -> bool {
        self.origins.iter().any(|known| known == origin)
    }

    pub fn known_token(&self, given: &str) -> bool {
        same(given.as_bytes(), self.token.as_bytes())
    }
}

fn text(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}

/// Comparaison à temps constant.
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (a, b)| diff | (a ^ b)) == 0
}

/// Refuse une adresse ou une origine inconnue ; ouvre CORS aux origines admises.
pub async fn origin(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    let guard = &shared.guard;
    if !guard.known_host(request.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let origin = request.headers().get(header::ORIGIN).cloned();
    if let Some(origin) = &origin
        && !origin
            .to_str()
            .is_ok_and(|origin| guard.known_origin(origin))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let preflight = request.method() == Method::OPTIONS;
    let mut response = if preflight {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(request).await
    };
    if let Some(origin) = origin {
        let headers = response.headers_mut();
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        headers.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static("X-Body-Size"),
        );
        if preflight {
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("Authorization, Content-Type"),
            );
            // Une page publique admise peut joindre la machine locale.
            headers.insert(
                "access-control-allow-private-network",
                HeaderValue::from_static("true"),
            );
        }
    }
    response
}

/// Jeton d'`Authorization: Bearer <jeton>`.
pub(crate) fn bearer(headers: &HeaderMap) -> Option<&str> {
    text(headers, header::AUTHORIZATION)?
        .split_once(' ')
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim())
}

/// Exige le jeton de l'agent.
pub async fn token(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    if !bearer(request.headers()).is_some_and(|given| shared.guard.known_token(given)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}
