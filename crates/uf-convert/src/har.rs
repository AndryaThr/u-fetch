//! HAR 1.2 (plan 22) : entrées → requêtes (la réponse devient un exemple) ;
//! export d'échanges (historique) en HAR.

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::collection::{Body, BodyType, Example, ExampleResponse, FormField, KeyValue};
use uf_model::node::Map;

use crate::ir::{
    Format, Ids, Import, ImportItem, Input, body_type_for, invalid, kv, request, text_body,
};
use crate::live;

const FORMAT: &str = "har";

/// En-têtes recalculés à l'envoi (non importés).
const COMPUTED: &[&str] = &["content-length", "host", "connection"];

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
fn websocket(url: &str, request: &Value, frames: &[Value], ids: Ids<'_>, out: &mut Import) {
    let all = headers(request.get("headers"));
    let protocols = crate::common::header(&all, "sec-websocket-protocol").unwrap_or_default();
    let protocols: Vec<&str> = protocols
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let kept: Vec<KeyValue> = all
        .iter()
        .filter(|h| !HANDSHAKE.contains(&h.name.to_ascii_lowercase().as_str()))
        .cloned()
        .collect();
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
            websocket(&url, &req, frames, ids, &mut out);
            continue;
        }
        let mut request = request(ids(), name_of(&method, &url), &method, url);
        request.headers = headers(req.get("headers"));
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
            json!({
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
            })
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
}
