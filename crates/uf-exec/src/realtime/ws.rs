//! WebSocket (plan 42).

use std::sync::Arc;
use std::time::{Duration, Instant};

use uf_model::CoreError;

use super::frame::{self, Message};
use super::{
    Adapter, Command, Data, Direction, Ended, Failure, Link, Options, OutMessage, RealtimeEngine,
    Running, Session, Update,
};
use crate::http::ResolvedRequest;

/// Connexion WebSocket à ouvrir ; l'URL de `request` est en `http` ou `https`.
#[derive(Debug, Clone)]
pub struct WsConnection {
    pub request: ResolvedRequest,
    pub subprotocols: Vec<String>,
    pub compression: bool,
    /// Intervalle des pings automatiques.
    pub ping: Option<Duration>,
    pub max_message: usize,
}

impl RealtimeEngine {
    pub fn open_ws(
        &self,
        connection: WsConnection,
        options: Options,
        sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
    ) -> Arc<Session> {
        self.open(Box::new(connection), options, sink)
    }
}

pub(crate) fn unsupported() -> CoreError {
    CoreError::new("realtime-message-unsupported")
}

impl Adapter for WsConnection {
    fn run<'a>(&'a mut self, link: &'a mut Link) -> Running<'a> {
        Box::pin(self.live(link))
    }
}

impl WsConnection {
    async fn live(&mut self, link: &mut Link) -> Result<Ended, Failure> {
        let (mut reader, mut writer, handshake) = frame::connect(
            &self.request,
            &self.subprotocols,
            self.compression,
            self.max_message,
        )
        .await
        .map_err(|(error, handshake)| Failure {
            // Un refus HTTP ne changera pas en insistant.
            retry: handshake.is_none(),
            error,
            handshake,
        })?;
        link.opened(handshake);
        let period = self.ping.unwrap_or(Duration::from_secs(3600));
        let mut pings = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        // Dernier ping parti : contenu, numéro, heure.
        let mut waiting: Option<([u8; 4], u32, Instant)> = None;
        let mut closing = false;
        loop {
            tokio::select! {
                received = reader.next() => {
                    let received = received?;
                    let compressed = |event: &mut super::Event| {
                        if received.wire < event.size as usize {
                            event.wire_size = u32::try_from(received.wire).ok();
                        }
                    };
                    match received.message {
                        Message::Text(text) => {
                            let mut event = link.event(Direction::Received, "text", Data::Text(text));
                            compressed(&mut event);
                            link.push(event);
                        }
                        Message::Binary(bytes) => {
                            let mut event =
                                link.event(Direction::Received, "binary", Data::Binary(&bytes));
                            compressed(&mut event);
                            link.push(event);
                        }
                        Message::Ping(payload) => {
                            link.push(link.event(
                                Direction::Received,
                                "ping",
                                Data::Text(String::from_utf8_lossy(&payload).into_owned()),
                            ));
                            writer.pong(&payload).await?;
                        }
                        Message::Pong(payload) => {
                            let mut event =
                                link.event(Direction::Received, "pong", Data::Text(String::new()));
                            if let Some((_, seq, sent)) =
                                waiting.take_if(|(sent, ..)| sent[..] == payload[..])
                            {
                                event.reply_to = Some(seq);
                                event.latency_ms = Some(sent.elapsed().as_secs_f64() * 1000.0);
                            }
                            link.push(event);
                        }
                        Message::Close(code, reason) => {
                            let mut event =
                                link.event(Direction::Received, "close", Data::Text(reason));
                            event.detail = Some(format!("{{\"code\":{code}}}"));
                            link.push(event);
                            if !closing {
                                let _ = writer.close(code, "").await;
                            }
                            return Ok(Ended {
                                // 1000 : fin normale, rien à rouvrir.
                                retry: !closing && code != 1000,
                                wait: None,
                            });
                        }
                    }
                    link.breathe().await;
                }
                command = link.commands.recv() => match command {
                    None => return Ok(Ended::default()),
                    Some(Command::Close(code, reason)) => {
                        writer.close(code, &reason).await?;
                        closing = true;
                        let mut event = link.event(Direction::Sent, "close", Data::Text(reason));
                        event.detail = Some(format!("{{\"code\":{code}}}"));
                        link.push(event);
                    }
                    Some(Command::Send(message, reply)) => {
                        let (event, sent) = match message {
                            OutMessage::Text(text) => {
                                let sent = writer.send(false, text.as_bytes()).await;
                                (link.event(Direction::Sent, "text", Data::Text(text)), sent)
                            }
                            OutMessage::Binary(bytes) => {
                                let sent = writer.send(true, &bytes).await;
                                (link.event(Direction::Sent, "binary", Data::Binary(&bytes)), sent)
                            }
                            OutMessage::Ping => {
                                let payload = frame::random();
                                let sent = writer.ping(&payload).await;
                                let event =
                                    link.event(Direction::Sent, "ping", Data::Text(String::new()));
                                waiting = Some((payload, 0, Instant::now()));
                                (event, sent)
                            }
                            _ => {
                                let _ = reply.send(Err(unsupported()));
                                continue;
                            }
                        };
                        match sent {
                            Ok(wire) => {
                                let mut event = event;
                                if wire < event.size as usize {
                                    event.wire_size = u32::try_from(wire).ok();
                                }
                                let ping = event.kind == "ping";
                                let seq = link.push(event);
                                if let Some(waiting) = waiting.as_mut().filter(|_| ping) {
                                    waiting.1 = seq;
                                }
                                let _ = reply.send(Ok(seq));
                            }
                            Err(error) => {
                                let _ = reply.send(Err(error.clone()));
                                return Err(error.into());
                            }
                        }
                    }
                },
                _ = pings.tick(), if self.ping.is_some() => {
                    let payload = frame::random();
                    writer.ping(&payload).await?;
                    let seq =
                        link.push(link.event(Direction::Sent, "ping", Data::Text(String::new())));
                    waiting = Some((payload, seq, Instant::now()));
                }
            }
        }
    }
}
