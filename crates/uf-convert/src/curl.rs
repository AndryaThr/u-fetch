//! Import d'une commande cURL (plan 22, premier format).

use uf_model::CoreError;
use uf_model::collection::{Body, BodyType, FieldType, FormField, Request};
use uf_model::node::Map;

use crate::ir::{Format, Ids, Import, ImportItem, Input, body_type_for, kv, request, text_body};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CurlImport {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<CurlBody>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CurlBody {
    Text(String),
    Form(Vec<CurlForm>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurlForm {
    pub name: String,
    pub value: String,
    pub file: bool,
}

fn invalid(message: impl Into<String>) -> CoreError {
    crate::ir::invalid("cURL", message)
}

/// Détection grossière : la commande commence par `curl`.
pub fn detect(text: &str) -> bool {
    let trimmed = text.trim_start();
    trimmed.starts_with("curl ") || trimmed.starts_with("curl.exe ")
}

fn normalize(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    // « Copier comme cURL (cmd) » : `^` protège le caractère qui suit, guillemets compris.
    let text = if text.contains("^\"") {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '^' => match chars.next() {
                    Some('\n') => out.push(' '),
                    Some(kept) => out.push(kept),
                    None => {}
                },
                ch => out.push(ch),
            }
        }
        out
    } else {
        text.replace("^\n", " ")
    };
    text.replace("`\n", " ")
        .replace("\\\n", " ")
        .trim()
        .to_owned()
}

/// Suite d'une chaîne `$'…'` de bash, jusqu'à l'apostrophe fermante : c'est ainsi que
/// les navigateurs écrivent un texte qui contient `'`, `!` ou un retour à la ligne.
fn ansi_c(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    let mut out = Vec::new();
    let push = |out: &mut Vec<u8>, ch: char| out.extend(ch.encode_utf8(&mut [0; 4]).bytes());
    let mut high = None;
    loop {
        let ch = chars.next()?;
        if ch == '\'' {
            return Some(String::from_utf8_lossy(&out).into_owned());
        }
        if ch != '\\' {
            push(&mut out, ch);
            continue;
        }
        let kind = chars.next()?;
        let (radix, most) = match kind {
            'x' => (16, 2),
            'u' => (16, 4),
            'U' => (16, 8),
            '0'..='7' => (8, 3),
            other => {
                push(
                    &mut out,
                    match other {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        'a' => '\u{7}',
                        'b' => '\u{8}',
                        'e' | 'E' => '\u{1b}',
                        'f' => '\u{c}',
                        'v' => '\u{b}',
                        other => other,
                    },
                );
                continue;
            }
        };
        let mut code = kind.to_digit(8).unwrap_or(0);
        for _ in usize::from(radix == 8)..most {
            let Some(digit) = chars.peek().and_then(|c| c.to_digit(radix)) else {
                break;
            };
            code = code * radix + digit;
            chars.next();
        }
        match (kind, high.take(), code) {
            // Un octet, morceau possible d'un caractère UTF-8.
            ('x' | '0'..='7', _, code) => out.push(code as u8),
            (_, _, 0xD800..=0xDBFF) => high = Some(code),
            (_, Some(high), 0xDC00..=0xDFFF) => {
                let code = 0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00);
                push(&mut out, char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            (_, _, code) => push(&mut out, char::from_u32(code).unwrap_or('\u{fffd}')),
        }
    }
}

/// Mots de la commande, selon les règles de citation d'un shell POSIX.
fn tokenize(text: &str) -> Result<Vec<String>, CoreError> {
    let unclosed = || invalid("guillemet non fermé");
    let mut chars = text.chars().peekable();
    let mut tokens = Vec::new();
    // `None` entre deux mots : `''` est un mot vide, pas une absence.
    let mut current: Option<String> = None;
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            tokens.extend(current.take());
            continue;
        }
        let word = current.get_or_insert_default();
        match ch {
            '\\' => word.extend(chars.next()),
            '\'' => loop {
                match chars.next().ok_or_else(unclosed)? {
                    '\'' => break,
                    ch => word.push(ch),
                }
            },
            '$' if chars.next_if_eq(&'\'').is_some() => {
                word.push_str(&ansi_c(&mut chars).ok_or_else(unclosed)?);
            }
            '"' => loop {
                match chars.next().ok_or_else(unclosed)? {
                    '"' => break,
                    '\\' => match chars.next().ok_or_else(unclosed)? {
                        kept @ ('"' | '\\' | '$' | '`') => word.push(kept),
                        // Entre guillemets, `\` ne protège rien d'autre.
                        other => word.extend(['\\', other]),
                    },
                    ch => word.push(ch),
                }
            },
            ch => word.push(ch),
        }
    }
    tokens.extend(current);
    Ok(tokens)
}

/// Analyse une commande cURL (shell POSIX, `cmd` `^`, PowerShell `` ` ``).
pub fn parse(text: &str) -> Result<CurlImport, CoreError> {
    let normalized = normalize(text);
    let tokens = tokenize(&normalized)?;
    if tokens.is_empty() || !tokens[0].starts_with("curl") {
        return Err(invalid("la commande ne commence pas par curl"));
    }
    let mut import = CurlImport {
        method: String::new(),
        ..CurlImport::default()
    };
    let mut data: Option<String> = None;
    let mut form: Vec<CurlForm> = Vec::new();
    let mut index = 1;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        let next = |index: &mut usize| -> Result<String, CoreError> {
            *index += 1;
            tokens
                .get(*index)
                .cloned()
                .ok_or_else(|| invalid(format!("valeur manquante pour {token}")))
        };
        match token {
            "-X" | "--request" => import.method = next(&mut index)?,
            "-H" | "--header" => {
                let header = next(&mut index)?;
                if let Some((name, value)) = header.split_once(':') {
                    import
                        .headers
                        .push((name.trim().to_owned(), value.trim().to_owned()));
                } else {
                    return Err(invalid(format!("en-tête sans deux-points : {header}")));
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" => data = Some(next(&mut index)?),
            "-F" | "--form" => {
                let field = next(&mut index)?;
                if let Some((name, value)) = field.split_once('=') {
                    if let Some(file) = value.strip_prefix('@') {
                        form.push(CurlForm {
                            name: name.to_owned(),
                            value: file.to_owned(),
                            file: true,
                        });
                    } else {
                        form.push(CurlForm {
                            name: name.to_owned(),
                            value: value.to_owned(),
                            file: false,
                        });
                    }
                }
            }
            "--url" => import.url = next(&mut index)?,
            "-I" | "--head" => import.method = "HEAD".to_owned(),
            "-G" | "--get" => import.method = "GET".to_owned(),
            "--compressed" | "-k" | "--insecure" | "-s" | "--silent" | "-L" | "--location" => {}
            other if other.starts_with('-') => {}
            other if import.url.is_empty() => import.url = other.to_owned(),
            _ => {}
        }
        index += 1;
    }
    if import.url.is_empty() {
        return Err(invalid("URL absente"));
    }
    if import.method.is_empty() {
        import.method = if data.is_some() || !form.is_empty() {
            "POST"
        } else {
            "GET"
        }
        .to_owned();
    }
    if data.is_some() && !form.is_empty() {
        return Err(invalid("corps data et form simultanés"));
    }
    import.body = match (data, form.is_empty()) {
        (Some(text), true) => Some(CurlBody::Text(text)),
        (None, false) => Some(CurlBody::Form(form)),
        _ => None,
    };
    Ok(import)
}

/// Requête du modèle (sans nom ni ordre) d'après une commande analysée.
pub fn to_request(parsed: &CurlImport, id: String) -> Request {
    let name = parsed
        .url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .find(|s| !s.is_empty() && !s.contains(':'))
        .unwrap_or("request")
        .to_owned();
    let mut out = request(id, name, &parsed.method.to_uppercase(), parsed.url.clone());
    out.headers = parsed
        .headers
        .iter()
        .map(|(name, value)| kv(name.clone(), value.clone()))
        .collect();
    let content_type = parsed
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.as_str());
    out.body = parsed.body.as_ref().map(|body| match body {
        CurlBody::Text(text) => match content_type {
            Some(ct) if ct.contains("x-www-form-urlencoded") => Body {
                kind: BodyType::Urlencoded,
                content: None,
                src: None,
                fields: text
                    .split('&')
                    .filter(|p| !p.is_empty())
                    .map(|pair| {
                        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                        FormField {
                            name: name.to_owned(),
                            kind: None,
                            value: Some(value.to_owned()),
                            src: None,
                            content_type: None,
                            enabled: true,
                            extra: Map::new(),
                        }
                    })
                    .collect(),
                extra: Map::new(),
            },
            Some(ct) => text_body(body_type_for(ct), text.clone()),
            None if text.trim_start().starts_with(['{', '[']) => {
                text_body(BodyType::Json, text.clone())
            }
            None => text_body(BodyType::Text, text.clone()),
        },
        CurlBody::Form(fields) => Body {
            kind: BodyType::Form,
            content: None,
            src: None,
            fields: fields
                .iter()
                .map(|f| FormField {
                    name: f.name.clone(),
                    kind: Some(if f.file {
                        FieldType::File
                    } else {
                        FieldType::Text
                    }),
                    value: (!f.file).then(|| f.value.clone()),
                    src: f.file.then(|| f.value.clone()),
                    content_type: None,
                    enabled: true,
                    extra: Map::new(),
                })
                .collect(),
            extra: Map::new(),
        },
    });
    out
}

/// Import d'une commande : une requête à la racine.
pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let parsed = parse(&input.text())?;
    let request = to_request(&parsed, ids());
    let mut out = Import::new(Format::Curl, request.name.clone(), ids());
    out.report.imported = 1;
    out.items.push(ImportItem::Request {
        request,
        examples: Vec::new(),
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_and_parses_a_quoted_post() {
        let source = "curl 'https://example.test/users?x=1' -X POST -H 'Content-Type: application/json' -H \"X-Test: it's ok\" --data-raw '{\"name\":\"é\"}'";
        assert!(detect(source));
        let parsed = parse(source).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.url, "https://example.test/users?x=1");
        assert_eq!(
            parsed.headers[0],
            ("Content-Type".into(), "application/json".into())
        );
        assert_eq!(parsed.headers[1].1, "it's ok");
        assert_eq!(parsed.body, Some(CurlBody::Text("{\"name\":\"é\"}".into())));
    }

    /// Ce que copient les navigateurs : bash (`$'…'`), puis `cmd` (`^`).
    #[test]
    fn reads_the_quoting_of_browsers() {
        let body = |source: &str| match parse(source).unwrap().body {
            Some(CurlBody::Text(text)) => text,
            other => panic!("{other:?}"),
        };
        let bash = r#"curl 'https://a.test/' -H $'cookie: a=\'b\'' --data-raw $'{"t":"it\'s \u0021 \\n \xc3\xa9 \ud83d\ude00"}'"#;
        assert_eq!(body(bash), r#"{"t":"it's ! \n é 😀"}"#);
        assert_eq!(parse(bash).unwrap().headers[0].1, "a='b'");
        let cmd = "curl ^\"https://a.test/?a=1^&b=2^\" ^\r\n  -H ^\"accept: */*^\" ^\r\n  --data-raw ^\"^{^\\^\"a^\\^\":^\\^\"50^%^\\^\"^}^\"";
        assert_eq!(body(cmd), r#"{"a":"50%"}"#);
        assert_eq!(parse(cmd).unwrap().url, "https://a.test/?a=1&b=2");
        // Un mot vide compte : sans lui, `-H` serait pris pour le corps.
        let empty = parse("curl https://a.test/ --data-raw '' -H 'x: 1'").unwrap();
        assert_eq!((empty.method.as_str(), empty.headers.len()), ("POST", 1));
        assert_eq!(body(r#"curl https://a.test/ -d "a\nb\"c""#), "a\\nb\"c");
        assert!(parse("curl $'abc").is_err());
    }

    #[test]
    fn supports_windows_and_powershell_continuations_and_forms() {
        let source =
            "^\ncurl.exe http://example.test/upload\r\n^\n  -F 'file=@a.txt' ^\n  -H 'Accept: */*'";
        let parsed = parse(source).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(
            parsed.body,
            Some(CurlBody::Form(vec![CurlForm {
                name: "file".into(),
                value: "a.txt".into(),
                file: true
            }]))
        );
        assert!(detect("curl --version"));
        let request = to_request(&parsed, "x".into());
        assert_eq!(request.name, "upload");
        assert_eq!(
            request.body.unwrap().fields[0].src.as_deref(),
            Some("a.txt")
        );
        assert!(parse("wget http://example.test").is_err());
    }
}
