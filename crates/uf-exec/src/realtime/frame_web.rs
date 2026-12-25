//! WebSocket du navigateur, avec la même interface que notre codec
//! (`frame.rs`) : il masque les trames, les pings et la négociation.

use tokio::sync::mpsc;
use uf_model::CoreError;

use super::Handshake;
use crate::http::{Header, ResolvedRequest, Timings};
use crate::web::{Signal, Socket};

/// Message reçu.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Message {
    Text(String),
    Binary(Vec<u8>),
    /// Jamais rendus : le navigateur y répond lui-même.
    #[expect(dead_code)]
    Ping(Vec<u8>),
    #[expect(dead_code)]
    Pong(Vec<u8>),
    /// Code et raison ; 1005 si le serveur n'en donne pas.
    Close(u16, String),
}

#[derive(Debug)]
pub(crate) struct Received {
    pub message: Message,
    pub wire: usize,
}

pub(crate) struct Reader {
    signals: mpsc::UnboundedReceiver<Signal>,
    max: usize,
    /// Ferme la connexion avec le dernier des deux.
    _socket: std::sync::Arc<Socket>,
}

pub(crate) struct Writer {
    socket: std::sync::Arc<Socket>,
}

const CONNECT_TIMEOUT_MS: u64 = 30_000;

pub(crate) fn random<const N: usize>() -> [u8; N] {
    let mut out = [0; N];
    getrandom::fill(&mut out).expect("source aléatoire du navigateur");
    out
}

fn lost(message: &str) -> CoreError {
    CoreError::new("realtime-lost").arg("message", message)
}

/// Ouvre une connexion WebSocket. Le navigateur ne dit pas pourquoi il échoue.
pub(crate) async fn connect(
    request: &ResolvedRequest,
    subprotocols: &[String],
    _compression: bool,
    max: usize,
) -> Result<(Reader, Writer, Handshake), (CoreError, Option<Box<Handshake>>)> {
    let plain = |error| (error, None);
    // Le navigateur n'accepte aucun en-tête à l'ouverture. Perdre une
    // authentification en silence tromperait : on le dit.
    let lost_header = request.headers.iter().find(|header| {
        ![
            "user-agent",
            "accept",
            "accept-encoding",
            "origin",
            "cache-control",
        ]
        .iter()
        .any(|own| header.name.eq_ignore_ascii_case(own))
    });
    if let Some(header) = lost_header {
        return Err(plain(
            CoreError::new("browser-header").arg("name", header.name.as_str()),
        ));
    }
    if request.digest.is_some() {
        return Err(plain(CoreError::new("realtime-auth-unsupported")));
    }
    let mut url = url::Url::parse(&request.url)
        .map_err(|_| plain(CoreError::new("url-invalid").arg("url", request.url.as_str())))?;
    let scheme = match url.scheme() {
        "https" | "wss" => "wss",
        _ => "ws",
    };
    let _ = url.set_scheme(scheme);
    url.set_fragment(None);
    let started = std::time::Instant::now();
    let (socket, mut signals) = Socket::open(url.as_str(), subprotocols);
    let socket = std::sync::Arc::new(socket);
    let limit = request
        .settings
        .connect_timeout_ms
        .unwrap_or(CONNECT_TIMEOUT_MS);
    let first = tokio::time::timeout(std::time::Duration::from_millis(limit), signals.recv())
        .await
        .map_err(|_| plain(CoreError::new("http-timeout")))?;
    let protocol = match first {
        Some(Signal::Open(protocol)) => protocol,
        _ => {
            return Err(plain(
                CoreError::new("browser-blocked").arg("url", url.as_str()),
            ));
        }
    };
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let handshake = Handshake {
        url: request.url.clone(),
        status: 101,
        request_headers: vec![Header::new("Upgrade", "websocket")],
        protocol: (!protocol.is_empty()).then_some(protocol),
        timings: Timings {
            starttransfer: ms,
            total: ms,
            ..Timings::default()
        },
        ..Handshake::default()
    };
    let reader = Reader {
        signals,
        max,
        _socket: socket.clone(),
    };
    Ok((reader, Writer { socket }, handshake))
}

impl Reader {
    /// Message suivant. Peut être abandonné et rappelé sans rien perdre.
    pub async fn next(&mut self) -> Result<Received, CoreError> {
        let (message, wire) = match self.signals.recv().await {
            Some(Signal::Text(text)) => {
                let wire = text.len();
                (Message::Text(text), wire)
            }
            Some(Signal::Binary(bytes)) => {
                let wire = bytes.len();
                (Message::Binary(bytes), wire)
            }
            // 1006 : coupure, que le navigateur présente comme une fermeture.
            Some(Signal::Close(1006, reason)) => return Err(lost(&reason)),
            Some(Signal::Close(code, reason)) => (Message::Close(code, reason), 0),
            Some(Signal::Open(_)) | None => return Err(lost("EOF")),
        };
        if wire > self.max {
            return Err(CoreError::new("realtime-too-large").arg("limit", self.max));
        }
        Ok(Received { message, wire })
    }
}

impl Writer {
    pub async fn send(&mut self, binary: bool, payload: &[u8]) -> Result<usize, CoreError> {
        self.socket.send(binary, payload);
        Ok(payload.len())
    }

    pub async fn ping(&mut self, _payload: &[u8]) -> Result<usize, CoreError> {
        Err(CoreError::new("browser-unsupported").arg("feature", "ping"))
    }

    pub async fn pong(&mut self, _payload: &[u8]) -> Result<usize, CoreError> {
        Ok(0)
    }

    pub async fn close(&mut self, code: u16, reason: &str) -> Result<usize, CoreError> {
        self.socket.close(code, reason);
        Ok(0)
    }
}
