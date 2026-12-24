//! Relais WebSocket. Celui de `hudsucker` annonce au serveur la compression du
//! client sans savoir la lire, tait le sous-protocole choisi et accepte avant
//! d'avoir joint le serveur : ici, le client reçoit la vraie réponse du serveur.

use std::time::Duration;

use base64::Engine as _;
use hudsucker::Body;
use hudsucker::futures::stream::{SplitSink, SplitStream};
use hudsucker::futures::{SinkExt as _, StreamExt as _};
use hudsucker::hyper::header::{
    CONNECTION, CONTENT_LENGTH, SEC_WEBSOCKET_EXTENSIONS, TRANSFER_ENCODING, UPGRADE,
};
use hudsucker::hyper::{self, Request, Response, StatusCode, Uri};
use hudsucker::hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::{Connector, WebSocketStream, connect_async_tls_with_config};

use crate::journal::{CaptureMessage, Journal, Side};
use crate::server::{bad_gateway, headers_of};

/// Délai laissé à l'autre côté pour répondre à une fermeture.
const CLOSE_GRACE: Duration = Duration::from_secs(5);

/// Échange du journal ; absent pour un hôte ignoré.
#[derive(Clone)]
pub(crate) struct Record(pub Option<(Journal, u32)>);

impl Record {
    fn with(&self, write: impl FnOnce(&Journal, u32)) {
        if let Some((journal, id)) = &self.0 {
            write(journal, *id);
        }
    }

    fn message(&self, sent: bool, message: &Message) {
        let (content, binary) = match message {
            Message::Text(text) => (text.to_string(), false),
            Message::Binary(data) => (base64::engine::general_purpose::STANDARD.encode(data), true),
            _ => return,
        };
        self.with(|journal, id| {
            let message = CaptureMessage {
                sent,
                name: None,
                content,
                binary,
            };
            journal.message(id, message);
        });
    }
}

fn websocket_uri(uri: &Uri) -> Option<Uri> {
    let mut parts = uri.clone().into_parts();
    let scheme = match parts.scheme.as_ref().map(|s| s.as_str()) {
        Some("https" | "wss") => "wss",
        _ => "ws",
    };
    parts.scheme = scheme.parse().ok();
    Uri::from_parts(parts).ok()
}

/// Joint le serveur, rend sa réponse, puis relaie les messages en arrière-plan.
pub(crate) async fn relay(
    mut request: Request<Body>,
    connector: Connector,
    record: Record,
) -> Response<Body> {
    let upgrade = hyper::upgrade::on(&mut request);
    let (mut parts, _) = request.into_parts();
    let Some(uri) = websocket_uri(&parts.uri) else {
        record.with(|journal, id| journal.fail(id, format!("invalid URL: {}", parts.uri)));
        return bad_gateway();
    };
    if let Some(authority) = uri.authority()
        && let Ok(host) = authority.as_str().parse()
    {
        parts.headers.entry(hyper::header::HOST).or_insert(host);
    }
    parts.uri = uri;
    // La compression n'est pas prise en charge : ne pas la proposer au serveur.
    parts.headers.remove(SEC_WEBSOCKET_EXTENSIONS);
    let outgoing = Request::from_parts(parts, ());

    let connected = connect_async_tls_with_config(outgoing, None, false, Some(connector)).await;
    let (server, answer) = match connected {
        Ok(connected) => connected,
        Err(Error::Http(refusal)) => return refused(*refusal, &record),
        Err(error) => {
            record.with(|journal, id| journal.fail(id, error.to_string()));
            return bad_gateway();
        }
    };
    record.with(|journal, id| {
        journal.respond(id, answer.status().as_u16(), headers_of(answer.headers()));
    });
    tokio::spawn(async move {
        match upgrade.await {
            Ok(client) => {
                let client =
                    WebSocketStream::from_raw_socket(TokioIo::new(client), Role::Server, None)
                        .await;
                forward_both(client, server, &record).await;
                record.with(Journal::close);
            }
            Err(error) => record.with(|journal, id| journal.fail(id, error.to_string())),
        }
    });
    answer.map(|_| Body::empty())
}

/// Le serveur a répondu autre chose que 101 : le client voit ce refus.
fn refused(refusal: Response<Option<Vec<u8>>>, record: &Record) -> Response<Body> {
    let (mut parts, body) = refusal.into_parts();
    let body = body.unwrap_or_default();
    record.with(|journal, id| {
        journal.respond(id, parts.status.as_u16(), headers_of(&parts.headers));
        journal.body(id, Side::Response, &body);
        journal.body_end(id, Side::Response, None);
    });
    // Le body est relu d'un bloc : sa longueur est recalculée.
    for name in [CONTENT_LENGTH, TRANSFER_ENCODING, CONNECTION, UPGRADE] {
        parts.headers.remove(name);
    }
    if parts.status == StatusCode::SWITCHING_PROTOCOLS {
        return bad_gateway();
    }
    Response::from_parts(parts, Body::from(http_body_util::Full::new(body.into())))
}

async fn forward_both<C, S>(client: WebSocketStream<C>, server: WebSocketStream<S>, record: &Record)
where
    C: AsyncRead + AsyncWrite + Unpin,
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (client_out, client_in) = client.split();
    let (server_out, server_in) = server.split();
    let sent = forward(client_in, server_out, true, record);
    let received = forward(server_in, client_out, false, record);
    tokio::pin!(sent, received);
    // Un côté parti sans répondre ne garde pas l'autre ouvert.
    tokio::select! {
        () = &mut sent => { let _ = tokio::time::timeout(CLOSE_GRACE, received).await; }
        () = &mut received => { let _ = tokio::time::timeout(CLOSE_GRACE, sent).await; }
    }
}

async fn forward<A, B>(
    mut from: SplitStream<WebSocketStream<A>>,
    mut to: SplitSink<WebSocketStream<B>, Message>,
    sent: bool,
    record: &Record,
) where
    A: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    while let Some(message) = from.next().await {
        let message = match message {
            Ok(message) => message,
            Err(Error::ConnectionClosed | Error::AlreadyClosed | Error::Io(_)) => break,
            // Une coupure sans trame de fermeture arrive aussi sans proxy.
            Err(Error::Protocol(
                tokio_tungstenite::tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
            )) => break,
            Err(error) => {
                record.with(|journal, id| journal.fail(id, error.to_string()));
                break;
            }
        };
        // Chaque côté reçoit déjà le Pong du proxy.
        if matches!(message, Message::Pong(_)) {
            continue;
        }
        record.message(sent, &message);
        if to.send(message).await.is_err() {
            break;
        }
    }
    let _ = to.close().await;
}
