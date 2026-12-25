//! La WebSocket d'une page. Messages JSON :
//!
//! - page → agent : `{token}` d'abord, puis `{id, command, args}` et
//!   `{answer, value}` ; un flux est un argument `{"$channel": n}` ;
//! - agent → page : `{ready}`, `{id, value}` ou `{id, error}`, `{channel, message}`,
//!   `{ask, question}`, `{save, name}`, `{open}`.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt as _, StreamExt as _};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;
use uf_app::command::{Args, Sink};
use uf_core::CoreError;

use crate::Shared;
use crate::page::Page;

/// Temps laissé à la page pour donner son jeton.
const PATIENCE: Duration = Duration::from_secs(10);
/// Code de fermeture : jeton refusé.
const REFUSED: u16 = 4401;
/// Un import collé ou un body de requête passe dans un seul message.
const MAX_MESSAGE: usize = 256 << 20;

#[derive(Deserialize)]
#[serde(untagged)]
enum Incoming {
    Call {
        id: u64,
        command: String,
        args: Map<String, Value>,
    },
    Answer {
        answer: u64,
        value: Value,
    },
}

/// `Origin` est obligatoire ici : un navigateur l'envoie toujours, et CORS ne
/// protège pas les WebSockets.
pub async fn open(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .on_upgrade(move |socket| serve(shared, socket))
}

async fn serve(shared: Arc<Shared>, mut socket: WebSocket) {
    let first = tokio::time::timeout(PATIENCE, socket.recv()).await;
    let token = match first {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|message| message["token"].as_str().map(str::to_owned)),
        _ => None,
    };
    if !token.is_some_and(|token| shared.guard.known_token(&token)) {
        let refused = CloseFrame {
            code: REFUSED,
            reason: "token refused".into(),
        };
        let _ = socket.send(Message::Close(Some(refused))).await;
        return;
    }
    let (mut write, mut read) = socket.split();
    // Une seule file : un flux et la réponse de sa commande gardent leur ordre.
    let (out, mut queue) = mpsc::unbounded_channel::<String>();
    let _ = out.send(json!({ "ready": env!("CARGO_PKG_VERSION") }).to_string());
    let writer = tokio::spawn(async move {
        while let Some(text) = queue.recv().await {
            if write.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });
    let page = Arc::new(Page::new(
        {
            let out = out.clone();
            move |message| out.send(message.to_string()).is_ok()
        },
        shared.files.clone(),
    ));
    while let Some(Ok(message)) = read.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        match serde_json::from_str(&text) {
            Ok(Incoming::Call { id, command, args }) => {
                call(&shared, &page, &out, id, &command, args);
            }
            Ok(Incoming::Answer { answer, value }) => page.answer(answer, value),
            Err(_) => break,
        }
    }
    page.leave();
    // La file se ferme : les flux encore ouverts apprennent que la page est partie.
    writer.abort();
}

fn call(
    shared: &Shared,
    page: &Arc<Page>,
    out: &mpsc::UnboundedSender<String>,
    id: u64,
    name: &str,
    args: Map<String, Value>,
) {
    let out = out.clone();
    let Some(command) = shared.commands.iter().find(|c| c.name == name) else {
        let error = CoreError::new("command-unknown").arg("name", name);
        let _ = out.send(json!({ "id": id, "error": error }).to_string());
        return;
    };
    let messages = out.clone();
    let open = Box::new(move |value: &Value| {
        let channel = value.get("$channel")?.as_u64()?;
        let messages = messages.clone();
        let sink: Sink = Arc::new(move |text| {
            messages
                .send(format!(r#"{{"channel":{channel},"message":{text}}}"#))
                .is_ok()
        });
        Some(sink)
    });
    let reply = (command.run)(shared.app.with_host(page.clone()), Args::new(args, open));
    tokio::spawn(async move {
        let text = match reply.await {
            Ok(value) => format!(r#"{{"id":{id},"value":{value}}}"#),
            Err(error) => json!({ "id": id, "error": error }).to_string(),
        };
        let _ = out.send(text);
    });
}
