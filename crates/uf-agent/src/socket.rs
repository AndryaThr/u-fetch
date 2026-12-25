//! La WebSocket d'une page : `{token}` d'abord, l'agent répond `{ready}`, puis les
//! messages d'[`uf_app::page`].

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uf_app::page::Session;

use crate::Shared;

/// Temps laissé à la page pour donner son jeton.
const PATIENCE: Duration = Duration::from_secs(10);
/// Code de fermeture : jeton refusé.
const REFUSED: u16 = 4401;
/// Un import collé ou un body de requête passe dans un seul message.
const MAX_MESSAGE: usize = 256 << 20;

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
    let session = Session::new(
        &shared.app,
        shared.commands.clone(),
        shared.files.clone(),
        Arc::new(move |text| out.send(text).is_ok()),
    );
    while let Some(Ok(message)) = read.next().await {
        if let Message::Text(text) = message
            && !session.receive(&text)
        {
            break;
        }
    }
    session.leave();
    // La file se ferme : les flux encore ouverts apprennent que la page est partie.
    writer.abort();
}
