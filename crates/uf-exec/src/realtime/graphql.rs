//! Subscriptions GraphQL sur WebSocket (plan 45) : `graphql-transport-ws` (celui
//! de la bibliothèque graphql-ws) et l'ancien `graphql-ws`
//! (subscriptions-transport-ws). Le serveur choisit entre les deux.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use uf_model::CoreError;

use super::frame::{self, Message, Writer};
use super::{
    Adapter, Command, Data, Direction, Ended, Event, Failure, Link, Options, OutMessage,
    RealtimeEngine, Running, Session, Update,
};
use crate::http::ResolvedRequest;

const MODERN: &str = "graphql-transport-ws";
const LEGACY: &str = "graphql-ws";
/// Attente de `connection_ack`.
const ACK_TIMEOUT: Duration = Duration::from_secs(10);

/// Connexion à ouvrir ; l'URL de `request` est en `http` ou `https`.
#[derive(Debug, Clone)]
pub struct GraphqlConnection {
    pub request: ResolvedRequest,
    /// Opérations lancées à l'ouverture : `{ query, variables, operationName }`.
    pub operations: Vec<Value>,
    /// Contenu de `connection_init`.
    pub init: Option<Value>,
    pub max_message: usize,
}

impl RealtimeEngine {
    pub fn open_graphql(
        &self,
        connection: GraphqlConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        self.open(Box::new(connection), options, sink)
    }
}

impl Adapter for GraphqlConnection {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

fn broken(message: &str) -> CoreError {
    CoreError::new("realtime-protocol").arg("message", message)
}

/// Ligne du journal d'un message du protocole : son type et son contenu.
fn line(link: &Link, direction: Direction, kind: &str, id: Option<&str>, payload: &Value) -> Event {
    let text = match payload {
        Value::Null => String::new(),
        payload => payload.to_string(),
    };
    let mut event = link.event(direction, "event", Data::Text(text));
    event.name = Some(kind.to_owned());
    event.detail = id.map(|id| json!({ "id": id }).to_string());
    event
}

/// Une coupure avec l'un de ces codes ne changera pas en insistant.
fn fatal(code: u16) -> bool {
    matches!(code, 1000 | 1002 | 4004 | 4005 | 4400..=4499)
}

struct Talk {
    writer: Writer,
    legacy: bool,
    /// Opérations en cours : identifiant et numéro de la ligne envoyée.
    active: Vec<(String, u32)>,
    next: u32,
}

impl Talk {
    async fn say(&mut self, message: Value) -> Result<(), CoreError> {
        self.writer
            .send(false, message.to_string().as_bytes())
            .await?;
        Ok(())
    }

    async fn subscribe(&mut self, link: &Link, operation: &Value) -> Result<u32, CoreError> {
        self.next += 1;
        let id = self.next.to_string();
        let kind = if self.legacy { "start" } else { "subscribe" };
        self.say(json!({ "id": id, "type": kind, "payload": operation }))
            .await?;
        let seq = link.push(line(link, Direction::Sent, kind, Some(&id), operation));
        self.active.push((id, seq));
        Ok(seq)
    }

    async fn finish(&mut self, link: &Link, code: u16, reason: &str) -> Result<(), CoreError> {
        for (id, _) in std::mem::take(&mut self.active) {
            let kind = if self.legacy { "stop" } else { "complete" };
            self.say(json!({ "id": id, "type": kind })).await?;
            link.push(line(link, Direction::Sent, kind, Some(&id), &Value::Null));
        }
        if self.legacy {
            self.say(json!({ "type": "connection_terminate" })).await?;
        }
        self.writer.close(code, reason).await?;
        Ok(())
    }
}

impl GraphqlConnection {
    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        let offered = [MODERN.to_owned(), LEGACY.to_owned()];
        let (mut reader, writer, handshake) =
            frame::connect(&self.request, &offered, true, self.max_message)
                .await
                .map_err(|(error, handshake)| Failure {
                    retry: handshake.is_none(),
                    error,
                    handshake,
                })?;
        let mut talk = Talk {
            writer,
            legacy: handshake.protocol.as_deref() == Some(LEGACY),
            active: Vec::new(),
            next: 0,
        };
        let init = self.init.clone().unwrap_or(Value::Null);
        let mut hello = json!({ "type": "connection_init" });
        if !init.is_null() {
            hello["payload"] = init.clone();
        }
        talk.say(hello).await?;
        link.push(line(link, Direction::Sent, "connection_init", None, &init));
        // La session n'est ouverte qu'une fois acceptée par le serveur.
        let mut greeting = Some(Box::new(handshake));
        let deadline = tokio::time::Instant::now() + ACK_TIMEOUT;
        let mut closing = false;
        loop {
            tokio::select! {
                received = reader.next() => {
                    let text = match received?.message {
                        Message::Text(text) => text,
                        Message::Ping(payload) => {
                            talk.writer.pong(&payload).await?;
                            continue;
                        }
                        Message::Close(code, reason) => {
                            if !closing {
                                let _ = talk.writer.close(code, "").await;
                            }
                            if greeting.is_some() {
                                return Err(Failure {
                                    error: CoreError::new("graphql-ws-refused")
                                        .arg("code", code)
                                        .arg("reason", reason),
                                    handshake: greeting,
                                    retry: false,
                                });
                            }
                            let mut event =
                                link.event(Direction::Received, "close", Data::Text(reason));
                            event.detail = Some(format!("{{\"code\":{code}}}"));
                            link.push(event);
                            return Ok(Ended { retry: !closing && !fatal(code), wait: None });
                        }
                        _ => continue,
                    };
                    let message: Value = serde_json::from_str(&text)
                        .map_err(|_| broken("invalid JSON message"))?;
                    let kind = message["type"].as_str().unwrap_or_default();
                    let id = message["id"].as_str();
                    let payload = &message["payload"];
                    let started = id.and_then(|id| {
                        talk.active.iter().find(|(known, _)| known == id).map(|(_, seq)| *seq)
                    });
                    match kind {
                        // Battements de l'ancien protocole : rien à montrer.
                        "ka" => continue,
                        "ping" => {
                            talk.say(json!({ "type": "pong" })).await?;
                            continue;
                        }
                        "pong" => continue,
                        "connection_error" => {
                            return Err(Failure {
                                error: CoreError::new("graphql-ws-refused")
                                    .arg("code", 4403)
                                    .arg("reason", payload.to_string()),
                                handshake: greeting,
                                retry: false,
                            });
                        }
                        "connection_ack" => {
                            if let Some(handshake) = greeting.take() {
                                link.opened(*handshake);
                                link.push(line(link, Direction::Received, kind, None, payload));
                                for operation in &self.operations {
                                    talk.subscribe(link, operation).await?;
                                }
                            }
                        }
                        // Un message d'une opération déjà arrêtée est ignoré.
                        _ if id.is_some() && started.is_none() => {}
                        _ => {
                            let mut event = line(link, Direction::Received, kind, id, payload);
                            event.reply_to = started;
                            link.push(event);
                            if matches!(kind, "complete" | "error") {
                                talk.active.retain(|(known, _)| Some(known.as_str()) != id);
                                if talk.active.is_empty() && !closing {
                                    // Plus rien n'est attendu : fin normale.
                                    talk.finish(link, 1000, "").await?;
                                    closing = true;
                                }
                            }
                        }
                    }
                    link.breathe().await;
                }
                command = link.commands.recv() => match command {
                    None => return Ok(Ended::default()),
                    Some(Command::Close(code, reason)) => {
                        talk.finish(link, code, &reason).await?;
                        closing = true;
                    }
                    // Une opération de plus sur la même connexion.
                    Some(Command::Send(OutMessage::Text(text), reply)) if greeting.is_none() => {
                        let sent = match serde_json::from_str::<Value>(&text) {
                            Ok(operation) if operation["query"].is_string() => {
                                talk.subscribe(link, &operation).await
                            }
                            _ => Err(CoreError::new("graphql-invalid")
                                .arg("message", "{ query, variables }")),
                        };
                        let _ = reply.send(sent);
                    }
                    Some(Command::Send(_, reply)) => {
                        let _ = reply.send(Err(super::ws::unsupported()));
                    }
                },
                () = tokio::time::sleep_until(deadline), if greeting.is_some() => {
                    return Err(Failure {
                        error: CoreError::new("graphql-ws-no-ack"),
                        handshake: greeting,
                        retry: false,
                    });
                }
            }
        }
    }
}
