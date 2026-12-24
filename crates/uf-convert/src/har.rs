//! HAR 1.2 (plan 22) : entrées → requêtes (la réponse devient un exemple) ;
//! export d'échanges (historique) en HAR.

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    Body, BodyType, Environment, Example, ExampleResponse, FormField, KeyValue, Request, Variable,
};
use uf_model::node::Map;

use crate::common::{as_graphql, as_soap};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, body_type_for, invalid, kv, looks_secret, node_to_json,
    request, text_body,
};
use crate::live;
use uf_model::record::ToNode as _;

const FORMAT: &str = "har";

/// En-têtes recalculés à l'envoi (non importés).
const COMPUTED: &[&str] = &[
    "content-length",
    "host",
    "connection",
    "proxy-connection",
    "keep-alive",
    "transfer-encoding",
    "te",
    "trailer",
];

/// En-têtes qui portent une identité : un journal de navigateur en est plein.
fn is_credential(name: &str) -> bool {
    matches!(name, "authorization" | "cookie") || looks_secret(name)
}

/// Remplace les valeurs secrètes des en-têtes par des variables de
/// l'environnement `secrets` ; une même valeur n'y figure qu'une fois.
fn hide_credentials(headers: &mut [KeyValue], secrets: &mut Vec<(String, String)>) {
    for header in headers {
        let name = header.name.to_ascii_lowercase();
        let Some(value) = header.value.as_deref().filter(|v| !v.is_empty()) else {
            continue;
        };
        if !is_credential(&name) {
            continue;
        }
        let (scheme, secret) = match value.split_once(' ') {
            Some((scheme, rest)) if name == "authorization" => (format!("{scheme} "), rest),
            _ => (String::new(), value),
        };
        let variable = match secrets.iter().find(|(_, known)| known == secret) {
            Some((variable, _)) => variable.clone(),
            None => {
                let same = |n: &str| secrets.iter().any(|(variable, _)| variable == n);
                let variable = std::iter::once(name.clone())
                    .chain((2..).map(|n| format!("{name}-{n}")))
                    .find(|n| !same(n))
                    .unwrap_or_default();
                secrets.push((variable.clone(), secret.to_owned()));
                variable
            }
        };
        header.value = Some(format!("{scheme}{{{{{variable}}}}}"));
    }
}

/// Un serveur répète souvent un jeton reçu, ou le donne dans sa réponse : l'exemple
/// enregistré ne le garde pas, ni la valeur des cookies posés.
fn mask_examples(items: &mut [ImportItem], secrets: &[(String, String)]) {
    // Une valeur courte (« 1 », « true ») se retrouverait partout.
    let known: Vec<String> = secrets
        .iter()
        .map(|(_, value)| value.clone())
        .filter(|value| value.len() >= 6)
        .collect();
    for item in items {
        let ImportItem::Request { examples, .. } = item else {
            continue;
        };
        for example in examples {
            let response = &mut example.response;
            response.body = response.body.as_deref().map(|b| uf_vars::mask(b, &known));
            for header in &mut response.headers {
                let Some(value) = &mut header.value else {
                    continue;
                };
                *value = uf_vars::mask(value, &known);
                if header.name.eq_ignore_ascii_case("set-cookie")
                    && let Some((name, rest)) = value.split_once('=')
                {
                    let attributes = rest.find(';').map_or("", |at| &rest[at..]);
                    *value = format!("{name}=••••{attributes}");
                }
            }
        }
    }
}

/// Événements d'un flux SSE enregistré (`event`, `data` ; le reste est ignoré).
pub fn sse_events(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let (mut name, mut data): (&str, Vec<&str>) = ("", Vec::new());
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    for line in normalized.split('\n').chain([""]) {
        if line.is_empty() {
            if !data.is_empty() {
                let name = if name.is_empty() { "message" } else { name };
                out.push((name.to_owned(), data.join("\n")));
            }
            (name, data) = ("", Vec::new());
            continue;
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => name = value,
            "data" => data.push(value),
            _ => {}
        }
    }
    out
}

/// Flux d'événements : ceux qui ont été reçus sont enregistrés.
fn event_stream(request: &Request, text: &str, ids: Ids<'_>, out: &mut Import) {
    let messages: Vec<Value> = sse_events(text)
        .iter()
        .enumerate()
        .map(|(at, (event, data))| {
            let name = match event.as_str() {
                "message" => format!("event-{}", at + 1),
                event => event.to_owned(),
            };
            live::message(&name, data)
        })
        .collect();
    let fields = json!({
        "method": request.method,
        "url": request.url,
        "headers": live::rows(&request.headers),
        "body": request.body.as_ref().map(|b| node_to_json(&b.to_node())),
        "messages": messages,
    });
    let item = live::item(
        live::Protocol::Sse,
        &request.name,
        &request.name,
        fields,
        ids,
        out,
    );
    out.items.extend(item);
}

pub fn detect(value: &Value) -> bool {
    value.pointer("/log/entries").is_some_and(Value::is_array)
}

fn str_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn headers(value: Option<&Value>) -> Vec<KeyValue> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|h| {
            let name = str_of(h, "name")?;
            let lower = name.to_ascii_lowercase();
            (!name.starts_with(':') && !COMPUTED.contains(&lower.as_str()))
                .then(|| kv(name, str_of(h, "value").unwrap_or_default()))
        })
        .collect()
}

fn name_of(method: &str, url: &str) -> String {
    let path = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest.find('/').map_or("/", |i| &rest[i..]));
    let path = path.split(['?', '#']).next().unwrap_or("/");
    format!("{method} {path}")
}

/// En-têtes que le handshake recalcule.
const HANDSHAKE: &[&str] = &[
    "upgrade",
    "sec-websocket-key",
    "sec-websocket-version",
    "sec-websocket-extensions",
    "sec-websocket-protocol",
];

/// Session capturée par un navigateur : les messages envoyés sont enregistrés, et
/// repartent à l'ouverture pour rejouer la session.
fn websocket(
    url: &str,
    request: &Value,
    frames: &[Value],
    secrets: &mut Vec<(String, String)>,
    ids: Ids<'_>,
    out: &mut Import,
) {
    let all = headers(request.get("headers"));
    let protocols = crate::common::header(&all, "sec-websocket-protocol").unwrap_or_default();
    let protocols: Vec<&str> = protocols
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let mut kept: Vec<KeyValue> = all
        .iter()
        .filter(|h| !HANDSHAKE.contains(&h.name.to_ascii_lowercase().as_str()))
        .cloned()
        .collect();
    hide_credentials(&mut kept, secrets);
    let messages: Vec<Value> = frames
        .iter()
        .filter(|f| str_of(f, "type").as_deref() == Some("send"))
        .enumerate()
        .map(|(at, frame)| {
            let name = format!("message-{}", at + 1);
            let data = str_of(frame, "data").unwrap_or_default();
            if frame.get("opcode").and_then(Value::as_u64) == Some(2) {
                json!({ "name": name, "type": "binary", "encoding": "base64", "content": data })
            } else {
                live::message(&name, &data)
            }
        })
        .collect();
    let open: Vec<Value> = messages
        .iter()
        .map(|m| json!({ "message": m["name"] }))
        .collect();
    // Chrome écrit l'adresse en `ws(s)://`, d'autres outils en `http(s)://`.
    let url = match url.strip_prefix("http") {
        Some(rest) => format!("ws{rest}"),
        None => url.to_owned(),
    };
    let name = name_of("WS", &url);
    let fields = json!({
        "url": url,
        "headers": live::rows(&kept),
        "subprotocols": protocols,
        "messages": messages,
        "onOpen": open,
    });
    let item = live::item(live::Protocol::Ws, &name, &name, fields, ids, out);
    out.items.extend(item);
}

/// Importe les entrées d'un HAR, dans l'ordre.
pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let value: Value =
        serde_json::from_str(&input.text()).map_err(|e| invalid(FORMAT, e.to_string()))?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    let name = input
        .name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("HAR")
        .trim_end_matches(".har")
        .to_owned();
    let mut out = Import::new(Format::Har, name, ids());
    let mut secrets = Vec::new();
    for entry in value
        .pointer("/log/entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let req = entry.get("request").cloned().unwrap_or_default();
        let method = str_of(&req, "method").unwrap_or_else(|| "GET".to_owned());
        let url = str_of(&req, "url").unwrap_or_default();
        if let Some(frames) = entry.get("_webSocketMessages").and_then(Value::as_array) {
            websocket(&url, &req, frames, &mut secrets, ids, &mut out);
            continue;
        }
        let mut request = request(ids(), name_of(&method, &url), &method, url);
        request.headers = headers(req.get("headers"));
        hide_credentials(&mut request.headers, &mut secrets);
        if let Some(post) = req.get("postData") {
            let mime = str_of(post, "mimeType").unwrap_or_default();
            let params = post.get("params").and_then(Value::as_array);
            request.body = Some(match params {
                Some(params) if !params.is_empty() => Body {
                    kind: if mime.starts_with("multipart/") {
                        BodyType::Form
                    } else {
                        BodyType::Urlencoded
                    },
                    content: None,
                    src: None,
                    fields: params
                        .iter()
                        .map(|p| FormField {
                            name: str_of(p, "name").unwrap_or_default(),
                            kind: None,
                            value: str_of(p, "value"),
                            src: str_of(p, "fileName"),
                            content_type: str_of(p, "contentType"),
                            enabled: true,
                            extra: Map::new(),
                        })
                        .collect(),
                    extra: Map::new(),
                },
                _ => text_body(
                    body_type_for(&mime),
                    str_of(post, "text").unwrap_or_default(),
                ),
            });
        }
        let content = entry.pointer("/response/content");
        let is_stream = content
            .and_then(|c| str_of(c, "mimeType"))
            .is_some_and(|mime| mime.starts_with("text/event-stream"));
        if is_stream {
            let text = content.and_then(|c| str_of(c, "text")).unwrap_or_default();
            event_stream(&request, &text, ids, &mut out);
            continue;
        }
        // Ces requêtes n'ont pas d'exemples : la réponse n'est pas gardée.
        if let Some(item) = as_soap(&request).or_else(|| as_graphql(&request)) {
            out.report.imported += 1;
            out.items.push(item);
            continue;
        }
        let examples = entry
            .get("response")
            .and_then(|r| {
                let status = u16::try_from(r.get("status")?.as_u64()?).ok()?;
                (status > 0).then(|| Example {
                    format: uf_model::collection::FORMAT,
                    id: ids(),
                    name: status.to_string(),
                    order: None,
                    request: None,
                    response: ExampleResponse {
                        status,
                        headers: headers(r.get("headers")),
                        body: r
                            .pointer("/content/text")
                            .and_then(Value::as_str)
                            .filter(|_| {
                                r.pointer("/content/encoding").and_then(Value::as_str)
                                    != Some("base64")
                            })
                            .map(str::to_owned),
                        extra: Map::new(),
                    },
                    extra: Map::new(),
                })
            })
            .into_iter()
            .collect();
        out.report.imported += 1;
        out.items.push(ImportItem::Request { request, examples });
    }
    mask_examples(&mut out.items, &secrets);
    if !secrets.is_empty() {
        let environment = Environment {
            format: uf_model::collection::FORMAT,
            id: ids(),
            name: out.name.clone(),
            color: None,
            protected: false,
            variables: secrets
                .into_iter()
                .map(|(name, value)| Variable {
                    name,
                    value: Some(value),
                    description: None,
                    secret: true,
                    enabled: true,
                    extra: Map::new(),
                })
                .collect(),
            extra: Map::new(),
        };
        out.push_environment(environment, "environment");
    }
    Ok(out)
}

/// Échange à exporter (une entrée d'historique).
#[derive(Debug, Clone, Default)]
pub struct Exchange {
    /// Date ISO 8601 du départ.
    pub started: String,
    pub time_ms: f64,
    pub method: String,
    pub url: String,
    pub http_version: String,
    pub request_headers: Vec<(String, String)>,
    pub request_body: Option<(String, String)>,
    pub status: u16,
    pub status_text: String,
    pub response_headers: Vec<(String, String)>,
    /// Type MIME, texte (base64 si `base64`), encodage base64.
    pub response_body: Option<(String, String, bool)>,
    /// Messages d'un WebSocket ; `None` pour un échange HTTP.
    pub frames: Option<Vec<Frame>>,
}

/// Message d'un WebSocket ; base64 s'il est binaire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub sent: bool,
    pub binary: bool,
    pub data: String,
}

/// Protocole porté par un échange HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recognized {
    Http,
    Graphql,
    Soap,
}

/// Protocole que l'import donnera à une requête.
pub fn recognize(method: &str, mime: &str, body: &str) -> Recognized {
    let mut probe = request(String::new(), String::new(), method, String::new());
    probe.headers = vec![kv("Content-Type", mime)];
    probe.body = Some(text_body(body_type_for(mime), body.to_owned()));
    if as_soap(&probe).is_some() {
        Recognized::Soap
    } else if as_graphql(&probe).is_some() {
        Recognized::Graphql
    } else {
        Recognized::Http
    }
}

fn header_json(headers: &[(String, String)]) -> Value {
    Value::Array(
        headers
            .iter()
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect(),
    )
}

fn query(url: &str) -> Value {
    let query = url
        .split_once('?')
        .map(|(_, q)| q.split('#').next().unwrap_or(""))
        .unwrap_or("");
    Value::Array(
        query
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                json!({"name": name, "value": value})
            })
            .collect(),
    )
}

/// HAR 1.2 des échanges, dans l'ordre donné.
pub fn export(exchanges: &[Exchange], creator_version: &str) -> String {
    let entries: Vec<Value> = exchanges
        .iter()
        .map(|e| {
            let mut request = json!({
                "method": e.method,
                "url": e.url,
                "httpVersion": e.http_version,
                "cookies": [],
                "headers": header_json(&e.request_headers),
                "queryString": query(&e.url),
                "headersSize": -1,
                "bodySize": e.request_body.as_ref().map_or(0, |(_, text)| text.len()),
            });
            if let Some((mime, text)) = &e.request_body {
                request["postData"] = json!({"mimeType": mime, "text": text});
            }
            let mut content = json!({
                "size": e.response_body.as_ref().map_or(0, |(_, text, _)| text.len()),
                "mimeType": e.response_body.as_ref().map_or("", |(mime, _, _)| mime.as_str()),
            });
            if let Some((_, text, base64)) = &e.response_body {
                content["text"] = json!(text);
                if *base64 {
                    content["encoding"] = json!("base64");
                }
            }
            let mut entry = json!({
                "startedDateTime": e.started,
                "time": e.time_ms,
                "request": request,
                "response": {
                    "status": e.status,
                    "statusText": e.status_text,
                    "httpVersion": e.http_version,
                    "cookies": [],
                    "headers": header_json(&e.response_headers),
                    "content": content,
                    "redirectURL": "",
                    "headersSize": -1,
                    "bodySize": -1,
                },
                "cache": {},
                "timings": {"send": 0, "wait": e.time_ms, "receive": 0},
            });
            if let Some(frames) = &e.frames {
                entry["_webSocketMessages"] = frames
                    .iter()
                    .map(|frame| {
                        json!({
                            "type": if frame.sent { "send" } else { "receive" },
                            "opcode": if frame.binary { 2 } else { 1 },
                            "data": frame.data,
                        })
                    })
                    .collect();
            }
            entry
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "log": {
            "version": "1.2",
            "creator": {"name": "u-fetch", "version": creator_version},
            "entries": entries,
        }
    }))
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_then_import_keeps_requests_and_responses() {
        let exchange = Exchange {
            started: "2026-01-01T00:00:00Z".into(),
            time_ms: 12.0,
            method: "POST".into(),
            url: "http://h.test/a/b?x=1".into(),
            http_version: "HTTP/1.1".into(),
            request_headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Content-Length".into(), "2".into()),
            ],
            request_body: Some(("application/json".into(), "{}".into())),
            status: 201,
            status_text: "Created".into(),
            response_headers: vec![("X-A".into(), "1".into())],
            response_body: Some(("text/plain".into(), "ok".into(), false)),
            frames: None,
        };
        let har = export(&[exchange], "1.0");
        let mut n = 0;
        let mut ids = || {
            n += 1;
            format!("id{n}")
        };
        let out = import(&Input::new("trace.har", har.as_str()), &mut ids).unwrap();
        assert_eq!(out.name, "trace");
        let ImportItem::Request { request, examples } = &out.items[0] else {
            panic!()
        };
        assert_eq!(request.name, "POST /a/b");
        assert_eq!(request.headers.len(), 1);
        assert_eq!(request.body.as_ref().unwrap().kind, BodyType::Json);
        assert_eq!(examples[0].response.status, 201);
        assert_eq!(examples[0].response.body.as_deref(), Some("ok"));
    }

    #[test]
    fn protocols_are_recognized_and_credentials_leave_the_file() {
        let exchange = |url: &str, mime: &str, body: &str, answer: (&str, &str)| Exchange {
            method: "POST".into(),
            url: url.into(),
            request_headers: vec![
                ("Authorization".into(), "Bearer s3cret".into()),
                ("Content-Type".into(), mime.into()),
            ],
            request_body: Some((mime.into(), body.into())),
            status: 200,
            response_body: Some((answer.0.into(), answer.1.into(), false)),
            ..Exchange::default()
        };
        let envelope = format!(
            "<s:Envelope xmlns:s=\"{}\"><s:Body/></s:Envelope>",
            "http://schemas.xmlsoap.org/soap/envelope/"
        );
        let json = "application/json";
        let har = export(
            &[
                exchange(
                    "http://h.test/graphql",
                    json,
                    r#"{"query":"query Q { a }","variables":{"x":1},"operationName":"Q"}"#,
                    (json, "{}"),
                ),
                exchange(
                    "http://h.test/soap",
                    "text/xml",
                    &envelope,
                    ("text/xml", "<a/>"),
                ),
                exchange(
                    "http://h.test/events",
                    json,
                    "{}",
                    (
                        "text/event-stream; charset=utf-8",
                        ": debut\r\nevent: tick\r\ndata: 1\r\ndata: 2\r\n\r\ndata: {\"a\":1}\n\n",
                    ),
                ),
                exchange(
                    "http://h.test/batch",
                    json,
                    r#"[{"query":"{a}"}]"#,
                    (json, "{}"),
                ),
            ],
            "1.0",
        );
        assert!(har.contains("s3cret"));
        let mut n = 0;
        let mut ids = || {
            n += 1;
            format!("id{n}")
        };
        let out = import(&Input::new("trace.har", har.as_str()), &mut ids).unwrap();
        let [
            ImportItem::Graphql(graphql),
            ImportItem::Soap(soap),
            ImportItem::Live(sse),
            ImportItem::Request { .. },
        ] = out.items.as_slice()
        else {
            panic!("{:?}", out.items)
        };
        assert_eq!(graphql.operation_name.as_deref(), Some("Q"));
        assert_eq!(graphql.graphql.query, "query Q { a }");
        assert_eq!(soap.envelope, envelope);
        let live::Live::Sse(sse) = sse.as_ref() else {
            panic!("{sse:?}")
        };
        let events: Vec<_> = sse
            .messages
            .iter()
            .map(|m| (m.name.as_deref().unwrap(), m.content.as_deref().unwrap()))
            .collect();
        assert_eq!(events, [("tick", "1\n2"), ("event-2", "{\"a\":1}")]);
        for headers in [&graphql.headers, &soap.headers, &sse.headers] {
            assert_eq!(
                headers[0].value.as_deref(),
                Some("Bearer {{authorization}}")
            );
        }
        assert_eq!(out.requests(), 4);
        assert_eq!(out.environments[0].variables[0].value, None);
        assert_eq!(out.secrets.len(), 1);
        assert_eq!(out.secrets[0].value, "s3cret");
    }

    #[test]
    fn examples_do_not_repeat_credentials() {
        let har = export(
            &[Exchange {
                method: "GET".into(),
                url: "http://h.test/me".into(),
                request_headers: vec![("Authorization".into(), "Bearer s3cret".into())],
                status: 200,
                response_headers: vec![("Set-Cookie".into(), "sid=abc123; Path=/".into())],
                response_body: Some((
                    "application/json".into(),
                    r#"{"token":"s3cret","n":1}"#.into(),
                    false,
                )),
                ..Exchange::default()
            }],
            "1.0",
        );
        let mut ids = || "id".to_owned();
        let out = import(&Input::new("trace.har", har.as_str()), &mut ids).unwrap();
        let [ImportItem::Request { examples, .. }] = out.items.as_slice() else {
            panic!("{:?}", out.items)
        };
        let response = &examples[0].response;
        assert_eq!(response.body.as_deref(), Some(r#"{"token":"••••","n":1}"#));
        assert_eq!(
            response.headers[0].value.as_deref(),
            Some("sid=••••; Path=/")
        );
    }
}
