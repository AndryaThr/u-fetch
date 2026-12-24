//! Serveur HTTP du mock : axum par-dessus hyper, journal des requêtes reçues.

use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::body::Body;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Request, State as AxumState};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use bytes::Bytes;
use http_body::{Body as HttpBody, Frame, SizeHint};
use serde_json::Value;

use crate::route;
use crate::template;
use crate::{MockRequest, State};

/// Routeur axum : tout passe par le fallback (règles, routes, temps réel).
pub fn router(state: Arc<State>) -> Router {
    Router::new()
        .fallback(any(handle))
        .layer(DefaultBodyLimit::disable())
        .with_state(state)
}

/// Réponse dont le corps échoue : hyper coupe alors la connexion.
#[derive(Debug)]
struct Broken;

impl HttpBody for Broken {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(Some(Err(std::io::Error::new(
            std::io::ErrorKind::ConnectionReset,
            "mock chaos: connection dropped",
        ))))
    }

    fn is_end_stream(&self) -> bool {
        false
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::default()
    }
}

async fn handle(AxumState(state): AxumState<Arc<State>>, request: Request) -> Response {
    let started = Instant::now();
    let (mut parts, body) = request.into_parts();
    let method = parts.method.as_str().to_ascii_uppercase();
    let path = parts.uri.path().to_owned();
    let query_string = parts.uri.query().map(str::to_owned);
    let query: Vec<(String, String)> = query_string
        .as_deref()
        .map(parse_query)
        .unwrap_or_default();
    let headers: Vec<(String, String)> = parts
        .headers
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_ascii_lowercase(),
                value.to_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    let wanted = headers
        .iter()
        .find(|(name, _)| name == "x-mock-example")
        .map(|(_, value)| value.clone());

    // Temps réel : WebSocket, Socket.IO ou flux SSE.
    if let Some((realtime, params)) = state.realtime_match(&path) {
        match realtime.protocol {
            uf_model::mock::MockProtocol::Sse => {
                let response = crate::realtime::sse_response(state.clone(), realtime, params);
                state.push_request(MockRequest {
                    seq: 0.0,
                    at: now_ms(),
                    method,
                    path,
                    query: query_string,
                    status: 200,
                    source: "realtime:sse".to_owned(),
                    duration_ms: elapsed_ms(started),
                    bytes: 0.0,
                    body: None,
                });
                return response;
            }
            protocol => {
                match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
                    Ok(upgrade) => {
                        state.push_request(MockRequest {
                            seq: 0.0,
                            at: now_ms(),
                            method,
                            path,
                            query: query_string,
                            status: 101,
                            source: format!("realtime:{:?}", protocol).to_lowercase(),
                            duration_ms: elapsed_ms(started),
                            bytes: 0.0,
                            body: None,
                        });
                        let state = state.clone();
                        return upgrade.on_upgrade(move |socket| {
                            crate::realtime::serve_ws(socket, state, realtime, params)
                        });
                    }
                    Err(error) => return error.into_response(),
                }
            }
        }
    }

    let bytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .unwrap_or_default();
    let json: Option<Value> = if bytes.is_empty() {
        None
    } else {
        serde_json::from_slice(&bytes).ok()
    };
    let empty = std::collections::HashMap::new();
    let request_ctx = template::Request {
        method: &method,
        path: &path,
        query: &query,
        headers: &headers,
        json: json.as_ref(),
        body: &bytes,
        params: &empty,
    };

    if let Some(recorder) = &state.recorder {
        let path_and_query = parts
            .uri
            .path_and_query()
            .map_or_else(|| path.clone(), |value| value.as_str().to_owned());
        match recorder
            .forward(&method, &path_and_query, &headers, &bytes)
            .await
        {
            Ok(forwarded) => {
                let _ = recorder.save_example(
                    &state,
                    &method,
                    &path,
                    query_string.as_deref(),
                    wanted.as_deref(),
                    &forwarded,
                );
                let response = reply_response(route::Reply {
                    status: forwarded.status,
                    headers: forwarded.headers,
                    body: forwarded.body,
                    source: "record".to_owned(),
                    drop: false,
                });
                state.push_request(MockRequest {
                    seq: 0.0,
                    at: now_ms(),
                    method,
                    path,
                    query: query_string,
                    status: forwarded.status,
                    source: "record".to_owned(),
                    duration_ms: elapsed_ms(started),
                    bytes: 0.0,
                    body: None,
                });
                return response;
            }
            Err(error) => {
                state.push_request(MockRequest {
                    seq: 0.0,
                    at: now_ms(),
                    method,
                    path,
                    query: query_string,
                    status: 502,
                    source: "record".to_owned(),
                    duration_ms: elapsed_ms(started),
                    bytes: 0.0,
                    body: None,
                });
                return (StatusCode::BAD_GATEWAY, axum::Json(error)).into_response();
            }
        }
    }

    let reply = route::dispatch(&state, &request_ctx).await;
    let preview = preview(&reply.body);
    let status = reply.status;
    let source = reply.source.clone();
    let length = reply.body.len() as u64;
    let response = reply_response(reply);
    state.push_request(MockRequest {
        seq: 0.0,
        at: now_ms(),
        method,
        path,
        query: query_string,
        status,
        source,
        duration_ms: elapsed_ms(started),
        bytes: length as f64,
        body: preview,
    });
    response
}

fn reply_response(reply: route::Reply) -> Response {
    let status = StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    if reply.drop {
        return Response::builder()
            .status(StatusCode::INTERNAL_SERVER_ERROR)
            .header("connection", "close")
            .header("content-type", "application/json")
            .body(Body::new(Broken))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }
    let mut builder = Response::builder().status(status);
    for (name, value) in &reply.headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            builder = builder.header(name, value);
        }
    }
    builder
        .body(Body::from(reply.body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn preview(body: &[u8]) -> Option<String> {
    if body.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&body[..body.len().min(crate::MAX_BODY_PREVIEW)]);
    Some(text.into_owned())
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(query.as_bytes())
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect()
}