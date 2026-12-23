//! Fichiers `.http` / `.rest` (JetBrains, REST Client de VS Code, plan 35) et
//! leurs environnements `http-client.env.json` / `http-client.private.env.json`.
//! Le format est plat : à l'export, dossiers, auth et en-têtes hérités sont
//! résolus dans chaque requête.

use std::collections::BTreeMap;

use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    ApiKeyIn, AuthConfig, Body, BodyType, Environment, FieldType, Folder, FormField, KeyValue,
    Request, Scripts, Variable,
};
use uf_model::node::Map;
use uf_model::settings::RequestDefaults;

use crate::common::{
    Export, encode, fields_body, file_body, full_url, graphql_request, header, inline_path_params,
    kept, lost, mime_of, model_json, note_request_losses, query_params, replace_tags, scalar_text,
    settings, soap_to_request, text_of,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, Report, body_type_for, get_ext, invalid, kv,
    put_ext, request, text_body,
};
use crate::live;
use crate::scripts::{Dialect, convert_scripts};

const FORMAT: &str = "http-file";
const ENV_FILE: &str = "http-client.env.json";
const PRIVATE_ENV_FILE: &str = "http-client.private.env.json";
const BOUNDARY: &str = "WebAppBoundary";

pub fn detect(name: &str, text: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".http") || name.ends_with(".rest") || is_env(&name) || text.starts_with("###")
}

fn is_env(name: &str) -> bool {
    name.ends_with(ENV_FILE) || name.ends_with(PRIVATE_ENV_FILE)
}

/// Variables dynamiques de JetBrains → celles d'u-fetch.
fn from_theirs(text: &str) -> String {
    replace_tags(text, "{{", "}}", &|tag| {
        let name = tag.trim();
        let new = match name {
            "$uuid" | "$random.uuid" => "$guid".to_owned(),
            "$random.email" => "$randomEmail".to_owned(),
            "$random.integer()" => "$randomInt".to_owned(),
            _ => {
                let args = name
                    .strip_prefix("$random.integer(")
                    .and_then(|r| r.strip_suffix(')'))?;
                let (from, to) = args.split_once(',')?;
                let from: i64 = from.trim().parse().ok()?;
                let to: i64 = to.trim().parse().ok()?;
                format!("$randomInt {from} {to}")
            }
        };
        Some(format!("{{{{{new}}}}}"))
    })
}

fn to_theirs(text: &str) -> String {
    replace_tags(text, "{{", "}}", &|tag| {
        matches!(tag.trim(), "$guid" | "$randomUUID").then(|| "{{$uuid}}".to_owned())
    })
}

// ---------------------------------------------------------------- lecture

fn comment(line: &str) -> Option<&str> {
    let line = line.trim_start();
    line.strip_prefix('#').or_else(|| line.strip_prefix("//"))
}

/// Lignes d'un bloc, lues une à une.
struct Lines<'a> {
    lines: Vec<&'a str>,
    at: usize,
}

impl<'a> Lines<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.lines.get(self.at).copied()
    }

    /// Script `{% … %}` ouvert sur la ligne courante, après `sigil`.
    fn script(&mut self, sigil: char) -> Option<String> {
        let first = self
            .peek()?
            .trim_start()
            .strip_prefix(sigil)?
            .trim_start()
            .strip_prefix("{%")?;
        self.at += 1;
        let mut code = vec![first];
        if !first.contains("%}") {
            while let Some(line) = self.peek() {
                self.at += 1;
                code.push(line);
                if line.contains("%}") {
                    break;
                }
            }
        }
        let code = code.join("\n");
        let code = code.split("%}").next().unwrap_or("");
        let lines: Vec<&str> = code.lines().collect();
        let start = lines.iter().position(|l| !l.trim().is_empty());
        let end = lines.iter().rposition(|l| !l.trim().is_empty());
        Some(match (start, end) {
            (Some(start), Some(end)) if start == end => lines[start].trim().to_owned(),
            (Some(start), Some(end)) => lines[start..=end].join("\n").trim_end().to_owned(),
            _ => String::new(),
        })
    }

    /// Script rangé dans un fichier : `< pre.js`, `> post.js`.
    fn script_file(&mut self, sigil: char) -> Option<&'a str> {
        let path = self.peek()?.trim().strip_prefix(sigil)?;
        let path = path.starts_with(' ').then(|| path.trim())?;
        (path.ends_with(".js") || path.ends_with(".mjs")).then(|| {
            self.at += 1;
            path
        })
    }
}

/// Requête en cours de lecture, avant sa forme définitive.
#[derive(Default)]
struct Draft {
    title: String,
    id: Option<String>,
    docs: Vec<String>,
    settings: BTreeMap<&'static str, String>,
    pre: Vec<String>,
    post: Vec<String>,
    /// Ce que le modèle ne dit pas : directives, scripts externes, sortie.
    ext: JsonMap<String, Value>,
}

impl Draft {
    fn keep(&mut self, key: &str, value: &str) {
        if let Value::Array(items) = self.ext.entry(key).or_insert_with(|| json!([])) {
            items.push(json!(value));
        }
    }

    fn directive(&mut self, text: &str) -> bool {
        let (name, value) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let value = value.trim();
        match name {
            "name" if !value.is_empty() => self.id = Some(value.to_owned()),
            "no-redirect" => {
                self.settings.insert("followRedirects", "false".into());
            }
            "no-cookie-jar" => {
                self.settings.insert("cookieJar", "false".into());
            }
            "no-auto-encoding" => {
                self.settings.insert("encodeUrl", "false".into());
            }
            "timeout" | "connection-timeout" => {
                let Some(ms) = duration_ms(value) else {
                    return false;
                };
                let key = if name == "timeout" {
                    "timeoutMs"
                } else {
                    "connectTimeoutMs"
                };
                self.settings.insert(key, ms.to_string());
            }
            "no-log" | "use-os-credentials" | "note" | "prompt" => self.keep("directives", text),
            _ => return false,
        }
        true
    }
}

/// `10`, `10 s`, `500 ms`, `2 m`.
fn duration_ms(text: &str) -> Option<u64> {
    let digits = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let value: u64 = text[..digits].parse().ok()?;
    let unit = match text[digits..].trim() {
        "" | "s" => 1_000,
        "ms" => 1,
        "m" => 60_000,
        _ => return None,
    };
    value.checked_mul(unit)
}

fn variable(line: &str) -> Option<KeyValue> {
    let (name, value) = line.trim().strip_prefix('@')?.split_once('=')?;
    let name = name.trim();
    (!name.is_empty() && !name.contains(char::is_whitespace))
        .then(|| kv(name, from_theirs(value.trim())))
}

/// Nom d'en-tête plausible : dit si une ligne commentée est un en-tête désactivé.
fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.{}$".contains(c))
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"')
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .filter(|h| bytes[at] == b'%' && h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(if bytes[at] == b'+' { b' ' } else { bytes[at] });
                at += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

fn field(name: &str, value: Option<String>) -> FormField {
    FormField {
        name: name.to_owned(),
        kind: None,
        value,
        src: None,
        content_type: None,
        enabled: true,
        extra: Map::new(),
    }
}

fn multipart(text: &str, boundary: &str) -> Vec<FormField> {
    let open = format!("--{boundary}");
    let close = format!("--{boundary}--");
    let mut parts: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.trim_end() == close {
            break;
        }
        if line.trim_end() == open {
            parts.push(Vec::new());
        } else if let Some(part) = parts.last_mut() {
            part.push(line);
        }
    }
    parts
        .into_iter()
        .map(|part| {
            let blank = part.iter().position(|l| l.trim().is_empty());
            let (head, content) = match blank {
                Some(at) => (&part[..at], part[at + 1..].join("\n")),
                None => (&part[..], String::new()),
            };
            let mut out = field("", None);
            out.kind = Some(FieldType::Text);
            for line in head {
                let Some((name, value)) = line.split_once(':') else {
                    continue;
                };
                if name.trim().eq_ignore_ascii_case("content-type") {
                    out.content_type = Some(value.trim().to_owned());
                } else if name.trim().eq_ignore_ascii_case("content-disposition") {
                    for piece in value.split(';') {
                        if let Some(name) = piece.trim().strip_prefix("name=") {
                            out.name = unquote(name).to_owned();
                        }
                    }
                }
            }
            match content.trim().strip_prefix("< ") {
                Some(path) if !path.contains('\n') => {
                    out.kind = Some(FieldType::File);
                    out.src = Some(path.trim().to_owned());
                }
                _ => out.value = Some(content),
            }
            out
        })
        .collect()
}

fn body(text: &str, headers: &[KeyValue]) -> Option<Body> {
    if text.is_empty() {
        return None;
    }
    if !text.contains('\n')
        && let Some(path) = text.strip_prefix("< ")
    {
        return Some(file_body(Some(path.trim().to_owned())));
    }
    let mime = header(headers, "content-type").unwrap_or("");
    let lower = mime.to_ascii_lowercase();
    if lower.starts_with("application/x-www-form-urlencoded") {
        let fields = text
            .split('&')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|pair| match pair.split_once('=') {
                Some((name, value)) => field(&decode(name.trim()), Some(decode(value.trim()))),
                None => field(&decode(pair), None),
            })
            .collect();
        return Some(fields_body(BodyType::Urlencoded, fields));
    }
    if lower.starts_with("multipart/form-data")
        && let Some(boundary) = mime
            .split(';')
            .find_map(|p| p.trim().strip_prefix("boundary="))
    {
        return Some(fields_body(
            BodyType::Form,
            multipart(text, unquote(boundary)),
        ));
    }
    let kind = if !mime.is_empty() {
        body_type_for(mime)
    } else if serde_json::from_str::<Value>(text).is_ok_and(|v| v.is_object() || v.is_array()) {
        BodyType::Json
    } else {
        BodyType::Text
    };
    Some(text_body(kind, text))
}

/// Requête GraphQL puis, après une ligne vide, ses variables en JSON.
fn split_graphql(text: &str) -> (String, Option<String>) {
    for (at, _) in text.rmatch_indices("\n{") {
        let (query, variables) = (text[..at].trim_end(), text[at + 1..].trim());
        if query.is_empty() || !text[..at].ends_with('\n') {
            continue;
        }
        let plain = replace_tags(variables, "{{", "}}", &|_| Some("0".to_owned()));
        if serde_json::from_str::<Value>(&plain).is_ok_and(|v| v.is_object()) {
            return (query.to_owned(), Some(variables.to_owned()));
        }
    }
    (text.trim_end().to_owned(), None)
}

/// Mots d'une ligne ; une variable `{{ a b }}` ne se coupe pas.
fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut depth = 0_usize;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                continue;
            }
            _ => {}
        }
        word.push(c);
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// `Authorization: Basic nom motdepasse`, `Digest …`, `Bearer …`.
fn take_auth(headers: &mut Vec<KeyValue>) -> Option<AuthConfig> {
    let at = headers
        .iter()
        .position(|h| h.enabled && h.name.eq_ignore_ascii_case("authorization"))?;
    let value = headers[at].value.clone().unwrap_or_default();
    let (scheme, rest) = value.trim().split_once(char::is_whitespace)?;
    let user = || match words(rest).as_slice() {
        [username, password] => Some((username.clone(), password.clone())),
        [username] if scheme == "Digest" => Some((username.clone(), String::new())),
        [both] => both
            .split_once(':')
            .map(|(u, p)| (u.to_owned(), p.to_owned())),
        _ => None,
    };
    let auth = match scheme {
        "Bearer" => AuthConfig::Bearer {
            token: rest.trim().to_owned(),
            prefix: None,
        },
        "Basic" => {
            let (username, password) = user()?;
            AuthConfig::Basic { username, password }
        }
        // Un `Digest` complet (`username="…", nonce=…`) reste un en-tête.
        "Digest" if !rest.contains('=') => {
            let (username, password) = user()?;
            AuthConfig::Digest { username, password }
        }
        _ => return None,
    };
    headers.remove(at);
    Some(auth)
}

/// `METHOD url HTTP/2` : méthode, URL et version.
fn request_line(line: &str) -> (String, String, Option<&'static str>) {
    let mut line = line.trim();
    let mut version = None;
    if let Some(at) = line.rfind(" HTTP/") {
        version = match line[at + 6..].split_whitespace().next() {
            Some("1.1") => Some("1.1"),
            Some("2" | "2.0") => Some("2"),
            Some("3") => Some("3"),
            _ => None,
        };
        line = line[..at].trim_end();
    }
    match line.split_once(char::is_whitespace) {
        Some((method, url)) if method.bytes().all(|b| b.is_ascii_uppercase() || b == b'-') => {
            (method.to_owned(), url.trim().to_owned(), version)
        }
        _ => ("GET".to_owned(), line.to_owned(), version),
    }
}

fn default_name(method: &str, url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    format!("{method} {last}").trim_end().to_owned()
}

/// WebSocket et gRPC de JetBrains. Les messages d'un WebSocket sont séparés par
/// `===` ; `=== wait-for-server` attend une réponse avant d'envoyer la suite.
fn live_fields(
    method: &str,
    url: &str,
    content: &str,
    headers: &[KeyValue],
    input: &Input,
) -> Value {
    let headers: Vec<KeyValue> = headers
        .iter()
        .filter(|h| !h.name.eq_ignore_ascii_case("content-type"))
        .cloned()
        .collect();
    if method == "GRPC" {
        let (scheme, rest) = url.split_once("://").unwrap_or(("grpc", url));
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (service, method) = live::grpc_method(path);
        return json!({
            "url": format!("{scheme}://{host}"),
            "service": service,
            "method": method,
            "metadata": live::rows(&headers),
            "message": Some(content.trim()).filter(|c| !c.is_empty()),
        });
    }
    let mut parts = vec![String::new()];
    for line in content.lines() {
        if line.trim_end().starts_with("===") {
            parts.push(String::new());
        } else if let Some(last) = parts.last_mut() {
            last.push_str(line);
            last.push('\n');
        }
    }
    let messages: Vec<Value> = parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .enumerate()
        .map(|(at, part)| {
            let name = format!("message-{}", at + 1);
            match part.strip_prefix("< ") {
                Some(path) if !part.contains('\n') => match input.files.get(path.trim()) {
                    Some(bytes) => live::message(&name, &String::from_utf8_lossy(bytes)),
                    None => json!({ "name": name, "type": "binary", "src": path.trim() }),
                },
                _ => live::message(&name, part),
            }
        })
        .collect();
    let open: Vec<Value> = messages
        .iter()
        .map(|m| json!({ "message": m["name"] }))
        .collect();
    json!({
        "url": url,
        "headers": live::rows(&headers),
        "messages": messages,
        "onOpen": open,
    })
}

/// Lit un bloc entre deux `###` ; `None` s'il n'a pas de requête.
fn block(
    title: &str,
    lines: Vec<&str>,
    input: &Input,
    ids: Ids<'_>,
    import: &mut Import,
) -> Option<ImportItem> {
    let mut lines = Lines { lines, at: 0 };
    let mut draft = Draft {
        title: title.to_owned(),
        ..Draft::default()
    };
    let line = loop {
        let Some(line) = lines.peek() else {
            // Bloc sans requête : ses commentaires décrivent le fichier.
            let docs = draft.docs.join("\n");
            if !docs.trim().is_empty() && import.root.docs.is_none() {
                import.root.docs = Some(docs);
            }
            return None;
        };
        if let Some(code) = lines.script('<') {
            draft.pre.push(code);
            continue;
        }
        if let Some(path) = lines.script_file('<') {
            match script_text(input, path) {
                Some(code) => draft.pre.push(code),
                None => {
                    kept(import, title, path);
                    draft.keep("preFiles", path);
                }
            }
            continue;
        }
        lines.at += 1;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(text) = comment(line) {
            let known = text
                .trim()
                .strip_prefix('@')
                .is_some_and(|d| draft.directive(d));
            if !known {
                draft
                    .docs
                    .push(text.strip_prefix(' ').unwrap_or(text).to_owned());
            }
            continue;
        }
        if let Some(variable) = variable(line) {
            import.root.variables.push(variable);
            continue;
        }
        if line.starts_with("import ") || line.starts_with("run ") {
            import
                .report
                .ignored
                .push(Note::new(title, "item-unsupported").arg("type", line.trim().to_owned()));
            continue;
        }
        break line;
    };
    read_request(draft, line, lines, input, ids, import)
}

fn script_text(input: &Input, path: &str) -> Option<String> {
    let path = path.trim_start_matches("./");
    let bytes = input.files.get(path)?;
    Some(String::from_utf8_lossy(bytes).trim_end().to_owned())
}

fn read_request(
    mut draft: Draft,
    line: &str,
    mut lines: Lines<'_>,
    input: &Input,
    ids: Ids<'_>,
    import: &mut Import,
) -> Option<ImportItem> {
    let mut line = line.to_owned();
    while let Some(next) = lines.peek()
        && next.starts_with([' ', '\t'])
        && !next.trim().is_empty()
    {
        line.push_str(next.trim());
        lines.at += 1;
    }
    let (mut method, url, version) = request_line(&line);
    let mut url = from_theirs(&url);
    if let Some(version) = version {
        draft.settings.insert("httpVersion", version.to_owned());
    }
    let mut headers = Vec::new();
    while let Some(line) = lines.peek() {
        let (enabled, text) = match comment(line) {
            Some(text) => (false, text),
            None => (true, line),
        };
        let pair = text
            .split_once(':')
            .map(|(name, value)| (name.trim(), value.trim()))
            .filter(|(name, _)| is_token(name));
        if line.trim().is_empty() || enabled && pair.is_none() {
            break;
        }
        lines.at += 1;
        if let Some((name, value)) = pair {
            headers.push(KeyValue {
                enabled,
                ..kv(name, from_theirs(value))
            });
        }
    }
    let mut content: Vec<&str> = Vec::new();
    while let Some(line) = lines.peek() {
        if let Some(code) = lines.script('>') {
            draft.post.push(code);
        } else if let Some(path) = lines.script_file('>') {
            match script_text(input, path) {
                Some(code) => draft.post.push(code),
                None => {
                    kept(import, &draft.title, path);
                    draft.keep("postFiles", path);
                }
            }
        } else {
            lines.at += 1;
            if line.starts_with(">> ") || line.starts_with(">>! ") {
                kept(import, &draft.title, line.trim());
                draft.keep("output", line.trim());
            } else if !line.starts_with("<> ") {
                content.push(line);
            }
        }
    }
    let start = content
        .iter()
        .position(|l| !l.trim().is_empty())
        .unwrap_or(content.len());
    let mut content = from_theirs(content[start..].join("\n").trim_end());
    if !content.contains('\n')
        && let Some(path) = content.strip_prefix("<@")
        && let Some((_, path)) = path.split_once(' ')
    {
        kept(import, &draft.title, "<@");
        draft.ext.insert("substitute".into(), json!(true));
        content = format!("< {}", path.trim());
    }

    // Forme brute `GET /chemin` + `Host:`.
    if url.starts_with('/')
        && let Some(at) = headers
            .iter()
            .position(|h| h.enabled && h.name.eq_ignore_ascii_case("host"))
    {
        let host = headers.remove(at).value.unwrap_or_default();
        url = format!("http://{host}{url}");
    }
    let marker = headers.iter().position(|h| {
        h.enabled
            && h.name.eq_ignore_ascii_case("x-request-type")
            && h.value
                .as_deref()
                .is_some_and(|v| v.eq_ignore_ascii_case("graphql"))
    });
    if let Some(at) = marker {
        headers.remove(at);
        "GRAPHQL".clone_into(&mut method);
    }

    let graphql = method == "GRAPHQL";
    let name = if draft.title.is_empty() {
        draft
            .id
            .take()
            .unwrap_or_else(|| default_name(&method, &url))
    } else {
        if let Some(id) = draft.id.take().filter(|id| *id != draft.title) {
            draft.ext.insert("name".into(), json!(id));
        }
        draft.title.clone()
    };
    if method == "WEBSOCKET" || method == "GRPC" {
        let location = name.clone();
        let auth = take_auth(&mut headers);
        let docs = Some(draft.docs.join("\n")).filter(|d| !d.trim().is_empty());
        if !(draft.pre.is_empty() && draft.post.is_empty()) {
            crate::common::lost(&mut import.report, &location, "scripts");
        }
        let mut fields = live_fields(&method, &url, &content, &headers, input);
        fields["auth"] = live::auth(auth.as_ref());
        fields["docs"] = json!(docs);
        let protocol = if method == "GRPC" {
            live::Protocol::Grpc
        } else {
            live::Protocol::Ws
        };
        return live::item(protocol, &name, &location, fields, ids, import);
    }
    import.report.imported += 1;
    if method == "RSOCKET" {
        import
            .report
            .approximations
            .push(Note::new(&name, "method-unsupported").arg("method", method.clone()));
    }
    let auth = take_auth(&mut headers);
    let join = |codes: Vec<String>| {
        let codes: Vec<String> = codes.into_iter().filter(|c| !c.is_empty()).collect();
        (!codes.is_empty()).then(|| codes.join("\n"))
    };
    let (pre_request, post_response) = (join(draft.pre), join(draft.post));
    let scripts = (pre_request.is_some() || post_response.is_some()).then(|| Scripts {
        pre_request,
        post_response,
        dialect: Some(Dialect::Jetbrains.code().to_owned()),
        extra: Map::new(),
    });
    let pairs: Vec<(&str, Option<String>)> = draft
        .settings
        .into_iter()
        .map(|(key, value)| (key, Some(value)))
        .collect();
    let settings = settings(&pairs);
    let docs = Some(draft.docs.join("\n")).filter(|d| !d.trim().is_empty());
    let mut extra = Map::new();
    put_ext(&mut extra, FORMAT, Value::Object(draft.ext));

    if graphql {
        let (query, variables) = split_graphql(&content);
        let mut out = graphql_request(ids(), name, "POST", url, query, variables);
        out.headers = headers;
        out.auth = auth;
        out.scripts = scripts;
        out.settings = settings;
        out.docs = docs;
        out.extra = extra;
        return Some(ImportItem::Graphql(out));
    }
    let mut out = request(ids(), name, &method, url);
    out.params = query_params(&out.url);
    out.body = body(&content, &headers);
    if let Some(kind) = out.body.as_ref().map(|b| b.kind) {
        // u-fetch écrit lui-même ce Content-Type.
        headers.retain(|h| {
            !h.name.eq_ignore_ascii_case("content-type") || !h.enabled || !implied(kind, h)
        });
    }
    out.headers = headers;
    out.auth = auth;
    out.scripts = scripts;
    out.settings = settings;
    out.docs = docs;
    out.extra = extra;
    Some(ImportItem::Request {
        request: out,
        examples: Vec::new(),
    })
}

fn implied(kind: BodyType, header: &KeyValue) -> bool {
    let value = header.value.as_deref().unwrap_or("");
    match kind {
        BodyType::Json | BodyType::Xml | BodyType::Urlencoded => value == mime_of(kind),
        BodyType::Form => value.starts_with(mime_of(kind)),
        _ => false,
    }
}

/// Environnements : ceux du fichier privé sont secrets.
fn environments(
    files: &[(&str, &[u8])],
    ids: Ids<'_>,
    import: &mut Import,
) -> Result<(), CoreError> {
    let mut out: Vec<Environment> = Vec::new();
    for (name, bytes) in files {
        let value: Value =
            serde_json::from_slice(bytes).map_err(|e| invalid(FORMAT, format!("{name}: {e}")))?;
        let secret = name.ends_with(PRIVATE_ENV_FILE);
        for (name, values) in value.as_object().into_iter().flatten() {
            let Some(values) = values.as_object() else {
                continue;
            };
            let at = out.iter().position(|e| e.name == *name).unwrap_or_else(|| {
                out.push(Environment {
                    format: uf_model::collection::FORMAT,
                    id: ids(),
                    name: name.clone(),
                    color: None,
                    protected: false,
                    variables: Vec::new(),
                    extra: Map::new(),
                });
                out.len() - 1
            });
            for (key, value) in values {
                if value.is_object() || value.is_array() {
                    import
                        .report
                        .ignored
                        .push(Note::new(name, "item-unsupported").arg("type", key.clone()));
                    continue;
                }
                let variables = &mut out[at].variables;
                variables.retain(|v| v.name != *key);
                variables.push(Variable {
                    name: key.clone(),
                    value: Some(scalar_text(value)),
                    description: None,
                    secret,
                    enabled: true,
                    extra: Map::new(),
                });
            }
        }
    }
    for environment in out {
        let name = environment.name.clone();
        import.push_environment(environment, &name);
    }
    Ok(())
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let base = input.name.rsplit(['/', '\\']).next().unwrap_or("");
    if is_env(&base.to_ascii_lowercase()) {
        let mut out = Import::new(Format::HttpFile, base, ids());
        environments(&[(base, &input.bytes)], ids, &mut out)?;
        return Ok(out);
    }
    let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
    let name = if stem.is_empty() { "HTTP" } else { stem };
    let mut out = Import::new(Format::HttpFile, name, ids());
    let text = input.text();
    let mut blocks: Vec<(&str, Vec<&str>)> = vec![("", Vec::new())];
    for line in text.lines() {
        match line.strip_prefix("###") {
            Some(title) => blocks.push((title.trim_start_matches('#').trim(), Vec::new())),
            None => {
                if let Some((_, lines)) = blocks.last_mut() {
                    lines.push(line);
                }
            }
        }
    }
    for (title, lines) in blocks {
        if let Some(item) = block(title, lines, input, ids, &mut out) {
            out.items.push(item);
        }
    }
    let files: Vec<(&str, &[u8])> = [ENV_FILE, PRIVATE_ENV_FILE]
        .into_iter()
        .filter_map(|name| Some((name, input.files.get(name)?.as_slice())))
        .collect();
    environments(&files, ids, &mut out)?;
    Ok(out)
}

// ---------------------------------------------------------------- écriture

/// Réglages hérités, résolus en descendant l'arbre.
#[derive(Clone, Default)]
struct Context {
    path: String,
    auth: Option<AuthConfig>,
    headers: Vec<KeyValue>,
    pre: Vec<String>,
    post: Vec<String>,
}

impl Context {
    fn enter(&self, folder: &Folder, name: &str, out: &mut Writer) -> Self {
        let mut next = self.clone();
        if !name.is_empty() {
            next.path = format!("{}{name} / ", self.path);
        }
        if let Some(auth) = folder.auth.as_ref().filter(|a| !a.is_inherit()) {
            next.auth = Some(auth.clone());
        }
        next.headers = merge(&self.headers, &folder.headers);
        next.add_scripts(folder.scripts.as_ref(), name, out);
        for variable in &folder.variables {
            let value = variable.value.clone().unwrap_or_default();
            let known = out.variables.iter().find(|(n, _)| *n == variable.name);
            if !variable.enabled {
                lost(&mut out.report, name, "disabled");
            } else if known.is_none() && !value.contains('\n') {
                out.variables.push((variable.name.clone(), value));
            } else if known.is_some_and(|(_, v)| *v != value) || value.contains('\n') {
                // Une seule portée dans un fichier `.http`.
                lost(&mut out.report, name, "folder");
            }
        }
        next
    }

    fn add_scripts(&mut self, scripts: Option<&Scripts>, location: &str, out: &mut Writer) {
        let Some(scripts) = scripts else { return };
        let scripts = convert_scripts(scripts, Dialect::Jetbrains, location, &mut out.report);
        self.pre.extend(scripts.pre_request);
        self.post.extend(scripts.post_response);
    }
}

/// En-têtes du parent, sauf ceux que l'enfant redéfinit.
fn merge(parent: &[KeyValue], own: &[KeyValue]) -> Vec<KeyValue> {
    parent
        .iter()
        .filter(|h| header(own, &h.name).is_none())
        .chain(own)
        .cloned()
        .collect()
}

#[derive(Default)]
struct Writer {
    variables: Vec<(String, String)>,
    blocks: Vec<String>,
    report: Report,
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// En-tête ou paramètre d'URL d'une auth.
fn auth_parts(
    auth: Option<&AuthConfig>,
    location: &str,
    report: &mut Report,
) -> (Option<KeyValue>, Option<KeyValue>) {
    let authorization = |value: String| (Some(kv("Authorization", value)), None);
    let user = |scheme: &str, username: &str, password: &str| {
        let fits = |text: &str| words(text).len() == 1;
        (fits(username) && fits(password)).then(|| format!("{scheme} {username} {password}"))
    };
    let found = match auth {
        None | Some(AuthConfig::Inherit | AuthConfig::None) => return (None, None),
        Some(AuthConfig::Bearer { token, prefix }) => {
            Some(format!("{} {token}", prefix.as_deref().unwrap_or("Bearer")))
        }
        Some(AuthConfig::Basic { username, password }) => user("Basic", username, password),
        Some(AuthConfig::Digest { username, password }) => user("Digest", username, password),
        Some(AuthConfig::ApiKey { key, value, place }) => {
            let pair = kv(key.clone(), value.clone());
            return match place {
                ApiKeyIn::Header => (Some(pair), None),
                ApiKeyIn::Query => (None, Some(pair)),
            };
        }
        Some(_) => None,
    };
    if let Some(value) = found {
        return authorization(value);
    }
    let kind = auth.map_or("", AuthConfig::kind_code).to_owned();
    report
        .ignored
        .push(Note::new(location, "lost-auth").arg("type", kind));
    (None, None)
}

fn body_text(body: &Body, substitute: bool, location: &str, report: &mut Report) -> String {
    let fields = || body.fields.iter().filter(|f| f.enabled);
    if body.fields.iter().any(|f| !f.enabled) {
        lost(report, location, "disabled");
    }
    match body.kind {
        BodyType::None => String::new(),
        BodyType::Binary => body.src.as_ref().map_or(String::new(), |src| {
            format!("<{} {src}", if substitute { "@" } else { "" })
        }),
        BodyType::Urlencoded => fields()
            .map(|f| match &f.value {
                Some(value) => format!("{}={}", encode(&f.name), encode(value)),
                None => encode(&f.name),
            })
            .collect::<Vec<_>>()
            .join("&"),
        BodyType::Form => {
            let mut out = String::new();
            for f in fields() {
                out.push_str(&format!(
                    "--{BOUNDARY}\nContent-Disposition: form-data; name=\"{}\"",
                    f.name
                ));
                if let (Some(FieldType::File), Some(src)) = (f.kind, &f.src) {
                    let file = src.rsplit(['/', '\\']).next().unwrap_or(src);
                    out.push_str(&format!("; filename=\"{file}\""));
                }
                if let Some(mime) = &f.content_type {
                    out.push_str(&format!("\nContent-Type: {mime}"));
                }
                out.push_str("\n\n");
                match (f.kind, &f.src) {
                    (Some(FieldType::File), Some(src)) => out.push_str(&format!("< {src}")),
                    _ => out.push_str(f.value.as_deref().unwrap_or("")),
                }
                out.push('\n');
            }
            out + &format!("--{BOUNDARY}--")
        }
        _ => body.content.clone().unwrap_or_default(),
    }
}

/// Directives et version HTTP ; le reste des réglages est signalé.
fn directives(
    settings: Option<&RequestDefaults>,
    location: &str,
    report: &mut Report,
) -> (Vec<String>, String) {
    let mut lines = Vec::new();
    let mut version = String::new();
    let values = settings.map(model_json).unwrap_or_default();
    let mut other = false;
    for (key, value) in values.as_object().into_iter().flatten() {
        let off = *value == json!(false);
        match key.as_str() {
            "followRedirects" if off => lines.push("no-redirect".to_owned()),
            "cookieJar" if off => lines.push("no-cookie-jar".to_owned()),
            "encodeUrl" if off => lines.push("no-auto-encoding".to_owned()),
            "timeoutMs" => lines.push(format!("timeout {value} ms")),
            "connectTimeoutMs" => lines.push(format!("connection-timeout {value} ms")),
            "httpVersion" if value != "auto" => {
                version = format!(" HTTP/{}", scalar_text(value));
            }
            _ => other = true,
        }
    }
    if other {
        lost(report, location, "settings");
    }
    (lines, version)
}

/// Une ligne de corps que la relecture prendrait pour une fin de bloc.
fn breaks_block(text: &str) -> bool {
    text.lines().any(|l| {
        l.starts_with("###")
            || l.starts_with(">> ")
            || l.starts_with(">>! ")
            || l.starts_with("<> ")
            || l.trim_start()
                .strip_prefix('>')
                .is_some_and(|r| r.trim_start().starts_with("{%"))
    })
}

impl Writer {
    fn items(&mut self, items: &[ImportItem], context: &Context) {
        for item in items {
            let location = format!("{}{}", context.path, item.name());
            match item {
                ImportItem::Folder { folder, children } => {
                    if folder.docs.is_some() {
                        lost(&mut self.report, &location, "docs");
                    }
                    let next = context.enter(folder, item.name(), self);
                    self.items(children, &next);
                }
                ImportItem::Request { request, examples } => {
                    if !examples.is_empty() {
                        lost(&mut self.report, &location, "examples");
                    }
                    self.request(request, request.scripts.as_ref(), None, context);
                }
                ImportItem::Live(_) => {}
                ImportItem::Soap(soap) => {
                    // Une requête SOAP n'a ni auth ni scripts à elle.
                    self.request(&soap_to_request(soap), None, None, context);
                }
                ImportItem::Graphql(gql) => {
                    let mut out = request("".into(), gql.name.clone(), "GRAPHQL", gql.url.clone());
                    out.headers = gql.headers.clone();
                    out.auth = gql.auth.clone();
                    out.settings = gql.settings.clone();
                    out.expect = gql.expect.clone();
                    out.docs = gql.docs.clone();
                    out.extra = gql.extra.clone();
                    let mut text = gql.graphql.query.trim_end().to_owned();
                    if let Some(variables) = &gql.graphql.variables {
                        text = format!("{text}\n\n{}", variables.trim());
                    }
                    self.request(&out, gql.scripts.as_ref(), Some(text), context);
                }
            }
        }
    }

    fn request(
        &mut self,
        request: &Request,
        scripts: Option<&Scripts>,
        graphql: Option<String>,
        context: &Context,
    ) {
        let name = one_line(&format!("{}{}", context.path, request.name));
        let ext = get_ext(&request.extra, FORMAT).unwrap_or_default();
        let kept = |key: &str| {
            crate::common::list(&ext, key)
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        };
        let mut context = context.clone();
        context.add_scripts(scripts, &name, self);
        note_request_losses(
            &Request {
                docs: None,
                ..request.clone()
            },
            0,
            &name,
            &mut self.report,
        );

        let mut out = format!("### {name}\n");
        for line in request.docs.iter().flat_map(|d| d.lines()) {
            out.push_str(format!("# {line}").trim_end());
            out.push('\n');
        }
        if let Some(id) = text_of(&ext, "name") {
            out.push_str(&format!("# @name {id}\n"));
        }
        let (mut lines, version) = directives(request.settings.as_ref(), &name, &mut self.report);
        lines.extend(kept("directives"));
        for line in lines {
            out.push_str(&format!("# @{line}\n"));
        }
        for path in kept("preFiles") {
            out.push_str(&format!("< {path}\n"));
        }
        self.script(&mut out, '<', &context.pre, &name);

        let auth = match &request.auth {
            None | Some(AuthConfig::Inherit) => context.auth.as_ref(),
            own => own.as_ref(),
        };
        let (auth_header, auth_param) = auth_parts(auth, &name, &mut self.report);
        let mut url = inline_path_params(&request.url, &request.path_params);
        url = full_url(&url, &request.params);
        if request.params.iter().any(|p| !p.enabled) {
            lost(&mut self.report, &name, "disabled");
        }
        if let Some(param) = auth_param {
            let mark = if url.contains('?') { '&' } else { '?' };
            url.push_str(&format!(
                "{mark}{}={}",
                encode(&param.name),
                encode(param.value.as_deref().unwrap_or(""))
            ));
        }
        out.push_str(&format!(
            "{} {}{version}\n",
            request.method,
            to_theirs(&one_line(url.trim()))
        ));

        let mut headers = merge(&context.headers, &request.headers);
        let has = |headers: &[KeyValue], name: &str| header(headers, name).is_some();
        if let Some(pair) = auth_header
            && !has(&headers, &pair.name)
        {
            headers.push(pair);
        }
        if let Some(body) = &request.body
            && !has(&headers, "content-type")
        {
            match body.kind {
                BodyType::None | BodyType::Binary => {}
                BodyType::Form => headers.push(kv(
                    "Content-Type",
                    format!("{}; boundary={BOUNDARY}", mime_of(body.kind)),
                )),
                kind => headers.push(kv("Content-Type", mime_of(kind))),
            }
        }
        for h in &headers {
            let off = if h.enabled { "" } else { "# " };
            let value = one_line(h.value.as_deref().unwrap_or(""));
            out.push_str(format!("{off}{}: {}", h.name, to_theirs(&value)).trim_end());
            out.push('\n');
        }

        let substitute = crate::common::flag(&ext, "substitute");
        let text = graphql.unwrap_or_else(|| {
            request.body.as_ref().map_or(String::new(), |b| {
                body_text(b, substitute, &name, &mut self.report)
            })
        });
        let text = to_theirs(&text);
        if breaks_block(&text) {
            lost(&mut self.report, &name, "body");
        }
        if !text.trim().is_empty() {
            out.push_str(&format!("\n{}\n", text.trim_end()));
        }
        if !context.post.is_empty() || ext.get("postFiles").is_some() || ext.get("output").is_some()
        {
            out.push('\n');
        }
        self.script(&mut out, '>', &context.post, &name);
        for path in kept("postFiles") {
            out.push_str(&format!("> {path}\n"));
        }
        for line in kept("output") {
            out.push_str(&format!("{line}\n"));
        }
        self.blocks.push(out);
    }

    fn script(&mut self, out: &mut String, sigil: char, codes: &[String], location: &str) {
        let code = codes.join("\n");
        if code.trim().is_empty() {
            return;
        }
        if code.contains("%}") || code.lines().any(|l| l.starts_with("###")) {
            // Le script se refermerait trop tôt.
            lost(&mut self.report, location, "scripts");
            return;
        }
        out.push_str(&format!("{sigil} {{%\n{}\n%}}\n", code.trim_end()));
    }
}

pub fn export(import: &Import) -> Export {
    let mut writer = Writer::default();
    let context = Context::default().enter(&import.root, "", &mut writer);
    writer.items(&import.items, &context);
    let mut out = String::new();
    for line in import.root.docs.iter().flat_map(|d| d.lines()) {
        out.push_str(format!("# {line}").trim_end());
        out.push('\n');
    }
    for (name, value) in &writer.variables {
        out.push_str(format!("@{name} = {}", to_theirs(value)).trim_end());
        out.push('\n');
    }
    for block in &writer.blocks {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(block);
    }
    let mut report = writer.report;
    let mut files = vec![(
        format!("{}.http", uf_model::slug::slugify(&import.name)),
        out,
    )];
    let (mut public, mut private) = (JsonMap::new(), JsonMap::new());
    for environment in &import.environments {
        let mut own = JsonMap::new();
        let mut secrets = JsonMap::new();
        for variable in &environment.variables {
            if !variable.enabled {
                lost(&mut report, &environment.name, "disabled");
            } else if variable.secret {
                // Jamais la valeur : à remplir dans le fichier non partagé.
                secrets.insert(variable.name.clone(), json!(""));
            } else {
                own.insert(
                    variable.name.clone(),
                    json!(variable.value.clone().unwrap_or_default()),
                );
            }
        }
        public.insert(environment.name.clone(), Value::Object(own));
        if !secrets.is_empty() {
            private.insert(environment.name.clone(), Value::Object(secrets));
        }
    }
    for (name, values) in [(ENV_FILE, public), (PRIVATE_ENV_FILE, private)] {
        if !values.is_empty() {
            let text = serde_json::to_string_pretty(&Value::Object(values)).unwrap_or_default();
            files.push((name.to_owned(), text + "\n"));
        }
    }
    Export { files, report }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Import {
        let mut n = 0;
        let mut ids = || {
            n += 1;
            format!("id{n}")
        };
        import(&Input::new("a.http", text), &mut ids).unwrap()
    }

    #[test]
    fn reads_scripts_variables_and_disabled_headers() {
        let out = read(
            "@host = http://h\n\n### Get\n# Une note\n# @no-redirect\n# @timeout 2 s\n< {%\n  request.variables.set(\"a\", 1)\n%}\nGET {{host}}/u\n  ?q=1\n  &id={{$random.integer(1, 10)}} HTTP/2\nAccept: */*\n# X-Off: 1\nAuthorization: Basic {{ user }} pw\n\n> {% client.log(1) %}\n",
        );
        assert_eq!(out.root.variables[0].name, "host");
        let ImportItem::Request { request, .. } = &out.items[0] else {
            panic!()
        };
        assert_eq!(request.url, "{{host}}/u?q=1&id={{$randomInt 1 10}}");
        assert_eq!(request.docs.as_deref(), Some("Une note"));
        assert!(!request.headers[1].enabled);
        assert_eq!(
            request.auth,
            Some(AuthConfig::Basic {
                username: "{{ user }}".into(),
                password: "pw".into()
            })
        );
        let settings = request.settings.as_ref().unwrap();
        assert_eq!(settings.follow_redirects, Some(false));
        assert_eq!(settings.timeout_ms, Some(2000));
        let scripts = request.scripts.as_ref().unwrap();
        assert_eq!(scripts.post_response.as_deref(), Some("client.log(1)"));
        assert_eq!(
            scripts.pre_request.as_deref(),
            Some("request.variables.set(\"a\", 1)")
        );
        assert_eq!(scripts.dialect.as_deref(), Some("jetbrains"));
    }

    #[test]
    fn graphql_variables_are_split_from_the_query() {
        let (query, variables) = split_graphql("query Q {\n  a\n}\n\n{\n  \"id\": {{id}}\n}");
        assert_eq!(query, "query Q {\n  a\n}");
        assert_eq!(variables.as_deref(), Some("{\n  \"id\": {{id}}\n}"));
        assert_eq!(split_graphql("{ ping }").1, None);
    }
}
