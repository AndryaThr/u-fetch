//! Pièces jointes : MTOM/XOP et SwA (`multipart/related`), envoi et lecture.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use uf_model::CoreError;

use crate::xml::{self, Child, Element, escape};

const XOP: &str = "http://www.w3.org/2004/08/xop/include";
const ROOT: &str = "envelope@ufetch";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Requête `multipart/related` : `Content-Type` et body. Avec `mtom`, un texte
/// `cid:<id>` de l'enveloppe devient la référence XOP de cette pièce.
pub fn write(
    envelope: &str,
    envelope_type: &str,
    attachments: &[Attachment],
    mtom: bool,
    boundary: &str,
) -> (String, Vec<u8>) {
    let mut text = envelope.to_owned();
    if mtom {
        for attachment in attachments {
            let id = escape(&attachment.id);
            text = text.replace(
                &format!(">cid:{id}<"),
                &format!("><xop:Include xmlns:xop=\"{XOP}\" href=\"cid:{id}\"/><"),
            );
        }
    }
    let kind = envelope_type.split(';').next().unwrap_or_default().trim();
    let (root_type, declared) = if mtom {
        (
            format!("application/xop+xml; charset=utf-8; type=\"{kind}\""),
            "application/xop+xml",
        )
    } else {
        (envelope_type.to_owned(), kind)
    };
    let mut body = Vec::new();
    let mut part = |id: &str, content_type: &str, encoding: &str, bytes: &[u8]| {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Type: {content_type}\r\nContent-Transfer-Encoding: {encoding}\r\nContent-ID: <{id}>\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    };
    part(ROOT, &root_type, "8bit", text.as_bytes());
    for attachment in attachments {
        part(
            &attachment.id,
            &attachment.content_type,
            "binary",
            &attachment.bytes,
        );
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    // SOAP 1.2 : l'action suit le type de l'enveloppe.
    let action = envelope_type
        .split(';')
        .map(str::trim)
        .find(|p| p.starts_with("action="))
        .map(|p| format!("; {p}"))
        .unwrap_or_default();
    let info = if mtom {
        format!("; start-info=\"{kind}\"")
    } else {
        String::new()
    };
    (
        format!(
            "multipart/related; type=\"{declared}\"; start=\"<{ROOT}>\"{info}; boundary=\"{boundary}\"{action}"
        ),
        body,
    )
}

/// Paramètre d'un header `Content-Type`.
fn parameter(content_type: &str, name: &str) -> Option<String> {
    content_type.split(';').skip(1).find_map(|item| {
        let (key, value) = item.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then(|| value.trim().trim_matches('"').to_owned())
    })
}

/// Parties d'une réponse `multipart/related`, l'enveloppe d'abord ; `None` si la
/// réponse n'en est pas une.
pub fn read(content_type: &str, body: &[u8]) -> Option<Vec<Attachment>> {
    if !content_type
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("multipart/related")
    {
        return None;
    }
    let boundary = format!("--{}", parameter(content_type, "boundary")?);
    let mut parts = Vec::new();
    let mut rest = &body[find(body, boundary.as_bytes())? + boundary.len()..];
    while !rest.starts_with(b"--") {
        let (head, content) = {
            let at = find(rest, b"\r\n\r\n")?;
            (&rest[..at], &rest[at + 4..])
        };
        let end = find(content, format!("\r\n{boundary}").as_bytes())?;
        let head = String::from_utf8_lossy(head);
        let header = |name: &str| {
            head.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.trim()
                    .eq_ignore_ascii_case(name)
                    .then(|| value.trim().to_owned())
            })
        };
        let encoded =
            header("Content-Transfer-Encoding").is_some_and(|e| e.eq_ignore_ascii_case("base64"));
        let bytes = &content[..end];
        parts.push(Attachment {
            id: header("Content-ID")
                .unwrap_or_default()
                .trim_matches(['<', '>'])
                .to_owned(),
            content_type: header("Content-Type").unwrap_or_default(),
            bytes: if encoded {
                let compact: Vec<u8> = bytes
                    .iter()
                    .copied()
                    .filter(|b| !b.is_ascii_whitespace())
                    .collect();
                STANDARD.decode(compact).ok()?
            } else {
                bytes.to_vec()
            },
        });
        rest = &content[end + 2 + boundary.len()..];
    }
    let start = parameter(content_type, "start").unwrap_or_default();
    let start = start.trim_matches(['<', '>']);
    if let Some(at) = parts
        .iter()
        .position(|p| !start.is_empty() && p.id == start)
    {
        let root = parts.remove(at);
        parts.insert(0, root);
    }
    (!parts.is_empty()).then_some(parts)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Enveloppe d'une réponse, références XOP remplacées par leur contenu en base64 ;
/// `None` si la réponse n'est pas `multipart/related`.
pub fn envelope(content_type: &str, body: &[u8]) -> Option<Result<String, CoreError>> {
    let parts = read(content_type, body)?;
    let (root, attachments) = parts.split_first()?;
    Some(inline(&xml::decode(&root.bytes), attachments))
}

fn inline(text: &str, attachments: &[Attachment]) -> Result<String, CoreError> {
    fn includes<'a>(element: &'a Element, out: &mut Vec<&'a Element>) {
        for child in &element.children {
            if let Child::Element(child) = child {
                if child.is(XOP, "Include") {
                    out.push(child);
                } else {
                    includes(child, out);
                }
            }
        }
    }
    let root = xml::parse(text)?;
    let mut found = Vec::new();
    includes(&root, &mut found);
    let mut out = text.to_owned();
    for include in found.into_iter().rev() {
        let id = include
            .attr("href")
            .and_then(|h| h.strip_prefix("cid:"))
            .unwrap_or_default()
            .replace("%40", "@");
        if let Some(attachment) = attachments.iter().find(|a| a.id == id) {
            out.replace_range(
                include.start.0..include.end,
                &STANDARD.encode(&attachment.bytes),
            );
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_xop_and_plain_attachments() {
        let envelope = "<e><photo>cid:p1</photo><note>cid:other</note></e>";
        let attachments = [Attachment {
            id: "p1".into(),
            content_type: "image/png".into(),
            bytes: vec![0, 13, 10, 45, 45, 255],
        }];
        let kind = "application/soap+xml; charset=utf-8; action=\"urn:a\"";
        let (content_type, body) = write(envelope, kind, &attachments, true, "B1");
        assert!(content_type.contains("start-info=\"application/soap+xml\""));
        assert!(content_type.ends_with("action=\"urn:a\""), "{content_type}");
        let text = super::envelope(&content_type, &body).unwrap().unwrap();
        assert_eq!(text, "<e><photo>AA0KLS3/</photo><note>cid:other</note></e>");
        let (content_type, body) = write(envelope, "text/xml", &attachments, false, "B1");
        let parts = read(&content_type, &body).unwrap();
        assert_eq!(parts[0].bytes, envelope.as_bytes());
        assert_eq!(parts[1], attachments[0]);
        assert_eq!(read("text/xml", b"<e/>"), None);
    }
}
