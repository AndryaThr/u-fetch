//! Requêtes LLM (plan 50) : adresse, en-têtes et body JSON selon le fournisseur.
//! La réponse est lue par `uf_exec::llm`.

use serde_json::{Map, Value, json};
use uf_model::CoreError;
use uf_model::auth::{ApiKeyIn, AuthConfig};
use uf_model::protocol::{LlmMessage, LlmProvider, LlmRequest, LlmRole, LlmTool};

use crate::exec::llm::{LlmSend, estimate};
use crate::settings::to_json;

/// Délai d'une réponse quand personne n'en a choisi : un modèle peut réfléchir
/// longtemps.
pub(crate) const TIMEOUT_MS: u64 = 10 * 60 * 1000;

/// Limite envoyée à Anthropic, qui en exige une.
const ANTHROPIC_MAX_TOKENS: u32 = 16_000;
/// Version de l'API d'Anthropic, et la précédente : la nouvelle refuse les
/// réglages d'échantillonnage.
const ANTHROPIC_VERSION: &str = "2026-10-21";
const ANTHROPIC_VERSION_SAMPLING: &str = "2023-06-01";

/// Ce qui reste à faire une fois les variables rendues.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LlmWire {
    provider: LlmProvider,
    pub(crate) send: LlmSend,
}

/// Requête HTTP d'un fichier LLM, variables non rendues.
pub(crate) struct Outline {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
    pub wire: LlmWire,
}

pub(crate) fn outline(request: &LlmRequest) -> Outline {
    let url = request.url.as_deref().unwrap_or_default().trim();
    let url = if url.is_empty() {
        address(request.provider, default_base(request.provider))
    } else {
        url.to_owned()
    };
    let body = body(request, &url);
    let mut headers = vec![("Content-Type", "application/json".to_owned())];
    if request.provider == LlmProvider::Anthropic {
        let sampled = ["temperature", "top_p", "top_k"]
            .into_iter()
            .any(|key| body.get(key).is_some());
        let version = if sampled {
            ANTHROPIC_VERSION_SAMPLING
        } else {
            ANTHROPIC_VERSION
        };
        headers.push(("anthropic-version", version.to_owned()));
    }
    Outline {
        url,
        headers,
        body: body.to_string(),
        wire: LlmWire {
            provider: request.provider,
            send: LlmSend {
                input_estimate: 0,
                pricing: request
                    .pricing
                    .as_ref()
                    .map(|p| (p.input_per_mtok, p.output_per_mtok)),
            },
        },
    }
}

/// Anthropic attend sa clé dans `x-api-key` ; un préfixe explicite garde le jeton
/// dans `Authorization`.
pub(crate) fn auth(provider: LlmProvider, auth: AuthConfig) -> AuthConfig {
    match auth {
        AuthConfig::Bearer {
            token,
            prefix: None,
        } if provider == LlmProvider::Anthropic => AuthConfig::ApiKey {
            key: "x-api-key".to_owned(),
            value: token,
            place: ApiKeyIn::Header,
        },
        other => other,
    }
}

impl LlmWire {
    /// Rend les variables du body dans ses chaînes : une valeur peut contenir des
    /// guillemets ou des retours à la ligne. Un script a pu réécrire ce body.
    pub(crate) fn render(
        &mut self,
        body: &str,
        render: &dyn Fn(&str) -> Result<String, CoreError>,
    ) -> Result<String, CoreError> {
        let Ok(mut value) = serde_json::from_str::<Value>(body) else {
            let text = render(body)?;
            self.send.input_estimate = estimate(&text);
            return Ok(text);
        };
        render_strings(&mut value, render)?;
        let mut sent = 0;
        for key in ["system", "instructions", "messages", "input", "tools"] {
            sent += value.get(key).map_or(0, characters);
        }
        self.send.input_estimate = u32::try_from(sent.div_ceil(4)).unwrap_or(u32::MAX);
        Ok(value.to_string())
    }

    /// Adresse complète d'après une adresse de base.
    pub(crate) fn address(&self, url: &str) -> String {
        address(self.provider, url)
    }
}

fn render_strings(
    value: &mut Value,
    render: &dyn Fn(&str) -> Result<String, CoreError>,
) -> Result<(), CoreError> {
    match value {
        Value::String(text) => *text = render(text)?,
        Value::Array(items) => {
            for item in items {
                render_strings(item, render)?;
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                render_strings(item, render)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn characters(value: &Value) -> usize {
    match value {
        Value::String(text) => text.chars().count(),
        Value::Array(items) => items.iter().map(characters).sum(),
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| key.len() + characters(value))
            .sum(),
        _ => 0,
    }
}

fn default_base(provider: LlmProvider) -> &'static str {
    match provider {
        LlmProvider::Openai => "https://api.openai.com/v1",
        LlmProvider::Anthropic => "https://api.anthropic.com",
        LlmProvider::Ollama => "http://localhost:11434",
        LlmProvider::Compatible => "",
    }
}

/// Complète une adresse de base ; une adresse déjà complète est gardée.
fn address(provider: LlmProvider, url: &str) -> String {
    let (base, query) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
    let base = base.trim_end_matches('/');
    if base.is_empty() {
        return url.to_owned();
    }
    let ends = |suffix: &str| base.ends_with(suffix);
    let bare = !base
        .split_once("://")
        .map_or(base, |(_, rest)| rest)
        .contains('/');
    let missing = match provider {
        LlmProvider::Openai | LlmProvider::Compatible => {
            if ends("/chat/completions") || ends("/responses") {
                ""
            } else if bare {
                "/v1/chat/completions"
            } else {
                "/chat/completions"
            }
        }
        LlmProvider::Anthropic if ends("/messages") => "",
        LlmProvider::Anthropic if ends("/v1") => "/messages",
        LlmProvider::Anthropic => "/v1/messages",
        LlmProvider::Ollama if ends("/api/chat") => "",
        LlmProvider::Ollama if ends("/api") => "/chat",
        LlmProvider::Ollama => "/api/chat",
    };
    format!("{base}{missing}{query}")
}

/// Body JSON, clés dans un ordre stable, sans les champs vides.
fn body(request: &LlmRequest, url: &str) -> Value {
    let path = &url[..url.find(['?', '#']).unwrap_or(url.len())];
    let responses = matches!(
        request.provider,
        LlmProvider::Openai | LlmProvider::Compatible
    ) && path.trim_end_matches('/').ends_with("/responses");
    let system = request.system.as_deref().filter(|s| !s.trim().is_empty());
    let params = request.params.as_ref();
    let stream = params.is_none_or(|p| p.stream);
    let max_tokens = params.and_then(|p| p.max_tokens);
    let temperature = params.and_then(|p| p.temperature);
    let top_p = params.and_then(|p| p.top_p);

    let mut out = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            out.insert(key.to_owned(), value);
        }
    };
    put("model", Some(json!(request.model)));
    let tools = |tool: fn(&LlmTool) -> Value| {
        (!request.tools.is_empty()).then(|| request.tools.iter().map(tool).collect::<Value>())
    };
    match request.provider {
        LlmProvider::Anthropic => {
            // Les consignes placées en tête vont avec `system`.
            let leading = request
                .messages
                .iter()
                .take_while(|m| m.role == LlmRole::System)
                .count();
            let (head, rest) = request.messages.split_at(leading);
            let system: Vec<&str> = system
                .into_iter()
                .chain(head.iter().map(|m| m.content.as_str()))
                .collect();
            put(
                "max_tokens",
                Some(json!(max_tokens.unwrap_or(ANTHROPIC_MAX_TOKENS))),
            );
            put(
                "system",
                (!system.is_empty()).then(|| json!(system.join("\n\n"))),
            );
            put(
                "messages",
                Some(rest.iter().map(anthropic_message).collect()),
            );
            put(
                "tools",
                tools(|tool| {
                    let mut out = described(tool);
                    out.insert("input_schema".to_owned(), schema(tool));
                    Value::Object(out)
                }),
            );
            put("temperature", temperature.map(|n| json!(n)));
            put("top_p", top_p.map(|n| json!(n)));
            put("stream", stream.then_some(json!(true)));
        }
        LlmProvider::Ollama => {
            put("messages", Some(messages(system, request, ollama_message)));
            put("tools", tools(function_tool));
            // Un flux par défaut, chez Ollama.
            put("stream", Some(json!(stream)));
            let mut options = Map::new();
            for (key, value) in [
                ("temperature", temperature.map(|n| json!(n))),
                ("top_p", top_p.map(|n| json!(n))),
                ("num_predict", max_tokens.map(|n| json!(n))),
            ] {
                options.extend(value.map(|value| (key.to_owned(), value)));
            }
            put(
                "options",
                (!options.is_empty()).then_some(Value::Object(options)),
            );
        }
        LlmProvider::Openai | LlmProvider::Compatible if responses => {
            put("instructions", system.map(|text| json!(text)));
            put(
                "input",
                Some(request.messages.iter().flat_map(input_items).collect()),
            );
            put(
                "tools",
                tools(|tool| {
                    let mut out = described(tool);
                    out.insert("type".to_owned(), json!("function"));
                    out.insert("parameters".to_owned(), schema(tool));
                    Value::Object(out)
                }),
            );
            put("temperature", temperature.map(|n| json!(n)));
            put("top_p", top_p.map(|n| json!(n)));
            put("max_output_tokens", max_tokens.map(|n| json!(n)));
            put("stream", stream.then_some(json!(true)));
        }
        LlmProvider::Openai | LlmProvider::Compatible => {
            let openai = request.provider == LlmProvider::Openai;
            put("messages", Some(messages(system, request, chat_message)));
            put("tools", tools(function_tool));
            put("temperature", temperature.map(|n| json!(n)));
            put("top_p", top_p.map(|n| json!(n)));
            // OpenAI a renommé ce champ ; ses équivalents gardent l'ancien nom.
            let limit = if openai {
                "max_completion_tokens"
            } else {
                "max_tokens"
            };
            put(limit, max_tokens.map(|n| json!(n)));
            put("stream", stream.then_some(json!(true)));
            // Pas toujours accepté ailleurs ; `params.stream_options` l'ajoute.
            put(
                "stream_options",
                (openai && stream).then(|| json!({ "include_usage": true })),
            );
        }
    }
    // Paramètres propres au fournisseur, écrits tels quels dans `params`.
    if let Some(params) = params {
        for (key, node) in &params.extra.0 {
            match (out.get_mut(key), to_json(node)) {
                (Some(Value::Object(known)), Value::Object(more)) => known.extend(more),
                (_, value) => {
                    out.insert(key.clone(), value);
                }
            }
        }
    }
    Value::Object(out)
}

fn described(tool: &LlmTool) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("name".to_owned(), json!(tool.name));
    if let Some(description) = &tool.description {
        out.insert("description".to_owned(), json!(description));
    }
    out
}

fn schema(tool: &LlmTool) -> Value {
    tool.input_schema.as_ref().map_or_else(
        || json!({ "type": "object", "properties": {} }),
        |schema| to_json(&schema.0),
    )
}

fn function_tool(tool: &LlmTool) -> Value {
    let mut function = described(tool);
    function.insert("parameters".to_owned(), schema(tool));
    json!({ "type": "function", "function": function })
}

fn messages(system: Option<&str>, request: &LlmRequest, one: fn(&LlmMessage) -> Value) -> Value {
    system
        .map(|text| json!({ "role": "system", "content": text }))
        .into_iter()
        .chain(request.messages.iter().map(one))
        .collect()
}

/// Arguments en objet ; un texte qui n'est pas du JSON reste un texte.
fn parsed(arguments: &str) -> Value {
    if arguments.trim().is_empty() {
        return json!({});
    }
    serde_json::from_str(arguments).unwrap_or_else(|_| json!(arguments))
}

fn chat_message(message: &LlmMessage) -> Value {
    let mut out = json!({ "role": message.role.as_str(), "content": message.content });
    if !message.tool_calls.is_empty() {
        if message.content.is_empty() {
            out["content"] = Value::Null;
        }
        out["tool_calls"] = message
            .tool_calls
            .iter()
            .map(|call| {
                json!({
                    "id": call.id,
                    "type": "function",
                    "function": { "name": call.name, "arguments": call.arguments },
                })
            })
            .collect();
    }
    if let Some(id) = &message.tool_call_id {
        out["tool_call_id"] = json!(id);
    }
    out
}

fn ollama_message(message: &LlmMessage) -> Value {
    let mut out = json!({ "role": message.role.as_str(), "content": message.content });
    if !message.tool_calls.is_empty() {
        out["tool_calls"] = message
            .tool_calls
            .iter()
            .map(|call| {
                json!({ "function": { "name": call.name, "arguments": parsed(&call.arguments) } })
            })
            .collect();
    }
    out
}

fn anthropic_message(message: &LlmMessage) -> Value {
    if message.role == LlmRole::Tool {
        return json!({ "role": "user", "content": [{
            "type": "tool_result",
            "tool_use_id": message.tool_call_id.as_deref().unwrap_or_default(),
            "content": message.content,
        }] });
    }
    if message.tool_calls.is_empty() {
        return json!({ "role": message.role.as_str(), "content": message.content });
    }
    let text =
        (!message.content.is_empty()).then(|| json!({ "type": "text", "text": message.content }));
    let calls = message.tool_calls.iter().map(|call| {
        json!({
            "type": "tool_use",
            "id": call.id,
            "name": call.name,
            "input": parsed(&call.arguments),
        })
    });
    json!({
        "role": message.role.as_str(),
        "content": text.into_iter().chain(calls).collect::<Value>(),
    })
}

/// Éléments `input` d'OpenAI Responses.
fn input_items(message: &LlmMessage) -> Vec<Value> {
    if message.role == LlmRole::Tool {
        return vec![json!({
            "type": "function_call_output",
            "call_id": message.tool_call_id.as_deref().unwrap_or_default(),
            "output": message.content,
        })];
    }
    let mut out = Vec::new();
    if !message.content.is_empty() || message.tool_calls.is_empty() {
        out.push(json!({ "role": message.role.as_str(), "content": message.content }));
    }
    out.extend(message.tool_calls.iter().map(|call| {
        json!({
            "type": "function_call",
            "call_id": call.id,
            "name": call.name,
            "arguments": call.arguments,
        })
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_store::file::{Item, Kind};

    fn request(provider: &str, rest: &str) -> LlmRequest {
        let text = format!("format: 1\nid: L\nname: L\nprovider: {provider}\nmodel: m\n{rest}");
        let node = uf_store::yaml::parse(&text).unwrap();
        let Item::Llm(request) = Item::from_node(Kind::Llm, node.root).unwrap() else {
            unreachable!()
        };
        request
    }

    const TALK: &str = r#"params: { temperature: 0.5, maxTokens: 9, seed: 7 }
system: Sois bref.
messages:
  - { role: user, content: Salut }
  - role: assistant
    content: ""
    toolCalls:
      - { id: c1, name: meteo, arguments: '{"ville":"Lyon"}' }
  - { role: tool, content: "18", toolCallId: c1 }
tools:
  - { name: meteo, description: Le temps, inputSchema: { type: object } }
"#;

    #[test]
    fn addresses_are_completed_once() {
        use LlmProvider::{Anthropic, Compatible, Ollama, Openai};
        for (provider, url, wanted) in [
            (
                Openai,
                "https://api.openai.com/v1",
                "https://api.openai.com/v1/chat/completions",
            ),
            (Openai, "https://h/v1/responses", "https://h/v1/responses"),
            (
                Compatible,
                "http://localhost:1234",
                "http://localhost:1234/v1/chat/completions",
            ),
            (
                Compatible,
                "https://h/openai/?v=1",
                "https://h/openai/chat/completions?v=1",
            ),
            (
                Anthropic,
                "https://api.anthropic.com",
                "https://api.anthropic.com/v1/messages",
            ),
            (Anthropic, "https://h/v1/", "https://h/v1/messages"),
            (Anthropic, "https://h/v1/messages", "https://h/v1/messages"),
            (
                Ollama,
                "http://localhost:11434/",
                "http://localhost:11434/api/chat",
            ),
            (Ollama, "http://h/api/chat", "http://h/api/chat"),
            (Compatible, "", ""),
        ] {
            assert_eq!(address(provider, url), wanted);
        }
    }

    #[test]
    fn openai_body() {
        let out = outline(&request("openai", TALK));
        assert_eq!(out.url, "https://api.openai.com/v1/chat/completions");
        let body: Value = serde_json::from_str(&out.body).unwrap();
        assert_eq!(
            body,
            json!({
                "model": "m",
                "messages": [
                    { "role": "system", "content": "Sois bref." },
                    { "role": "user", "content": "Salut" },
                    { "role": "assistant", "content": null, "tool_calls": [{
                        "id": "c1", "type": "function",
                        "function": { "name": "meteo", "arguments": "{\"ville\":\"Lyon\"}" },
                    }] },
                    { "role": "tool", "content": "18", "tool_call_id": "c1" },
                ],
                "tools": [{ "type": "function", "function": {
                    "name": "meteo", "description": "Le temps", "parameters": { "type": "object" },
                } }],
                "temperature": 0.5,
                "max_completion_tokens": 9,
                "stream": true,
                "stream_options": { "include_usage": true },
                "seed": 7,
            })
        );
    }

    #[test]
    fn responses_body() {
        let out = outline(&request(
            "openai",
            &format!("url: \"{{{{base}}}}/responses\"\n{TALK}"),
        ));
        let body: Value = serde_json::from_str(&out.body).unwrap();
        assert_eq!(body["instructions"], "Sois bref.");
        assert_eq!(body["max_output_tokens"], 9);
        assert_eq!(body["input"][1]["type"], "function_call");
        assert_eq!(
            body["input"][2],
            json!({ "type": "function_call_output", "call_id": "c1", "output": "18" })
        );
        assert_eq!(body["tools"][0]["parameters"], json!({ "type": "object" }));
    }

    #[test]
    fn anthropic_body_and_version() {
        let out = outline(&request("anthropic", TALK));
        let body: Value = serde_json::from_str(&out.body).unwrap();
        assert_eq!(body["system"], "Sois bref.");
        assert_eq!(body["max_tokens"], 9);
        assert_eq!(
            body["messages"],
            json!([
                { "role": "user", "content": "Salut" },
                { "role": "assistant", "content": [{
                    "type": "tool_use", "id": "c1", "name": "meteo", "input": { "ville": "Lyon" },
                }] },
                { "role": "user", "content": [{
                    "type": "tool_result", "tool_use_id": "c1", "content": "18",
                }] },
            ])
        );
        assert_eq!(
            body["tools"][0]["input_schema"],
            json!({ "type": "object" })
        );
        // La version récente de l'API refuse `temperature`.
        assert_eq!(out.headers[1], ("anthropic-version", "2023-06-01".into()));
        let plain = outline(&request("anthropic", ""));
        assert_eq!(plain.headers[1], ("anthropic-version", "2026-10-21".into()));
        assert!(plain.body.contains("\"max_tokens\":16000"));
    }

    #[test]
    fn ollama_body() {
        let out = outline(&request(
            "ollama",
            "params: { stream: false, topP: 1, options: { seed: 3 } }\n",
        ));
        let body: Value = serde_json::from_str(&out.body).unwrap();
        assert_eq!(
            body,
            json!({ "model": "m", "messages": [], "stream": false, "options": { "top_p": 1.0, "seed": 3 } })
        );
    }

    #[test]
    fn variables_are_rendered_inside_the_json_strings() {
        let mut out = outline(&request(
            "openai",
            "messages:\n  - { role: user, content: \"{{texte}}\" }\n",
        ));
        let body = out
            .wire
            .render(&out.body, &|text| {
                Ok(text.replace("{{texte}}", "\"a\"\n{b}"))
            })
            .unwrap();
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["messages"][0]["content"], "\"a\"\n{b}");
        assert!(out.wire.send.input_estimate > 0);
    }

    #[test]
    fn anthropic_keys_go_to_their_own_header() {
        let bearer = |prefix: Option<&str>| AuthConfig::Bearer {
            token: "k".into(),
            prefix: prefix.map(str::to_owned),
        };
        assert!(matches!(
            auth(LlmProvider::Anthropic, bearer(None)),
            AuthConfig::ApiKey { key, .. } if key == "x-api-key"
        ));
        assert_eq!(
            auth(LlmProvider::Anthropic, bearer(Some("Bearer"))),
            bearer(Some("Bearer"))
        );
        assert_eq!(auth(LlmProvider::Openai, bearer(None)), bearer(None));
    }
}
