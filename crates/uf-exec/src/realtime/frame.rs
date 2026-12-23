//! WebSocket (RFC 6455) et `permessage-deflate` (RFC 7692), côté client.
//!
//! Codec maison : `tungstenite` ne gère pas la compression et ne rend pas le
//! body d'un upgrade refusé. Socket.IO, MQTT et GraphQL s'en servent aussi.

use base64::Engine as _;
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use sha1::{Digest, Sha1};
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use uf_model::CoreError;

use super::Handshake;
use crate::http::{Header, ResolvedRequest};
use crate::net::{self, Stream};

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
/// Body d'un refus gardé pour l'affichage.
const MAX_REFUSAL: usize = 256 * 1024;
const MAX_HEAD: usize = 64 * 1024;

/// Message reçu.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Message {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    /// Code et raison ; 1005 si le serveur n'en donne pas.
    Close(u16, String),
}

/// Message et octets reçus sur le fil (compressés s'il y a lieu).
#[derive(Debug)]
pub(crate) struct Received {
    pub message: Message,
    pub wire: usize,
}

pub(crate) fn random<const N: usize>() -> [u8; N] {
    let mut out = [0; N];
    net::provider()
        .secure_random
        .fill(&mut out)
        .expect("source aléatoire du système");
    out
}

fn broken(message: impl std::fmt::Display) -> CoreError {
    CoreError::new("realtime-protocol").arg("message", message.to_string())
}

fn lost(error: std::io::Error) -> CoreError {
    CoreError::new("realtime-lost").arg("message", error.to_string())
}

pub(crate) struct Reader {
    io: ReadHalf<Box<dyn Stream>>,
    buffer: Vec<u8>,
    inflate: Option<(Decompress, bool)>,
    max: usize,
    /// Fragments du message en cours : opcode, compressé, données, octets reçus.
    partial: Option<(u8, bool, Vec<u8>, usize)>,
}

pub(crate) struct Writer {
    io: WriteHalf<Box<dyn Stream>>,
    deflate: Option<(Compress, bool)>,
}

/// Délai d'ouverture par défaut, upgrade compris.
const CONNECT_TIMEOUT_MS: u64 = 30_000;

/// Ouvre une connexion WebSocket. Un refus rend le handshake et sa réponse.
pub(crate) async fn connect(
    request: &ResolvedRequest,
    subprotocols: &[String],
    compression: bool,
    max: usize,
) -> Result<(Reader, Writer, Handshake), (CoreError, Option<Box<Handshake>>)> {
    let limit = request
        .settings
        .connect_timeout_ms
        .unwrap_or(CONNECT_TIMEOUT_MS);
    // Un serveur peut accepter TCP et ne jamais répondre à l'upgrade.
    tokio::time::timeout(
        std::time::Duration::from_millis(limit),
        open(request, subprotocols, compression, max),
    )
    .await
    .unwrap_or_else(|_| Err((CoreError::new("http-timeout"), None)))
}

async fn open(
    request: &ResolvedRequest,
    subprotocols: &[String],
    compression: bool,
    max: usize,
) -> Result<(Reader, Writer, Handshake), (CoreError, Option<Box<Handshake>>)> {
    let plain = |error| (error, None);
    if request.digest.is_some() {
        return Err(plain(CoreError::new("realtime-auth-unsupported")));
    }
    let connected = net::connect(request, &[b"http/1.1"]).await.map_err(plain)?;
    let url = url::Url::parse(&request.url)
        .map_err(|_| plain(CoreError::new("url-invalid").arg("url", request.url.as_str())))?;
    let key = base64::engine::general_purpose::STANDARD.encode(random::<16>());
    let mut headers = vec![
        Header::new(
            "Host",
            match url.port() {
                Some(port) => format!("{}:{port}", url.host_str().unwrap_or_default()),
                None => url.host_str().unwrap_or_default().to_owned(),
            },
        ),
        Header::new("Upgrade", "websocket"),
        Header::new("Connection", "Upgrade"),
        Header::new("Sec-WebSocket-Key", key.clone()),
        Header::new("Sec-WebSocket-Version", "13"),
    ];
    if !subprotocols.is_empty() {
        headers.push(Header::new(
            "Sec-WebSocket-Protocol",
            subprotocols.join(", "),
        ));
    }
    if compression {
        headers.push(Header::new(
            "Sec-WebSocket-Extensions",
            "permessage-deflate",
        ));
    }
    for header in &request.headers {
        // Un header de la requête remplace le nôtre, sauf la clé, vérifiée plus bas.
        if header.name.eq_ignore_ascii_case("sec-websocket-key") {
            continue;
        }
        headers.retain(|own| !own.name.eq_ignore_ascii_case(&header.name));
        headers.push(header.clone());
    }
    let mut head = format!("GET {}", url.path());
    if let Some(query) = url.query() {
        head.push('?');
        head.push_str(query);
    }
    head.push_str(" HTTP/1.1\r\n");
    for header in &headers {
        if header.name.contains(['\r', '\n']) || header.value.contains(['\r', '\n']) {
            return Err(plain(broken(&header.name)));
        }
        head.push_str(&format!("{}: {}\r\n", header.name, header.value));
    }
    head.push_str("\r\n");
    let (mut read, mut write) = tokio::io::split(connected.stream);
    let started = std::time::Instant::now();
    write
        .write_all(head.as_bytes())
        .await
        .map_err(|e| plain(lost(e)))?;
    let mut handshake = Handshake {
        url: request.url.clone(),
        request_headers: headers,
        timings: connected.timings,
        remote_ip: connected.remote_ip,
        ..Handshake::default()
    };
    let mut buffer = Vec::new();
    let end = loop {
        if let Some(end) = parse_head(&buffer, &mut handshake).map_err(plain)? {
            break end;
        }
        if buffer.len() > MAX_HEAD
            || read
                .read_buf(&mut buffer)
                .await
                .map_err(|e| plain(lost(e)))?
                == 0
        {
            return Err(plain(broken("handshake")));
        }
    };
    let waited = started.elapsed().as_secs_f64() * 1000.0;
    handshake.timings.starttransfer = handshake.timings.pretransfer + waited;
    handshake.timings.total = handshake.timings.starttransfer;
    let mut buffer = buffer.split_off(end);
    let value = |name: &str| {
        handshake
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.clone())
    };
    if handshake.status != 101 {
        let length = value("content-length").and_then(|v| v.parse::<usize>().ok());
        let chunked = value("transfer-encoding").is_some_and(|v| v.contains("chunked"));
        let wanted = length.unwrap_or(MAX_REFUSAL).min(MAX_REFUSAL);
        // Un serveur qui garde la connexion ouverte ne bloque pas l'affichage.
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while buffer.len() < wanted && !(chunked && buffer.ends_with(b"0\r\n\r\n")) {
                match read.read_buf(&mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
        })
        .await;
        buffer.truncate(MAX_REFUSAL);
        let body = if chunked { unchunk(&buffer) } else { buffer };
        handshake.body = String::from_utf8_lossy(&body).into_owned();
        let error = CoreError::new("realtime-refused").arg("status", handshake.status);
        return Err((error, Some(Box::new(handshake))));
    }
    let mut hash = Sha1::new();
    hash.update(key.as_bytes());
    hash.update(GUID.as_bytes());
    let expected = base64::engine::general_purpose::STANDARD.encode(hash.finalize());
    if value("sec-websocket-accept").as_deref() != Some(expected.as_str()) {
        return Err((broken("Sec-WebSocket-Accept"), Some(Box::new(handshake))));
    }
    handshake.protocol = value("sec-websocket-protocol");
    let extension = value("sec-websocket-extensions").unwrap_or_default();
    let compressed = extension.contains("permessage-deflate");
    handshake.compressed = compressed;
    let reader = Reader {
        io: read,
        buffer,
        inflate: compressed.then(|| {
            (
                Decompress::new(false),
                extension.contains("server_no_context_takeover"),
            )
        }),
        max,
        partial: None,
    };
    let writer = Writer {
        io: write,
        deflate: compressed.then(|| {
            (
                Compress::new(Compression::default(), false),
                extension.contains("client_no_context_takeover"),
            )
        }),
    };
    Ok((reader, writer, handshake))
}

/// Lit la tête de la réponse ; `None` si elle est incomplète.
fn parse_head(buffer: &[u8], out: &mut Handshake) -> Result<Option<usize>, CoreError> {
    let mut slots = [httparse::EMPTY_HEADER; 128];
    let mut response = httparse::Response::new(&mut slots);
    match response.parse(buffer).map_err(broken)? {
        httparse::Status::Partial => Ok(None),
        httparse::Status::Complete(end) => {
            out.status = response.code.unwrap_or_default();
            out.reason = response.reason.unwrap_or_default().to_owned();
            out.headers = response
                .headers
                .iter()
                .map(|h| Header::new(h.name, String::from_utf8_lossy(h.value)))
                .collect();
            Ok(Some(end))
        }
    }
}

fn unchunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(at) = data.windows(2).position(|w| w == b"\r\n") {
        let size = std::str::from_utf8(&data[..at])
            .ok()
            .and_then(|line| usize::from_str_radix(line.split(';').next()?.trim(), 16).ok());
        let Some(size) = size.filter(|size| *size > 0) else {
            break;
        };
        let start = at + 2;
        let end = start.saturating_add(size).min(data.len());
        out.extend_from_slice(&data[start..end]);
        data = data.get(end + 2..).unwrap_or_default();
    }
    out
}

impl Reader {
    /// Message suivant. Peut être abandonné et rappelé sans rien perdre.
    pub async fn next(&mut self) -> Result<Received, CoreError> {
        loop {
            if let Some(received) = self.take()? {
                return Ok(received);
            }
            if self.io.read_buf(&mut self.buffer).await.map_err(lost)? == 0 {
                return Err(CoreError::new("realtime-lost").arg("message", "EOF"));
            }
        }
    }

    /// Consomme les trames complètes du tampon jusqu'à un message entier.
    fn take(&mut self) -> Result<Option<Received>, CoreError> {
        loop {
            let data = &self.buffer;
            if data.len() < 2 {
                return Ok(None);
            }
            let (first, second) = (data[0], data[1]);
            let (fin, compressed, opcode) = (first & 0x80 != 0, first & 0x40 != 0, first & 0x0f);
            if first & 0x30 != 0 || (compressed && self.inflate.is_none()) || second & 0x80 != 0 {
                return Err(broken("RSV/MASK"));
            }
            let (header, length) = match second & 0x7f {
                126 if data.len() < 4 => return Ok(None),
                126 => (4, u64::from(u16::from_be_bytes([data[2], data[3]]))),
                127 if data.len() < 10 => return Ok(None),
                127 => (
                    10,
                    u64::from_be_bytes(data[2..10].try_into().unwrap_or_default()),
                ),
                short => (2, u64::from(short)),
            };
            let held = self
                .partial
                .as_ref()
                .map_or(0, |(_, _, data, _)| data.len());
            if length > (self.max.saturating_sub(held)) as u64 {
                return Err(self.too_large());
            }
            let end = header + length as usize;
            if data.len() < end {
                return Ok(None);
            }
            let payload = data[header..end].to_vec();
            self.buffer.drain(..end);
            if opcode >= 8 {
                if !fin || length > 125 {
                    return Err(broken("control frame"));
                }
                let message = match opcode {
                    8 if payload.len() < 2 => Message::Close(1005, String::new()),
                    8 => Message::Close(
                        u16::from_be_bytes([payload[0], payload[1]]),
                        String::from_utf8_lossy(&payload[2..]).into_owned(),
                    ),
                    9 => Message::Ping(payload),
                    10 => Message::Pong(payload),
                    other => return Err(broken(format!("opcode {other}"))),
                };
                return Ok(Some(Received { message, wire: end }));
            }
            match (&mut self.partial, opcode) {
                (Some((_, _, data, wire)), 0) => {
                    data.extend_from_slice(&payload);
                    *wire += end;
                }
                (None, 1 | 2) => self.partial = Some((opcode, compressed, payload, end)),
                _ => return Err(broken(format!("opcode {opcode}"))),
            }
            if !fin {
                continue;
            }
            let Some((opcode, compressed, mut data, wire)) = self.partial.take() else {
                continue;
            };
            if compressed {
                data = self.expand(data)?;
            }
            let message = if opcode == 1 {
                Message::Text(String::from_utf8(data).map_err(|_| broken("UTF-8"))?)
            } else {
                Message::Binary(data)
            };
            return Ok(Some(Received { message, wire }));
        }
    }

    fn too_large(&self) -> CoreError {
        CoreError::new("realtime-too-large").arg("limit", self.max)
    }

    fn expand(&mut self, mut data: Vec<u8>) -> Result<Vec<u8>, CoreError> {
        data.extend_from_slice(&[0, 0, 0xff, 0xff]);
        let mut out = Vec::with_capacity(data.len() * 4);
        let max = self.max;
        let Some((inflate, reset)) = &mut self.inflate else {
            return Ok(data);
        };
        let start = inflate.total_in();
        loop {
            let used = (inflate.total_in() - start) as usize;
            if out.len() > max {
                return Err(CoreError::new("realtime-too-large").arg("limit", max));
            }
            if out.capacity() == out.len() {
                out.reserve(out.len().max(4096));
            }
            let room = out.capacity();
            let status = inflate
                .decompress_vec(&data[used..], &mut out, FlushDecompress::Sync)
                .map_err(broken)?;
            let finished = (inflate.total_in() - start) as usize == data.len() && out.len() < room;
            if finished || status == Status::StreamEnd {
                break;
            }
        }
        if *reset {
            inflate.reset(false);
        }
        Ok(out)
    }
}

impl Writer {
    /// Écrit une trame ; rend les octets partis sur le fil.
    async fn frame(&mut self, first: u8, payload: &[u8]) -> Result<usize, CoreError> {
        let mut out = Vec::with_capacity(payload.len() + 14);
        out.push(first);
        match payload.len() {
            short @ 0..=125 => out.push(0x80 | short as u8),
            medium @ 126..=0xffff => {
                out.push(0x80 | 126);
                out.extend((medium as u16).to_be_bytes());
            }
            long => {
                out.push(0x80 | 127);
                out.extend((long as u64).to_be_bytes());
            }
        }
        let mask: [u8; 4] = random();
        out.extend(mask);
        out.extend(payload.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
        self.io.write_all(&out).await.map_err(lost)?;
        self.io.flush().await.map_err(lost)?;
        Ok(out.len())
    }

    pub async fn send(&mut self, binary: bool, payload: &[u8]) -> Result<usize, CoreError> {
        let opcode = if binary { 0x82 } else { 0x81 };
        let Some((deflate, reset)) = &mut self.deflate else {
            return self.frame(opcode, payload).await;
        };
        let mut out = Vec::with_capacity(payload.len() / 2 + 64);
        let start = deflate.total_in();
        loop {
            if out.capacity() - out.len() < 64 {
                out.reserve(out.len().max(4096));
            }
            let used = (deflate.total_in() - start) as usize;
            deflate
                .compress_vec(&payload[used..], &mut out, FlushCompress::Sync)
                .map_err(broken)?;
            let done = (deflate.total_in() - start) as usize == payload.len();
            if done && out.len() < out.capacity() {
                break;
            }
        }
        if out.ends_with(&[0, 0, 0xff, 0xff]) {
            out.truncate(out.len() - 4);
        }
        if *reset {
            deflate.reset();
        }
        self.frame(opcode | 0x40, &out).await
    }

    pub async fn ping(&mut self, payload: &[u8]) -> Result<usize, CoreError> {
        self.frame(0x89, payload).await
    }

    pub async fn pong(&mut self, payload: &[u8]) -> Result<usize, CoreError> {
        self.frame(0x8a, payload).await
    }

    pub async fn close(&mut self, code: u16, reason: &str) -> Result<usize, CoreError> {
        let mut payload = Vec::new();
        // 1005 et 1006 ne s'écrivent jamais sur le fil.
        if !matches!(code, 1005 | 1006) {
            payload.extend(code.to_be_bytes());
            let mut end = reason.len().min(123);
            while !reason.is_char_boundary(end) {
                end -= 1;
            }
            payload.extend(&reason.as_bytes()[..end]);
        }
        self.frame(0x88, &payload).await
    }
}
