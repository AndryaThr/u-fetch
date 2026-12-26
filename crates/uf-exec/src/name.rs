//! Nom de fichier proposé pour enregistrer une réponse.

use crate::http::Header;

/// Longueur maximale du nom, en caractères (255 octets sur la plupart des disques).
const MAX: usize = 120;

fn find<'a>(headers: &'a [Header], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .rev()
        .find(|header| header.name.eq_ignore_ascii_case(name))
        .map(|header| header.value.as_str())
}

/// Paramètres d'un en-tête, valeurs entre guillemets comprises.
fn parameters(value: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = value.split_once(';').map_or("", |(_, rest)| rest);
    while let Some((name, after)) = rest.split_once('=') {
        let name = name.trim_matches([' ', ';', '\t']).to_ascii_lowercase();
        let after = after.trim_start();
        let mut text = String::new();
        let mut chars = after.char_indices();
        if after.starts_with('"') {
            chars.next();
            while let Some((_, c)) = chars.next() {
                match c {
                    '"' => break,
                    // Les vieux serveurs laissent les `\` d'un chemin Windows : seul
                    // un guillemet ou un `\` est échappé.
                    '\\' => match chars.clone().next() {
                        Some((_, next @ ('"' | '\\'))) => {
                            chars.next();
                            text.push(next);
                        }
                        _ => text.push(c),
                    },
                    c => text.push(c),
                }
            }
            rest = chars.as_str();
            rest = rest.split_once(';').map_or("", |(_, rest)| rest);
        } else {
            let (value, next) = after.split_once(';').unwrap_or((after, ""));
            value.trim().clone_into(&mut text);
            rest = next;
        }
        out.push((name, text));
    }
    out
}

fn percent(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        let mut ahead = bytes.clone();
        let hex = |b: Option<u8>| b.and_then(|b| (b as char).to_digit(16));
        if byte == b'%'
            && let (Some(high), Some(low)) = (hex(ahead.next()), hex(ahead.next()))
        {
            out.push((high * 16 + low) as u8);
            bytes = ahead;
        } else {
            out.push(byte);
        }
    }
    out
}

/// `filename*` (RFC 8187), puis `filename`.
fn disposition(value: &str) -> Option<String> {
    let parameters = parameters(value);
    let of = |name: &str| {
        parameters
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    };
    let extended = of("filename*").and_then(|value| {
        let mut parts = value.splitn(3, '\'');
        let charset = parts.next()?.to_ascii_lowercase();
        let bytes = percent(parts.nth(1)?);
        if charset == "iso-8859-1" {
            Some(bytes.into_iter().map(char::from).collect())
        } else {
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
    });
    extended
        .as_deref()
        .and_then(clean)
        .or_else(|| of("filename").and_then(clean))
}

/// Nom sans chemin ni caractère interdit ; `None` s'il n'en reste rien.
fn clean(name: &str) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut out: String = last
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
                // Marques de sens d'écriture : elles déguisent une extension.
                && !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    out = out.trim().trim_end_matches(['.', ' ']).to_owned();
    if out.chars().count() > MAX {
        let extension = out
            .rsplit_once('.')
            .map(|(_, extension)| format!(".{extension}"))
            .filter(|extension| extension.chars().count() <= 10)
            .unwrap_or_default();
        let kept = MAX - extension.chars().count();
        out = out.chars().take(kept).collect::<String>() + &extension;
    }
    // Noms de périphériques de Windows.
    let stem = out
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit());
    if device {
        out.insert(0, '_');
    }
    (!out.trim_matches('.').is_empty()).then_some(out)
}

fn extension(kind: &str) -> &'static str {
    let kind = kind.split(';').next().unwrap_or_default().trim();
    match kind.to_ascii_lowercase().as_str() {
        "" | "application/octet-stream" => "bin",
        "text/html" | "application/xhtml+xml" => "html",
        "text/css" => "css",
        "text/csv" => "csv",
        "text/markdown" => "md",
        "text/javascript" | "application/javascript" => "js",
        "text/event-stream" | "text/plain" => "txt",
        "application/x-ndjson" | "application/ndjson" | "application/jsonl" => "ndjson",
        "application/yaml" | "text/yaml" | "application/x-yaml" => "yaml",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "application/gzip" => "gz",
        "application/wasm" => "wasm",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/avif" => "avif",
        "image/svg+xml" => "svg",
        "image/x-icon" | "image/vnd.microsoft.icon" => "ico",
        "audio/mpeg" => "mp3",
        "video/mp4" => "mp4",
        kind if kind.ends_with("/json") || kind.ends_with("+json") => "json",
        kind if kind.ends_with("/xml") || kind.ends_with("+xml") => "xml",
        kind if kind.starts_with("text/") => "txt",
        _ => "bin",
    }
}

/// Nom proposé : `Content-Disposition`, sinon la fin de l'URL si elle a une
/// extension, sinon `response` avec l'extension du type.
pub fn file_name(headers: &[Header], url: &str) -> String {
    find(headers, "content-disposition")
        .and_then(disposition)
        .or_else(|| {
            let url = url::Url::parse(url).ok()?;
            let last = url.path_segments()?.next_back()?;
            let name = clean(&String::from_utf8_lossy(&percent(last)))?;
            let (stem, extension) = name.rsplit_once('.')?;
            (!stem.is_empty()
                && (1..=8).contains(&extension.len())
                && extension.bytes().all(|b| b.is_ascii_alphanumeric()))
            .then_some(name)
        })
        .unwrap_or_else(|| {
            let kind = find(headers, "content-type").unwrap_or_default();
            format!("response.{}", extension(kind))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(disposition: &str) -> String {
        file_name(
            &[Header::new("Content-Disposition", disposition)],
            "https://h/files/last.bin",
        )
    }

    #[test]
    fn reads_the_disposition() {
        for (value, name) in [
            ("attachment; filename=report.pdf", "report.pdf"),
            ("attachment; filename=\"a; b.txt\"; size=3", "a; b.txt"),
            ("attachment; filename=\"a \\\"b\\\".txt\"", "a b.txt"),
            (
                "attachment; filename=\"plain.txt\"; filename*=UTF-8''%C3%A9t%C3%A9.txt",
                "été.txt",
            ),
            ("attachment; filename*=iso-8859-1'fr'%E9t%E9.txt", "été.txt"),
            ("attachment; filename=\"../../etc/passwd\"", "passwd"),
            (
                "attachment; filename=\"C:\\Users\\x\\evil.exe\"",
                "evil.exe",
            ),
            ("attachment; filename=\"..\"", "last.bin"),
            ("attachment; filename=\"a<b>:c?.txt. \"", "abc.txt"),
            ("attachment; filename=\"nul.txt\"", "_nul.txt"),
            ("attachment; filename=\"a\u{202e}txt.exe\"", "atxt.exe"),
            ("attachment", "last.bin"),
            ("attachment; filename=", "last.bin"),
        ] {
            assert_eq!(named(value), name, "{value}");
        }
        let long = named(&format!("attachment; filename={}.tar", "é".repeat(400)));
        assert!(long.chars().count() == MAX && long.ends_with(".tar"));
    }

    #[test]
    fn falls_back_on_the_url_then_on_the_type() {
        let of = |kind: &str, url: &str| file_name(&[Header::new("Content-Type", kind)], url);
        assert_eq!(of("image/png", "https://h/a%20b.png?x=1"), "a b.png");
        assert_eq!(
            of("application/json", "https://h/users/42"),
            "response.json"
        );
        assert_eq!(
            of("application/problem+json", "https://h/"),
            "response.json"
        );
        assert_eq!(of("application/zip", "https://h/v1.2/"), "response.zip");
        assert_eq!(of("", "pas une url"), "response.bin");
        assert_eq!(of("text/plain", "https://h/%2e%2e%2fx"), "response.txt");
    }
}
