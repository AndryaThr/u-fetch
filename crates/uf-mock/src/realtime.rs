//! Temps réel simulé (plan 55) : WebSocket, SSE, Socket.IO.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use serde_json_path::JsonPath;
use tokio::sync::mpsc::UnboundedSender;
use tokio_stream::wrappers::UnboundedReceiverStream;
use uf_core::exec::realtime::Direction;
use uf_model::mock::{MockMessageMatch, MockProtocol, MockRealtime};
use uf_vars::dynamic::Rng;

use crate::State;
use crate::route::RealtimeRoute;
use crate::template::Request as TemplateRequest;

/// Ce qui part vers la connexion.
#[derive(Debug, Clone)]
pub enum Out {
    Message(String),
    Close(u16),
}

struct ReplyRule {
    jsonpath: Option<JsonPath>,
    regex: Option<regex::Regex>,
    event: Option<String>,
    text: String,
    event_name: Option<String>,
    delay_ms: u32,
}

fn compile(
    matched: Option<&MockMessageMatch>,
    text: &str,
    event: Option<&str>,
    delay_ms: u32,
) -> Option<ReplyRule> {
    let jsonpath = match matched.and_then(|m| m.jsonpath.as_deref()) {
        Some(expression) => Some(JsonPath::parse(expression).ok()?),
        None => None,
    };
    let regex = match matched.and_then(|m| m.regex.as_deref()) {
        Some(expression) => Some(regex::Regex::new(expression).ok()?),
        None => None,
    };
    Some(ReplyRule {
        jsonpath,
        regex,
        event: matched.and_then(|m| m.event.clone()),
        text: text.to_owned(),
        event_name: event.map(str::to_owned),
        delay_ms,
    })
}

fn replies(config: &MockRealtime) -> Vec<ReplyRule> {
    config
        .replies
        .iter()
        .filter_map(|reply| {
            let respond = reply.respond.as_ref()?;
            let text = respond.text.clone().unwrap_or_default();
            compile(
                reply.matched.as_ref(),
                &text,
                respond.event.as_deref(),
                reply.delay_ms.unwrap_or(0),
            )
        })
        .collect()
}

fn is_falsy(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

fn matches(rule: &ReplyRule, event: Option<&str>, text: &str, json: Option<&Value>) -> bool {
    if let Some(wanted) = &rule.event
        && event != Some(wanted.as_str())
    {
        return false;
    }
    if let Some(regex) = &rule.regex
        && !regex.is_match(text)
    {
        return false;
    }
    if let Some(path) = &rule.jsonpath {
        let Some(json) = json else {
            return false;
        };
        let values = path.query(json).all();
        if values.is_empty() || values.iter().all(|value| is_falsy(value)) {
            return false;
        }
    }
    true
}

/// Enveloppe un message selon le protocole.
pub fn wrap(protocol: MockProtocol, event: Option<&str>, text: &str) -> String {
    match protocol {
        MockProtocol::Ws => text.to_owned(),
        MockProtocol::Sse => {
            let mut out = String::new();
            if let Some(name) = event {
                out.push_str(&format!("event: {name}\n"));
            }
            for line in text.split('\n') {
                out.push_str(&format!("data: {line}\n"));
            }
            out.push('\n');
            out
        }
        MockProtocol::Sio => sio_event(event, text),
    }
}

fn sio_event(event: Option<&str>, text: &str) -> String {
    let parsed: Option<Value> = serde_json::from_str(text).ok();
    match event {
        Some(name) => {
            let mut args = match parsed {
                Some(Value::Array(args)) => args,
                Some(value) => vec![value],
                None => vec![Value::String(text.to_owned())],
            };
            let mut array = vec![Value::String(name.to_owned())];
            array.append(&mut args);
            format!("42{}", Value::Array(array))
        }
        None => match parsed {
            Some(Value::Array(_)) => format!("42{text}"),
            Some(value) => format!("42{}", json!(["message", value])),
            None => format!("42{}", json!(["message", text])),
        },
    }
}

fn template<'a>(path: &'a str, params: &'a HashMap<String, String>) -> TemplateRequest<'a> {
    TemplateRequest {
        method: "GET",
        path,
        query: &[],
        headers: &[],
        json: None,
        body: &[],
        params,
    }
}

fn send_text(tx: &UnboundedSender<Out>, text: String) -> bool {
    tx.send(Out::Message(text)).is_ok()
}

/// Démarre accueil, tickers et rejeu ; `started` évite de les lancer deux fois.
fn producers(
    tx: &UnboundedSender<Out>,
    state: &Arc<State>,
    config: &MockRealtime,
    params: &HashMap<String, String>,
    protocol: MockProtocol,
    started: &mut bool,
) {
    if *started {
        return;
    }
    *started = true;
    if let Some(welcome) = &config.welcome {
        let mut rng = Rng::new(1);
        let text = template(&config.path, params).render(welcome, &mut rng);
        send_text(tx, wrap(protocol, None, &text));
    }
    let latency = config
        .faults
        .as_ref()
        .and_then(|faults| faults.latency_ms)
        .unwrap_or(0);
    for ticker in &config.tickers {
        let tx = tx.clone();
        let path = config.path.clone();
        let params = params.clone();
        let text = ticker.text.clone();
        let event = ticker.event.clone();
        let interval = ticker.interval_ms.max(1);
        let count = ticker.count;
        tokio::spawn(async move {
            let mut emitted = 0u32;
            loop {
                tokio::time::sleep(Duration::from_millis(
                    u64::from(interval) + u64::from(latency),
                ))
                .await;
                if let Some(limit) = count
                    && emitted >= limit
                {
                    return;
                }
                let mut rng = Rng::new(u64::from(emitted as u32) ^ u64::from(interval));
                let rendered = template(&path, &params).render(&text, &mut rng);
                if tx
                    .send(Out::Message(wrap(protocol, event.as_deref(), &rendered)))
                    .is_err()
                {
                    return;
                }
                emitted += 1;
                if count.is_none() {
                    continue;
                }
            }
        });
    }
    if let Some(replay) = &config.replay {
        let tx = tx.clone();
        let root = state.root().to_path_buf();
        let session = replay.session as f64;
        let speed = replay.speed.unwrap_or(1.0);
        let speed = if speed.is_finite() && speed > 0.0 {
            speed
        } else {
            1.0
        };
        tokio::spawn(async move {
            let Ok(events) = uf_core::realtime::archived_events(&root, session, 0, u32::MAX) else {
                return;
            };
            let events: Vec<_> = events
                .into_iter()
                .filter(|event| {
                    event.direction == Direction::Received
                        && matches!(event.kind.as_str(), "text" | "binary" | "event")
                })
                .collect();
            let Some(first) = events.first() else {
                return;
            };
            let base = first.at;
            let start = tokio::time::Instant::now();
            for event in events {
                let offset = ((event.at - base) / 1000.0 / speed).max(0.0);
                tokio::time::sleep_until(start + Duration::from_secs_f64(offset)).await;
                let text = if event.binary {
                    String::from_utf8_lossy(&event.bytes()).into_owned()
                } else {
                    event.text.clone()
                };
                if tx
                    .send(Out::Message(wrap(protocol, event.name.as_deref(), &text)))
                    .is_err()
                {
                    return;
                }
            }
        });
    }
}

/// Une connexion WebSocket ou Socket.IO simulée.
pub async fn serve_ws(
    socket: WebSocket,
    state: Arc<State>,
    route: RealtimeRoute,
    params: HashMap<String, String>,
) {
    let protocol = route.protocol;
    let config = route.config.clone();
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Out>();
    let writer = tokio::spawn(async move {
        while let Some(out) = rx.recv().await {
            match out {
                Out::Message(text) => {
                    if sink.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                Out::Close(code) => {
                    let _ = sink
                        .send(Message::Close(Some(CloseFrame {
                            code,
                            reason: "mock fault".into(),
                        })))
                        .await;
                    let _ = sink.close().await;
                    break;
                }
            }
        }
    });

    if protocol == MockProtocol::Sio {
        let sid = format!("mock-{}", std::process::id());
        let handshake = json!({
            "sid": sid,
            "upgrades": [],
            "pingInterval": 25000,
            "pingTimeout": 20000,
            "maxPayload": 1_000_000,
        });
        let _ = tx.send(Out::Message(format!("0{handshake}")));
    }

    let rules = replies(&config);
    let latency = config
        .faults
        .as_ref()
        .and_then(|faults| faults.latency_ms)
        .unwrap_or(0);
    let mut started = false;
    if protocol != MockProtocol::Sio {
        producers(&tx, &state, &config, &params, protocol, &mut started);
    }
    let disconnect_after = config
        .faults
        .as_ref()
        .and_then(|faults| faults.disconnect_after);
    let close_code = config.faults.as_ref().and_then(|faults| faults.close_code);
    let mut received = 0u32;

    while let Some(Ok(message)) = stream.next().await {
        let (event, raw, json) = match message {
            Message::Text(text) => {
                let text = text.to_string();
                if protocol == MockProtocol::Sio {
                    if text == "2" {
                        let _ = tx.send(Out::Message("3".to_owned()));
                        continue;
                    }
                    if text == "1" {
                        break;
                    }
                    if text.starts_with("40") {
                        let sid = format!("mock-{}", std::process::id());
                        let _ = tx.send(Out::Message(format!("40{}", json!({ "sid": sid }))));
                        producers(&tx, &state, &config, &params, protocol, &mut started);
                        continue;
                    }
                    match sio_incoming(&text) {
                        Some((event, raw, json)) => (event, raw, json),
                        None => continue,
                    }
                } else {
                    (
                        None,
                        text.clone(),
                        serde_json::from_str::<Value>(&text).ok(),
                    )
                }
            }
            Message::Binary(bytes) => (
                None,
                String::from_utf8_lossy(&bytes).into_owned(),
                serde_json::from_slice::<Value>(&bytes).ok(),
            ),
            Message::Close(_) => break,
            Message::Ping(_) | Message::Pong(_) => continue,
        };
        received += 1;
        for rule in &rules {
            if !matches(rule, event.as_deref(), &raw, json.as_ref()) {
                continue;
            }
            let delay = u64::from(rule.delay_ms) + u64::from(latency);
            let text = rule.text.clone();
            let event_name = rule.event_name.clone();
            let tx = tx.clone();
            tokio::spawn(async move {
                if delay > 0 {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                }
                let _ = tx.send(Out::Message(wrap(protocol, event_name.as_deref(), &text)));
            });
        }
        if let Some(limit) = disconnect_after
            && received >= limit
        {
            if let Some(code) = close_code {
                let _ = tx.send(Out::Close(code));
                let _ = writer.await;
                return;
            }
            writer.abort();
            return;
        }
    }
    drop(tx);
    let _ = writer.await;
}

/// `42["event", …]` → nom et arguments.
fn sio_incoming(text: &str) -> Option<(Option<String>, String, Option<Value>)> {
    let rest = text.strip_prefix("42")?;
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let value: Value = serde_json::from_str(rest).ok()?;
    let array = value.as_array()?;
    let mut iter = array.iter();
    let event = iter.next()?.as_str().map(str::to_owned);
    let args: Vec<Value> = iter.cloned().collect();
    let json = if args.len() == 1 {
        args[0].clone()
    } else {
        Value::Array(args)
    };
    Some((event, rest.to_owned(), Some(json)))
}

/// Flux SSE simulé (le client ne parle pas).
pub fn sse_response(
    state: Arc<State>,
    route: RealtimeRoute,
    params: HashMap<String, String>,
) -> Response {
    let protocol = MockProtocol::Sse;
    let config = route.config.clone();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Out>();
    tokio::spawn(async move {
        let mut started = false;
        let emitted = Arc::new(AtomicU32::new(0));
        producers(&tx, &state, &config, &params, protocol, &mut started);
        let disconnect_after = config
            .faults
            .as_ref()
            .and_then(|faults| faults.disconnect_after);
        let close_code = config.faults.as_ref().and_then(|faults| faults.close_code);
        let _ = emitted;
        if let Some(limit) = disconnect_after {
            tokio::time::sleep(Duration::from_millis(
                u64::from(limit).saturating_mul(50).max(50),
            ))
            .await;
            let _ = close_code;
            drop(tx);
        }
    });
    let stream = UnboundedReceiverStream::new(rx).filter_map(|out| async move {
        match out {
            Out::Message(text) => Some(Ok::<_, std::convert::Infallible>(bytes::Bytes::from(text))),
            Out::Close(_) => None,
        }
    });
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .header("connection", "keep-alive")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
