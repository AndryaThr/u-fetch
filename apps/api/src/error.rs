//! Réponses d'erreur : un code stable, jamais de détail interne.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    /// Secondes à attendre, pour `429` et `503`.
    pub retry: Option<u64>,
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str) -> Self {
        Self {
            status,
            code,
            retry: None,
        }
    }

    pub fn invalid() -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid")
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not-found")
    }

    pub fn wait(seconds: u64) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "too-many",
            retry: Some(seconds.max(1)),
        }
    }

    pub fn unavailable(code: &'static str, seconds: u64) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code,
            retry: Some(seconds),
        }
    }

    /// Erreur du serveur : le détail reste dans son journal.
    pub fn internal(detail: impl std::fmt::Display) -> Self {
        eprintln!("erreur interne : {detail}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal")
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        Self::internal(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(serde_json::json!({ "error": self.code, "retryAfter": self.retry }));
        let mut response = (self.status, body).into_response();
        if let Some(seconds) = self.retry {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}
