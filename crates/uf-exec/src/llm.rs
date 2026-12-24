//! Lecture des réponses d'un modèle de langage (plan 50) : texte, appels d'outils
//! et tokens, réunis au fil de l'eau.
//!
//! Le format est reconnu à sa forme, jamais au fournisseur choisi : OpenAI (Chat
//! Completions et Responses), Anthropic (Messages), Ollama, et leurs équivalents.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::realtime::sse::{SseEvent, SseParser};

/// Ce que l'envoi sait d'avance, pour compléter la réponse.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LlmSend {
    /// Tokens envoyés, estimés : utilisés si le serveur n'en dit rien.
    pub input_estimate: u32,
    /// Prix par million de tokens : entrée, sortie.
    pub pricing: Option<(f64, f64)>,
}

/// Outil que le modèle demande d'appeler ; jamais exécuté.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LlmCall {
    pub id: String,
    pub name: String,
    /// Arguments, en JSON.
    pub arguments: String,
}

/// Réponse réunie d'un modèle.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LlmReply {
    pub text: String,
    /// Raisonnement, si le serveur le montre.
    pub reasoning: String,
    pub calls: Vec<LlmCall>,
    /// Modèle qui a répondu.
    pub model: Option<String>,
    /// Raison de l'arrêt, telle que donnée par le serveur.
    pub stop: Option<String>,
    /// Erreur donnée dans la réponse ou au milieu du flux.
    pub error: Option<String>,
    pub input_tokens: u32,
    pub output_tokens: u32,
    /// Au moins un des deux comptes est estimé.
    pub estimated: bool,
    /// Coût d'après les prix du fichier.
    pub cost: Option<f64>,
}

/// Estimation grossière, faute de compte exact : quatre caractères par token.
pub fn estimate(text: &str) -> u32 {
    u32::try_from(text.chars().count().div_ceil(4)).unwrap_or(u32::MAX)
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

/// Arguments donnés en texte JSON (OpenAI) ou en objet (Anthropic, Ollama).
fn arguments(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(map)) if map.is_empty() => String::new(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Assemble une réponse, événement après événement.
#[derive(Debug, Default)]
pub(crate) struct LlmReader {
    reply: LlmReply,
    /// Appels par position dans la réponse.
    calls: BTreeMap<u64, LlmCall>,
    input: Option<u32>,
    output: Option<u32>,
}

impl LlmReader {
    /// Lit un événement du flux ; renvoie le texte qu'il ajoute.
    pub fn push(&mut self, data: &str) -> String {
        let before = self.reply.text.len();
        if let Ok(value) = serde_json::from_str(data) {
            self.read(&value);
        }
        self.reply.text[before..].to_owned()
    }

    fn known(&self) -> bool {
        let reply = &self.reply;
        !reply.text.is_empty()
            || !reply.reasoning.is_empty()
            || !self.calls.is_empty()
            || reply.stop.is_some()
            || reply.error.is_some()
            || self.output.is_some()
    }

    /// Réponse complète ; `body` : lu si rien n'est venu au fil de l'eau. `None` :
    /// ce n'est pas la réponse d'un modèle.
    pub fn finish(
        mut self,
        body: impl FnOnce() -> Option<Vec<u8>>,
        send: LlmSend,
    ) -> Option<LlmReply> {
        if !self.known() {
            self.body(&body()?);
        }
        if !self.known() {
            return None;
        }
        let mut reply = self.reply;
        reply.calls = self.calls.into_values().collect();
        for call in &mut reply.calls {
            if call.arguments.is_empty() {
                call.arguments.push_str("{}");
            }
        }
        // Une erreur n'a rien consommé qu'on sache estimer.
        if reply.error.is_none() || self.output.is_some() {
            reply.estimated = self.input.is_none() || self.output.is_none();
            reply.input_tokens = self.input.unwrap_or(send.input_estimate);
            reply.output_tokens = self.output.unwrap_or_else(|| {
                let calls: u32 = reply
                    .calls
                    .iter()
                    .map(|call| estimate(&call.name) + estimate(&call.arguments))
                    .sum();
                estimate(&reply.text) + estimate(&reply.reasoning) + calls
            });
            reply.cost = send.pricing.map(|(input, output)| {
                (f64::from(reply.input_tokens) * input + f64::from(reply.output_tokens) * output)
                    / 1e6
            });
        }
        Some(reply)
    }

    /// Réponse en une fois, ou flux qui n'a pas pu être lu en route (compressé).
    fn body(&mut self, bytes: &[u8]) {
        if let Ok(value) = serde_json::from_slice(bytes) {
            return self.read(&value);
        }
        let mut parser = SseParser::default();
        for event in parser.push(bytes) {
            if let SseEvent::Message { data, .. } = event {
                self.push(&data);
            }
        }
        if !self.known() {
            for line in String::from_utf8_lossy(bytes).lines() {
                self.push(line);
            }
        }
    }

    fn read(&mut self, value: &Value) {
        if let Some(error) = value.get("error").filter(|error| !error.is_null()) {
            let message = text(error, "message").or(error.as_str());
            self.reply.error = Some(message.map_or_else(|| error.to_string(), str::to_owned));
            return;
        }
        if let Some(model) = text(value, "model").filter(|model| !model.is_empty()) {
            self.reply.model = Some(model.to_owned());
        }
        if let Some(usage) = value.get("usage") {
            self.usage(usage);
        }
        match text(value, "type") {
            Some("error") => {
                self.reply.error = Some(text(value, "message").unwrap_or("error").to_owned());
            }
            Some("message_start") => {
                if let Some(message) = value.get("message") {
                    self.read(message);
                }
            }
            // Anthropic, en une fois.
            Some("message") => {
                self.stop(text(value, "stop_reason"));
                for (at, block) in items(value, "content").enumerate() {
                    self.block(at as u64, block);
                }
            }
            Some("content_block_start") => {
                if let Some(block) = value.get("content_block") {
                    self.block(index(value, "index"), block);
                }
            }
            Some("content_block_delta") => {
                let Some(delta) = value.get("delta") else {
                    return;
                };
                self.reply.text += text(delta, "text").unwrap_or_default();
                self.reply.reasoning += text(delta, "thinking").unwrap_or_default();
                if let Some(json) = text(delta, "partial_json") {
                    self.call(index(value, "index")).arguments += json;
                }
            }
            Some("message_delta") => {
                self.stop(value.get("delta").and_then(|d| text(d, "stop_reason")));
            }
            Some(kind) if kind.starts_with("response.") => self.response_event(kind, value),
            _ if text(value, "object") == Some("response") => self.response(value),
            _ => self.message(value),
        }
    }

    /// OpenAI Chat Completions et ses équivalents, ou Ollama.
    fn message(&mut self, value: &Value) {
        // Un seul choix est demandé ; les autres éventuels restent dans le body.
        let choice = items(value, "choices").find(|choice| index(choice, "index") == 0);
        if let Some(choice) = choice {
            self.stop(text(choice, "finish_reason"));
        }
        self.stop(text(value, "done_reason"));
        let Some(message) = choice
            .unwrap_or(value)
            .get("delta")
            .or_else(|| choice.unwrap_or(value).get("message"))
        else {
            return self.usage(value);
        };
        for key in ["content", "refusal"] {
            self.reply.text += text(message, key).unwrap_or_default();
        }
        let reasoning = ["reasoning_content", "reasoning", "thinking"]
            .into_iter()
            .find_map(|key| text(message, key));
        self.reply.reasoning += reasoning.unwrap_or_default();
        for (at, call) in items(message, "tool_calls").enumerate() {
            // Ollama ne numérote pas ses appels, et peut les donner un par un.
            let at = match call.get("index").and_then(Value::as_u64) {
                Some(at) => at,
                None if choice.is_none() => self.calls.len() as u64,
                None => at as u64,
            };
            let function = call.get("function").unwrap_or(call);
            let known = self.call(at);
            if let Some(id) = text(call, "id").filter(|id| !id.is_empty()) {
                known.id = id.to_owned();
            }
            if let Some(name) = text(function, "name").filter(|name| !name.is_empty()) {
                known.name = name.to_owned();
            }
            known.arguments += &arguments(function.get("arguments"));
        }
        self.usage(value);
    }

    /// Bloc du contenu d'une réponse Anthropic.
    fn block(&mut self, at: u64, block: &Value) {
        match text(block, "type") {
            Some("text") => self.reply.text += text(block, "text").unwrap_or_default(),
            Some("thinking") => {
                self.reply.reasoning += text(block, "thinking").unwrap_or_default();
            }
            Some("tool_use") => {
                *self.call(at) = LlmCall {
                    id: text(block, "id").unwrap_or_default().to_owned(),
                    name: text(block, "name").unwrap_or_default().to_owned(),
                    arguments: arguments(block.get("input")),
                };
            }
            _ => {}
        }
    }

    /// Événement du flux OpenAI Responses.
    fn response_event(&mut self, kind: &str, value: &Value) {
        let delta = text(value, "delta").unwrap_or_default();
        match kind {
            "response.output_text.delta" | "response.refusal.delta" => self.reply.text += delta,
            "response.reasoning_text.delta" | "response.reasoning_summary_text.delta" => {
                self.reply.reasoning += delta;
            }
            "response.output_item.added" => {
                if let Some(item) = value.get("item") {
                    self.function_call(index(value, "output_index"), item);
                }
            }
            "response.function_call_arguments.delta" => {
                self.call(index(value, "output_index")).arguments += delta;
            }
            "response.completed" | "response.incomplete" | "response.failed" => {
                if let Some(response) = value.get("response") {
                    self.outcome(response);
                }
            }
            _ => {}
        }
    }

    fn function_call(&mut self, at: u64, item: &Value) {
        if text(item, "type") == Some("function_call") {
            *self.call(at) = LlmCall {
                id: text(item, "call_id").unwrap_or_default().to_owned(),
                name: text(item, "name").unwrap_or_default().to_owned(),
                arguments: arguments(item.get("arguments")),
            };
        }
    }

    /// Fin d'une réponse OpenAI Responses.
    fn outcome(&mut self, response: &Value) {
        self.stop(
            response
                .get("incomplete_details")
                .and_then(|details| text(details, "reason"))
                .or(text(response, "status")),
        );
        if let Some(model) = text(response, "model") {
            self.reply.model = Some(model.to_owned());
        }
        if let Some(usage) = response.get("usage") {
            self.usage(usage);
        }
        if let Some(message) = response.get("error").and_then(|e| text(e, "message")) {
            self.reply.error = Some(message.to_owned());
        }
    }

    /// OpenAI Responses, en une fois.
    fn response(&mut self, value: &Value) {
        self.outcome(value);
        for (at, item) in items(value, "output").enumerate() {
            self.function_call(at as u64, item);
            for part in items(item, "content") {
                for key in ["text", "refusal"] {
                    self.reply.text += text(part, key).unwrap_or_default();
                }
            }
            for part in items(item, "summary") {
                self.reply.reasoning += text(part, "text").unwrap_or_default();
            }
        }
    }

    fn call(&mut self, at: u64) -> &mut LlmCall {
        self.calls.entry(at).or_default()
    }

    fn stop(&mut self, reason: Option<&str>) {
        if let Some(reason) = reason.filter(|reason| !reason.is_empty()) {
            self.reply.stop = Some(reason.to_owned());
        }
    }

    /// Le dernier compte donné gagne : il est cumulé chez tous les fournisseurs.
    fn usage(&mut self, usage: &Value) {
        let count = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| usage.get(key)?.as_u64())
                .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
        };
        if let Some(input) = count(&["prompt_tokens", "input_tokens", "prompt_eval_count"]) {
            // Anthropic compte à part ce qui passe par le cache.
            let cached = ["cache_creation_input_tokens", "cache_read_input_tokens"]
                .into_iter()
                .filter_map(|key| count(&[key]))
                .fold(0, u32::saturating_add);
            self.input = Some(input.saturating_add(cached));
        }
        self.output = count(&["completion_tokens", "output_tokens", "eval_count"]).or(self.output);
    }
}

fn items<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn index(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stream(events: &[Value]) -> LlmReply {
        let mut reader = LlmReader::default();
        let added: String = events.iter().map(|e| reader.push(&e.to_string())).collect();
        let reply = reader.finish(|| None, LlmSend::default()).unwrap();
        assert_eq!(added, reply.text);
        reply
    }

    fn whole(body: &str) -> Option<LlmReply> {
        let send = LlmSend {
            input_estimate: 7,
            pricing: Some((1.0, 10.0)),
        };
        LlmReader::default().finish(|| Some(body.as_bytes().to_vec()), send)
    }

    fn call(id: &str, arguments: &str) -> LlmCall {
        LlmCall {
            id: id.into(),
            name: "meteo".into(),
            arguments: arguments.into(),
        }
    }

    #[test]
    fn openai_stream_joins_text_and_tool_fragments() {
        let choice =
            |delta: Value| json!({ "model": "m", "choices": [{ "index": 0, "delta": delta }] });
        let reply = stream(&[
            choice(json!({ "role": "assistant", "content": "" })),
            choice(json!({ "content": "Bon" })),
            choice(json!({ "content": "jour" })),
            choice(
                json!({ "tool_calls": [{ "index": 0, "id": "c1", "function": { "name": "meteo", "arguments": "" } }] }),
            ),
            choice(
                json!({ "tool_calls": [{ "index": 0, "function": { "arguments": "{\"ville\":" } }] }),
            ),
            choice(
                json!({ "tool_calls": [{ "index": 0, "function": { "arguments": "\"Lyon\"}" } }] }),
            ),
            json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] }),
            json!({ "choices": [], "usage": { "prompt_tokens": 12, "completion_tokens": 3 } }),
        ]);
        assert_eq!(reply.text, "Bonjour");
        assert_eq!(reply.calls, [call("c1", "{\"ville\":\"Lyon\"}")]);
        assert_eq!(reply.stop.as_deref(), Some("tool_calls"));
        assert_eq!((reply.input_tokens, reply.output_tokens), (12, 3));
        assert!(!reply.estimated);
    }

    #[test]
    fn anthropic_stream_counts_the_cache_and_keeps_thinking_apart() {
        let reply = stream(&[
            json!({ "type": "message_start", "message": { "type": "message", "model": "m", "content": [], "usage": { "input_tokens": 5, "cache_read_input_tokens": 100, "output_tokens": 1 } } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "thinking_delta", "thinking": "hum" } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "text_delta", "text": "Oui" } }),
            json!({ "type": "content_block_start", "index": 2, "content_block": { "type": "tool_use", "id": "t", "name": "meteo", "input": {} } }),
            json!({ "type": "content_block_delta", "index": 2, "delta": { "type": "input_json_delta", "partial_json": "{}" } }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" }, "usage": { "output_tokens": 9 } }),
            json!({ "type": "message_stop" }),
        ]);
        assert_eq!(
            (reply.text.as_str(), reply.reasoning.as_str()),
            ("Oui", "hum")
        );
        assert_eq!(reply.calls, [call("t", "{}")]);
        assert_eq!((reply.input_tokens, reply.output_tokens), (105, 9));
        assert_eq!(reply.stop.as_deref(), Some("tool_use"));
    }

    #[test]
    fn ollama_lines_and_responses_events() {
        let reply = stream(&[
            json!({ "model": "l", "message": { "role": "assistant", "content": "Bon" }, "done": false }),
            json!({ "model": "l", "message": { "content": "", "tool_calls": [{ "function": { "name": "meteo", "arguments": { "v": 1 } } }] }, "done": false }),
            json!({ "model": "l", "message": { "content": "" }, "done": true, "done_reason": "stop", "prompt_eval_count": 4, "eval_count": 2 }),
        ]);
        assert_eq!(reply.calls, [call("", "{\"v\":1}")]);
        assert_eq!((reply.input_tokens, reply.output_tokens), (4, 2));

        let reply = stream(&[
            json!({ "type": "response.output_text.delta", "output_index": 0, "delta": "Oui" }),
            json!({ "type": "response.output_item.added", "output_index": 1, "item": { "type": "function_call", "call_id": "c", "name": "meteo", "arguments": "" } }),
            json!({ "type": "response.function_call_arguments.delta", "output_index": 1, "delta": "{}" }),
            json!({ "type": "response.completed", "response": { "status": "completed", "error": null, "usage": { "input_tokens": 3, "output_tokens": 1 } } }),
        ]);
        assert_eq!((reply.text.as_str(), reply.input_tokens), ("Oui", 3));
        assert_eq!(reply.calls, [call("c", "{}")]);
    }

    #[test]
    fn whole_bodies_of_every_provider() {
        for body in [
            json!({ "choices": [{ "index": 0, "message": { "content": "Oui" }, "finish_reason": "stop" }], "usage": { "prompt_tokens": 2, "completion_tokens": 1 } }),
            json!({ "type": "message", "content": [{ "type": "text", "text": "Oui" }], "stop_reason": "end_turn", "usage": { "input_tokens": 2, "output_tokens": 1 } }),
            json!({ "object": "response", "status": "completed", "output": [{ "type": "message", "content": [{ "type": "output_text", "text": "Oui" }] }], "usage": { "input_tokens": 2, "output_tokens": 1 } }),
            json!({ "message": { "content": "Oui" }, "done": true, "done_reason": "stop", "prompt_eval_count": 2, "eval_count": 1 }),
        ] {
            let reply = whole(&body.to_string()).unwrap();
            assert_eq!(
                (reply.text.as_str(), reply.estimated),
                ("Oui", false),
                "{body}"
            );
            assert_eq!((reply.input_tokens, reply.output_tokens), (2, 1), "{body}");
            assert!((reply.cost.unwrap() - 12e-6).abs() < 1e-12);
        }
    }

    #[test]
    fn missing_counts_are_estimated_and_errors_shown() {
        let sse = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Bonjour\"}}]}\n\ndata: [DONE]\n\n";
        let reply = whole(sse).unwrap();
        assert!(reply.estimated);
        assert_eq!((reply.input_tokens, reply.output_tokens), (7, 2));

        for body in [
            r#"{"error":{"message":"clé refusée"}}"#,
            r#"{"type":"error","error":{"type":"x","message":"clé refusée"}}"#,
            r#"{"error":"clé refusée"}"#,
        ] {
            let reply = whole(body).unwrap();
            assert_eq!(reply.error.as_deref(), Some("clé refusée"));
            assert_eq!((reply.input_tokens, reply.cost), (0, None));
        }
        assert_eq!(whole("<html></html>"), None);
        assert_eq!(whole("{}"), None);
    }
}
