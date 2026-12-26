//! Adresses d'une feuille de style : `url(…)` et `@import`.

use url::Url;

use super::{ResourceKind, resolve};

/// Réécrit `text`. `find` reçoit chaque adresse et rend son contenu : `data:` pour une
/// image ou une police, texte pour une feuille importée. Sans contenu, une adresse reste
/// telle quelle et un `@import` est retiré.
pub fn rewrite(
    text: &str,
    base: &Url,
    find: &mut dyn FnMut(Url, ResourceKind) -> Option<String>,
) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut at = 0;
    // Bloc `@font-face` en cours : ses adresses sont des polices.
    let mut font = false;
    while at < bytes.len() {
        match bytes[at] {
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                at = text[at + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |end| at + end + 4);
            }
            b'"' | b'\'' => at = string(text, at).1,
            b'\\' => at += 2,
            b'}' => {
                font = false;
                at += 1;
            }
            b'@' if starts(text, at, "@font-face") => {
                font = true;
                at += "@font-face".len();
            }
            b'@' if starts(text, at, "@import") => {
                let end = statement(text, at);
                out.push_str(&text[copied..at]);
                if let Some(sheet) = import(&text[at + "@import".len()..end], base, find) {
                    out.push_str(&sheet);
                }
                at = (end + 1).min(bytes.len());
                copied = at;
            }
            b'u' | b'U' if starts(text, at, "url(") && !in_word(bytes, at) => {
                let (address, end) = address(text, at + 4);
                let kind = if font {
                    ResourceKind::Font
                } else {
                    ResourceKind::Image
                };
                if let Some(data) = resource(&address, base).and_then(|url| find(url, kind)) {
                    out.push_str(&text[copied..at]);
                    out.push_str("url(\"");
                    out.push_str(&data);
                    out.push_str("\")");
                    copied = end;
                }
                at = end;
            }
            _ => at += 1,
        }
    }
    // Un échappement peut finir au milieu d'un caractère.
    out.push_str(text.get(copied..).unwrap_or_default());
    out
}

/// Adresse à demander ; ni `data:`, ni simple fragment (`#masque`).
fn resource(address: &str, base: &Url) -> Option<Url> {
    if address.is_empty() || address.starts_with('#') {
        return None;
    }
    resolve(base, address)
}

fn starts(text: &str, at: usize, word: &str) -> bool {
    text.as_bytes()
        .get(at..at + word.len())
        .is_some_and(|part| part.eq_ignore_ascii_case(word.as_bytes()))
}

fn in_word(bytes: &[u8], at: usize) -> bool {
    at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || b"-_".contains(&bytes[at - 1]))
}

/// Texte entre guillemets qui commence à `at`, et la position d'après.
fn string(text: &str, at: usize) -> (String, usize) {
    let quote = text.as_bytes()[at] as char;
    let mut out = String::new();
    let mut chars = text[at + 1..].char_indices();
    while let Some((offset, c)) = chars.next() {
        if c == quote {
            return (out, at + 1 + offset + 1);
        }
        if c == '\\' {
            escape(&mut chars, &mut out);
        } else {
            out.push(c);
        }
    }
    (out, text.len())
}

/// Suite d'une barre inverse : code hexadécimal, fin de ligne, ou caractère tel quel.
fn escape(chars: &mut std::str::CharIndices<'_>, out: &mut String) {
    let rest = chars.as_str();
    let digits = rest
        .bytes()
        .take(6)
        .take_while(u8::is_ascii_hexdigit)
        .count();
    if digits == 0 {
        if let Some((_, c)) = chars.next()
            && c != '\n'
        {
            out.push(c);
        }
        return;
    }
    let code = u32::from_str_radix(&rest[..digits], 16).unwrap_or(0xfffd);
    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
    for _ in 0..digits {
        chars.next();
    }
    if chars.as_str().starts_with([' ', '\n', '\t']) {
        chars.next();
    }
}

/// Contenu d'un `url(` dont la parenthèse vient de s'ouvrir, et la position d'après.
fn address(text: &str, at: usize) -> (String, usize) {
    let start = at + (text[at..].len() - text[at..].trim_start().len());
    if text[start..].starts_with(['"', '\'']) {
        let (address, end) = string(text, start);
        let close = text[end..].find(')').map_or(text.len(), |i| end + i + 1);
        return (address, close);
    }
    let mut out = String::new();
    let mut chars = text[start..].char_indices();
    while let Some((offset, c)) = chars.next() {
        match c {
            ')' => return (out.trim_end().to_owned(), start + offset + 1),
            '\\' => escape(&mut chars, &mut out),
            _ => out.push(c),
        }
    }
    (out, text.len())
}

/// Fin (`;`) d'une règle sans bloc qui commence à `at`.
fn statement(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    while at < bytes.len() {
        match bytes[at] {
            b';' => return at,
            b'"' | b'\'' => at = string(text, at).1,
            b'(' if starts(text, at.saturating_sub(3), "url(") => at = address(text, at + 1).1,
            _ => at += 1,
        }
    }
    text.len()
}

/// Feuille importée, écrite sur place dans ses conditions (`layer`, `supports`, médias).
fn import(
    rule: &str,
    base: &Url,
    find: &mut dyn FnMut(Url, ResourceKind) -> Option<String>,
) -> Option<String> {
    let start = rule.len() - rule.trim_start().len();
    let (target, end) = if rule[start..].starts_with(['"', '\'']) {
        string(rule, start)
    } else if starts(rule, start, "url(") {
        address(rule, start + 4)
    } else {
        return None;
    };
    let mut sheet = find(resource(&target, base)?, ResourceKind::Style)?;
    let mut rest = rule[end..].trim();
    let mut around = Vec::new();
    for word in ["layer", "supports"] {
        if !starts(rest, 0, word) {
            continue;
        }
        let after = &rest[word.len()..];
        let (inside, next) = parenthesis(after);
        if word == "layer" {
            around.push(format!("@layer {}", inside.unwrap_or_default()));
        } else if let Some(condition) = inside {
            around.push(format!("@supports ({condition})"));
        }
        rest = after[next..].trim();
    }
    if !rest.is_empty() {
        around.push(format!("@media {rest}"));
    }
    for condition in around.iter().rev() {
        sheet = format!("{condition}{{{sheet}\n}}");
    }
    Some(format!("{sheet}\n"))
}

/// Contenu d'une parenthèse qui ouvre `text`, et la position d'après.
fn parenthesis(text: &str) -> (Option<&str>, usize) {
    if !text.starts_with('(') {
        return (None, 0);
    }
    let mut depth = 0;
    for (index, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return (Some(&text[1..index]), index + 1);
                }
            }
            _ => {}
        }
    }
    (None, text.len())
}
