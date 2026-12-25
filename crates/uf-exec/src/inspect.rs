//! Inspection d'un envoi (plan 49) : octets échangés, trames HTTP/2, connexion
//! et certificats. Tenue par l'`ExecId`, en mémoire seulement.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use base64::Engine as _;
use serde::Serialize;

use crate::http::ExecId;

/// Octets gardés par envoi, et par entrée.
const MAX_BYTES: usize = 512 * 1024;
const MAX_ENTRY: usize = 64 * 1024;
const MAX_ENTRIES: usize = 2_000;
/// Inspections gardées ; au-delà, les plus anciennes sont libérées.
const MAX_KEPT: usize = 32;

/// Ce qui s'est passé sur le réseau pendant un envoi.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub connection: ConnectionInfo,
    pub tls: Option<TlsInfo>,
    pub entries: Vec<InspectEntry>,
    /// Des entrées ou des octets ont été laissés de côté.
    pub truncated: bool,
}

/// Dernière connexion utilisée par l'envoi.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    pub remote_ip: Option<String>,
    pub remote_port: Option<u16>,
    pub local_ip: Option<String>,
    pub local_port: Option<u16>,
    /// Aucune connexion n'a été ouverte pour cet envoi.
    pub reused: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TlsInfo {
    /// `TLSv1.3`…
    pub version: Option<String>,
    pub cipher: Option<String>,
    /// Protocole négocié : `h2`, `http/1.1`, `h3`.
    pub alpn: Option<String>,
    /// Chaîne présentée par le serveur, son certificat d'abord.
    pub certificates: Vec<Certificate>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Certificate {
    pub subject: String,
    pub issuer: String,
    pub serial: String,
    /// Validité, en millisecondes depuis 1970.
    pub not_before: f64,
    pub not_after: f64,
    /// Noms et adresses couverts (`subjectAltName`).
    pub names: Vec<String>,
    /// Empreinte SHA-256 en hexadécimal.
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum InspectKind {
    /// Remarque de la bibliothèque réseau.
    Info,
    Headers,
    Data,
    /// Trame HTTP/2.
    Frame,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct InspectEntry {
    /// Millisecondes depuis le début de l'envoi.
    pub at: f64,
    pub kind: InspectKind,
    /// Envoyé (vrai) ou reçu (faux) ; absent pour une remarque.
    pub sent: Option<bool>,
    /// Texte, ou base64 si `binary`. Pour une trame : ses champs.
    pub text: String,
    pub binary: bool,
    /// Taille réelle, même si le texte est coupé.
    pub size: f64,
    /// Trame HTTP/2 : type et flux.
    pub frame: Option<String>,
    pub stream: Option<u32>,
}

#[cfg(not(target_os = "wasi"))]
impl Certificate {
    /// Lit un certificat DER ; `None` s'il est illisible.
    pub(crate) fn parse(der: &[u8]) -> Option<Self> {
        use sha2::{Digest, Sha256};
        use x509_parser::extensions::GeneralName;
        let (_, cert) = x509_parser::parse_x509_certificate(der).ok()?;
        let names = cert
            .subject_alternative_name()
            .ok()
            .flatten()
            .map(|san| &san.value.general_names)
            .into_iter()
            .flatten()
            .map(|name| match name {
                GeneralName::DNSName(name) => (*name).to_owned(),
                GeneralName::IPAddress(ip) => match <[u8; 4]>::try_from(*ip) {
                    Ok(v4) => std::net::Ipv4Addr::from(v4).to_string(),
                    Err(_) => <[u8; 16]>::try_from(*ip).map_or_else(
                        |_| name.to_string(),
                        |v6| std::net::Ipv6Addr::from(v6).to_string(),
                    ),
                },
                other => other.to_string(),
            })
            .collect();
        let ms = |time: x509_parser::time::ASN1Time| time.timestamp() as f64 * 1000.0;
        Some(Self {
            subject: cert.subject().to_string(),
            issuer: cert.issuer().to_string(),
            serial: cert.raw_serial_as_string(),
            not_before: ms(cert.validity().not_before),
            not_after: ms(cert.validity().not_after),
            names,
            sha256: Sha256::digest(der)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        })
    }
}

/// Note les échanges d'un envoi au fil de l'eau.
#[derive(Debug)]
pub(crate) struct Recorder {
    started: Instant,
    /// Valeurs à ne jamais montrer.
    secrets: Vec<String>,
    entries: Vec<InspectEntry>,
    bytes: usize,
    truncated: bool,
    /// Lu dans les remarques de libcurl.
    pub tls: TlsInfo,
}

impl Recorder {
    pub fn new(secrets: Vec<String>) -> Self {
        Self {
            started: Instant::now(),
            secrets: secrets.into_iter().filter(|s| !s.is_empty()).collect(),
            entries: Vec::new(),
            bytes: 0,
            truncated: false,
            tls: TlsInfo::default(),
        }
    }

    fn push(&mut self, entry: InspectEntry) {
        if self.entries.len() >= MAX_ENTRIES {
            self.truncated = true;
            return;
        }
        self.bytes += entry.text.len();
        self.entries.push(entry);
    }

    /// Octets d'un en-tête ou d'un body.
    pub fn bytes(&mut self, kind: InspectKind, sent: bool, data: &[u8]) {
        let room = MAX_ENTRY.min(MAX_BYTES.saturating_sub(self.bytes));
        let kept = &data[..data.len().min(room)];
        self.truncated |= kept.len() < data.len();
        let (text, binary) = match text_of(kept) {
            Some(text) => (self.hide(text), false),
            None => (base64::engine::general_purpose::STANDARD.encode(kept), true),
        };
        self.push(InspectEntry {
            at: self.started.elapsed().as_secs_f64() * 1000.0,
            kind,
            sent: Some(sent),
            text,
            binary,
            size: data.len() as f64,
            frame: None,
            stream: None,
        });
    }

    /// Remarque de libcurl : trame HTTP/2, négociation TLS ou simple information.
    pub fn info(&mut self, line: &str) {
        let line = line.trim_end();
        let at = self.started.elapsed().as_secs_f64() * 1000.0;
        if let Some((name, stream, sent, detail)) = frame(line) {
            self.push(InspectEntry {
                at,
                kind: InspectKind::Frame,
                sent: Some(sent),
                size: field(detail, "len").unwrap_or_default(),
                text: detail.to_owned(),
                binary: false,
                frame: Some(name.to_owned()),
                stream: Some(stream),
            });
            return;
        }
        // Le reste des traces du filtre HTTP/2 ne parle que de ses tampons, et les
        // lignes décalées répètent les certificats ([`TlsInfo::certificates`]).
        if line.is_empty() || line.starts_with("[HTTP/2") || line.starts_with("   ") {
            return;
        }
        if let Some(alpn) = line.strip_prefix("ALPN: server accepted ") {
            self.tls.alpn = Some(alpn.to_owned());
        }
        if let Some(chosen) = line.strip_prefix("SSL connection using ") {
            let mut parts = chosen.split(" / ").map(str::to_owned);
            self.tls.version = parts.next();
            self.tls.cipher = parts.next();
        }
        let text = self.hide(line.to_owned());
        self.push(InspectEntry {
            at,
            kind: InspectKind::Info,
            sent: None,
            size: 0.0,
            text,
            binary: false,
            frame: None,
            stream: None,
        });
    }

    fn hide(&self, mut text: String) -> String {
        for secret in &self.secrets {
            if text.contains(secret.as_str()) {
                text = text.replace(secret.as_str(), "***");
            }
        }
        // `Basic` se décode : le mot de passe y serait lisible.
        const BASIC: &str = "authorization: basic ";
        let lower = text.to_ascii_lowercase();
        let mut from = 0;
        let mut out = String::with_capacity(text.len());
        for (at, _) in lower.match_indices(BASIC) {
            let start = at + BASIC.len();
            let end = text[start..]
                .find(['\r', '\n'])
                .map_or(text.len(), |len| start + len);
            out.push_str(&text[from..start]);
            out.push_str("***");
            from = end;
        }
        out.push_str(&text[from..]);
        out
    }

    pub fn finish(self, connection: ConnectionInfo, tls: Option<TlsInfo>) -> Inspection {
        Inspection {
            connection,
            tls,
            entries: self.entries,
            truncated: self.truncated,
        }
    }
}

/// `[HTTP/2] [1] <- FRAME[HEADERS, len=5, eos=0]` → type, flux, sens, champs.
fn frame(line: &str) -> Option<(&str, u32, bool, &str)> {
    let (head, rest) = line.split_once(" FRAME[")?;
    let sent = head.ends_with("->");
    let stream = head.rsplit_once('[')?.1.split_once(']')?.0.parse().ok()?;
    let fields = rest.strip_suffix(']')?;
    let (name, detail) = fields.split_once(", ").unwrap_or((fields, ""));
    Some((name, stream, sent, detail))
}

fn field(detail: &str, name: &str) -> Option<f64> {
    detail
        .split(", ")
        .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))?
        .parse()
        .ok()
}

/// Texte UTF-8, un caractère coupé à un bord n'en faisant pas du binaire.
fn text_of(data: &[u8]) -> Option<String> {
    let skipped = data
        .iter()
        .take(3)
        .take_while(|byte| **byte & 0xC0 == 0x80)
        .count();
    let body = &data[skipped..];
    let end = match std::str::from_utf8(body) {
        Ok(_) => body.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => return None,
    };
    let text = std::str::from_utf8(&body[..end]).ok()?;
    let control = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{1b}');
    (!text.contains(control)).then(|| text.to_owned())
}

/// Inspections des derniers envois.
#[derive(Debug, Clone, Default)]
pub(crate) struct Inspections(Arc<Mutex<VecDeque<(ExecId, Inspection)>>>);

impl Inspections {
    pub fn insert(&self, id: ExecId, inspection: Inspection) {
        let mut kept = self.0.lock().expect("verrou");
        // Un envoi refait sous le même identifiant remplace le premier.
        kept.retain(|(other, _)| *other != id);
        kept.push_back((id, inspection));
        if kept.len() > MAX_KEPT {
            kept.pop_front();
        }
    }

    pub fn get(&self, id: ExecId) -> Option<Inspection> {
        let kept = self.0.lock().expect("verrou");
        kept.iter()
            .find(|(other, _)| *other == id)
            .map(|(_, inspection)| inspection.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_frame_traces() {
        assert_eq!(
            frame("[HTTP/2] [1] <- FRAME[HEADERS, len=5, hend=1, eos=0]"),
            Some(("HEADERS", 1, false, "len=5, hend=1, eos=0"))
        );
        assert_eq!(
            frame("[HTTP/2] [0] -> FRAME[SETTINGS, ack=1]"),
            Some(("SETTINGS", 0, true, "ack=1"))
        );
        assert_eq!(frame("[HTTP/2] [1] cf_recv(len=3)"), None);
    }

    #[test]
    fn hides_secrets_and_keeps_text_cut_in_a_character() {
        let mut recorder = Recorder::new(vec!["s3cret".into(), String::new()]);
        recorder.bytes(
            InspectKind::Headers,
            true,
            b"GET / HTTP/1.1\r\nX-Key: s3cret\r\nAuthorization: Basic dTpw\r\nA: b\r\n\r\n",
        );
        recorder.bytes(InspectKind::Data, false, &"été".as_bytes()[1..4]);
        recorder.bytes(InspectKind::Data, false, &[0, 159, 146, 150]);
        let entries = recorder.finish(ConnectionInfo::default(), None).entries;
        assert_eq!(
            entries[0].text,
            "GET / HTTP/1.1\r\nX-Key: ***\r\nAuthorization: Basic ***\r\nA: b\r\n\r\n"
        );
        assert_eq!((&*entries[1].text, entries[1].binary), ("t", false));
        assert!(entries[2].binary);
    }
}
