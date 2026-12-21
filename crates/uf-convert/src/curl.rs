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
    let mut out = text
        .replace("`\n", " ")
        .replace("`\r\n", " ")
        .replace("^\n", " ")
        .replace("^\r\n", " ");
    out = out.replace("\\\n", " ").replace("\\\r\n", " ");
    out.trim().to_owned()
}

fn tokenize(text: &str) -> Result<Vec<String>, CoreError> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for &ch in &chars {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            continue;
        }
        if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if quote.is_some() {
        return Err(invalid("guillemet non fermé"));
    }
    if !current.is_empty() {
        tokens.push(current);
    }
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
