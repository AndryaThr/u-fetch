//! Sessions temps réel d'une collection (plan 41) : requête composée comme un
//! envoi HTTP, messages rendus à l'envoi, scripts par événement, corrélation et
//! archive locale. Le réseau est dans [`uf_exec::realtime`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};
use uf_convert::codegen::live::{CodegenEmit, CodegenLive, LiveKind};
use uf_db::LocalDb;
use uf_exec::realtime::{
    BINARY_KEY, Backoff, DEFAULT_LOG_SIZE, DEFAULT_MAX_MESSAGE, Direction, Event,
    GraphqlConnection, GrpcConnection, Handshake, McpConnection, McpProcess, MqttConnection,
    Options, OutMessage, PublishProperties, RealtimeEngine, Session, SessionState, SioConnection,
    SseConnection, StompConnection, StompSubscribe, Transport, Update, Will, WsConnection,
    topic_matches,
};
use uf_exec::{HttpEngine, ResponseMeta};
use uf_model::CoreError;
use uf_model::collection::GraphqlTransport;
use uf_model::protocol::{
    BinaryEncoding, Correlation, McpCall, McpKind, McpRequest, McpTransport, MessageType,
    MqttPublish, MqttSubscription, MqttVersion, OpenAction, RealtimeMessage, RealtimeScripts,
    RealtimeSettings, SioEmit, SioParser, SioTransport, StompSubscription,
};
use uf_script::{Phase, ScriptHost, ScriptJob, ScriptSource, SendRequest, SendResponse};
use uf_store::file::Item;

use crate::history::HistoryPolicy;
use crate::request::render_text;
use crate::runner::{Pipeline, SendContext, identity};
use crate::scripts::ScriptReport;
use crate::secrets::mask;
use crate::send::Exchange;
use crate::settings::{JsonValue, to_json};
use crate::variables::LoadedVariables;

const DEFAULT_ACK: Duration = Duration::from_secs(5);
const DEFAULT_REPLY: Duration = Duration::from_secs(30);

/// Nouvelles d'une session pour l'interface et la ligne de commande.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LiveUpdate {
    State {
        state: SessionState,
        attempt: u32,
        handshake: Option<Box<Handshake>>,
        error: Option<CoreError>,
    },
    Events {
        events: Vec<Event>,
    },
    Script {
        report: ScriptReport,
    },
}

pub type LiveSink = dyn Fn(LiveUpdate) + Send + Sync;

/// Moteurs partagés par toutes les sessions.
#[derive(Debug, Clone)]
pub struct Realtime {
    pub engine: Arc<RealtimeEngine>,
    pub http: Arc<HttpEngine>,
}

/// Message libre composé dans l'interface ou par un script.
#[derive(Debug, Clone, PartialEq)]
pub enum Draft {
    Message(RealtimeMessage),
    Emit(SioEmit),
    Publish(MqttPublish),
    /// Appel à un serveur MCP.
    Call(McpCall),
    Subscribe(MqttSubscription),
    StompSubscribe(StompSubscription),
    /// Accusé STOMP (`true`) ou refus du message de ce numéro.
    Acknowledge(u32, bool),
    /// Filtre à ne plus suivre.
    Unsubscribe(String),
    Ping,
    /// Fin des messages du client (gRPC).
    End,
}

/// Session ouverte depuis un fichier de la collection.
pub struct Live {
    session: Arc<Session>,
    root: PathBuf,
    loaded: Mutex<LoadedVariables>,
    secrets: Vec<String>,
    messages: Vec<RealtimeMessage>,
    emits: Vec<SioEmit>,
    publishes: Vec<MqttPublish>,
    calls: Vec<McpCall>,
    correlation: Option<Correlation>,
    next_id: Mutex<u64>,
    /// Session de l'archive, si elle est gardée.
    archived: Option<f64>,
    /// Scripts pas encore finis, et leur fil.
    pending: Arc<AtomicU32>,
    runner: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Live")
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

fn decode(encoding: Option<BinaryEncoding>, text: &str) -> Result<Vec<u8>, CoreError> {
    use base64::Engine as _;
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let invalid = || CoreError::new("realtime-binary-invalid");
    match encoding.unwrap_or(BinaryEncoding::Base64) {
        BinaryEncoding::Base64 => base64::engine::general_purpose::STANDARD
            .decode(compact)
            .map_err(|_| invalid()),
        BinaryEncoding::Hex => {
            if !compact.len().is_multiple_of(2) || !compact.is_ascii() {
                return Err(invalid());
            }
            (0..compact.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&compact[at..at + 2], 16).map_err(|_| invalid()))
                .collect()
        }
    }
}

/// Rend les variables des textes d'une valeur JSON, clés comprises.
fn render_json(loaded: &LoadedVariables, value: Value) -> Result<Value, CoreError> {
    Ok(match value {
        Value::String(text) => Value::String(render_text(loaded, &text)?),
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| render_json(loaded, item))
                .collect::<Result<_, _>>()?,
        ),
        // Du binaire en base64 n'est pas un modèle.
        Value::Object(map) if map.contains_key(BINARY_KEY) => Value::Object(map),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, item)| Ok((render_text(loaded, &key)?, render_json(loaded, item)?)))
                .collect::<Result<_, CoreError>>()?,
        ),
        other => other,
    })
}

pub(crate) fn json_path(path: &str, text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    match uf_runner::expr::jsonpath(path, &value).ok()?? {
        Value::Null => None,
        found => Some(found.to_string()),
    }
}

impl Draft {
    /// Brouillon de l'interface : `{ kind, value }`, où `kind` est `message`,
    /// `emit`, `publish`, `call`, `subscribe`, `unsubscribe`, `ack`, `nack`, `ping`
    /// ou `end`.
    pub fn from_json(value: &Value) -> Result<Self, CoreError> {
        use uf_model::record::FromNode;
        let node = crate::settings::from_json(&value["value"]);
        match value["kind"].as_str().unwrap_or_default() {
            "ping" => Ok(Draft::Ping),
            "end" => Ok(Draft::End),
            "emit" => Ok(Draft::Emit(SioEmit::from_node(node, "emit")?)),
            "publish" => Ok(Draft::Publish(MqttPublish::from_node(node, "publish")?)),
            "call" => Ok(Draft::Call(McpCall::from_node(node, "call")?)),
            kind @ ("ack" | "nack") => value["value"]
                .as_u64()
                .and_then(|seq| u32::try_from(seq).ok())
                .map(|seq| Draft::Acknowledge(seq, kind == "ack"))
                .ok_or_else(|| CoreError::new("stomp-ack-unknown").arg("message", 0)),
            "subscribe" if value["value"].get("destination").is_some() => Ok(
                Draft::StompSubscribe(StompSubscription::from_node(node, "subscribe")?),
            ),
            "subscribe" => Ok(Draft::Subscribe(MqttSubscription::from_node(
                node,
                "subscribe",
            )?)),
            "unsubscribe" => Ok(Draft::Unsubscribe(
                value["value"].as_str().unwrap_or_default().to_owned(),
            )),
            _ => Ok(Draft::Message(RealtimeMessage::from_node(node, "message")?)),
        }
    }
}

impl Live {
    pub fn session(&self) -> &Arc<Session> {
        &self.session
    }

    /// Identifiant dans l'archive locale.
    pub fn archived(&self) -> Option<f64> {
        self.archived
    }

    /// Message ou émission enregistrés, par leur nom.
    pub fn named(&self, name: &str) -> Result<Draft, CoreError> {
        let message = self
            .messages
            .iter()
            .find(|m| m.name.as_deref() == Some(name));
        if let Some(message) = message {
            return Ok(Draft::Message(message.clone()));
        }
        let publish = self
            .publishes
            .iter()
            .find(|publish| publish.name.as_deref() == Some(name));
        if let Some(publish) = publish {
            return Ok(Draft::Publish(publish.clone()));
        }
        if let Some(call) = self.calls.iter().find(|call| call.name == name) {
            return Ok(Draft::Call(call.clone()));
        }
        self.emits
            .iter()
            .find(|emit| emit.name.as_deref() == Some(name))
            .map(|emit| Draft::Emit(emit.clone()))
            .ok_or_else(|| CoreError::new("realtime-message-unknown").arg("name", name))
    }

    /// Envoie un message enregistré, par son nom.
    pub fn send_named(&self, name: &str) -> Result<u32, CoreError> {
        self.send(&self.named(name)?)
    }

    /// Rend les variables puis envoie ; rend le numéro du message.
    pub fn send(&self, draft: &Draft) -> Result<u32, CoreError> {
        let loaded = lock(&self.loaded).clone();
        self.send_with(&loaded, draft)
    }

    /// Comme [`Live::send`], avec d'autres variables que celles de l'ouverture.
    pub(crate) fn send_with(
        &self,
        loaded: &LoadedVariables,
        draft: &Draft,
    ) -> Result<u32, CoreError> {
        let message = self.compose(loaded, draft)?;
        self.session.send(message)
    }

    /// Scripts et envois de l'ouverture en cours ou en attente.
    pub fn is_busy(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
    }

    /// Valeurs à masquer dans ce qui est écrit.
    pub fn secrets(&self) -> &[String] {
        &self.secrets
    }

    /// Ferme la session et attend ses derniers scripts.
    pub fn finish(&self) {
        self.session.close(1000, "");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !self.session.state().is_over() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Un script qui n'en finit pas est déjà arrêté par sa propre limite.
        if self.session.state().is_over()
            && let Some(thread) = lock(&self.runner).take()
        {
            let _ = thread.join();
        }
    }

    fn compose(&self, loaded: &LoadedVariables, draft: &Draft) -> Result<OutMessage, CoreError> {
        Ok(match draft {
            Draft::Ping => OutMessage::Ping,
            Draft::End => OutMessage::End,
            Draft::Publish(publish) => mqtt_publish(loaded, publish)?,
            Draft::Call(call) => OutMessage::Text(mcp_call(loaded, call)?),
            Draft::Subscribe(wanted) => OutMessage::Subscribe {
                topic: render_text(loaded, &wanted.topic)?,
                qos: qos(wanted.qos)?,
            },
            Draft::StompSubscribe(wanted) => {
                OutMessage::StompSubscribe(stomp_subscribe(loaded, wanted)?)
            }
            Draft::Acknowledge(seq, accept) => OutMessage::Acknowledge {
                seq: *seq,
                accept: *accept,
            },
            Draft::Unsubscribe(topic) => OutMessage::Unsubscribe {
                topic: render_text(loaded, topic)?,
            },
            Draft::Emit(emit) => {
                let args = emit
                    .args
                    .iter()
                    .map(|arg| render_json(loaded, to_json(&arg.0)))
                    .collect::<Result<_, _>>()?;
                let ack = emit.ack.then(|| {
                    emit.ack_timeout_ms
                        .map_or(DEFAULT_ACK, Duration::from_millis)
                });
                OutMessage::Emit {
                    event: render_text(loaded, &emit.event)?,
                    args,
                    ack,
                }
            }
            Draft::Message(message) => {
                let content = self.content(loaded, message)?;
                let Some(destination) = &message.destination else {
                    return Ok(content);
                };
                OutMessage::Publish {
                    topic: render_text(loaded, destination)?,
                    payload: match content {
                        OutMessage::Binary(bytes) => bytes,
                        OutMessage::Text(text) => text.into_bytes(),
                        _ => Vec::new(),
                    },
                    qos: 0,
                    retain: false,
                    properties: PublishProperties {
                        content_type: match message.kind {
                            MessageType::Json => Some("application/json".into()),
                            MessageType::Xml => Some("application/xml".into()),
                            _ => None,
                        },
                        user: pairs(loaded, &message.headers)?,
                        ..PublishProperties::default()
                    },
                }
            }
        })
    }

    /// Contenu d'un message, variables rendues.
    fn content(
        &self,
        loaded: &LoadedVariables,
        message: &RealtimeMessage,
    ) -> Result<OutMessage, CoreError> {
        let binary = message.kind == MessageType::Binary;
        if let Some(src) = &message.src {
            let src = render_text(loaded, src)?;
            let path = crate::request::collection_file(&self.root, &src)?;
            let bytes = std::fs::read(&path).map_err(|e| {
                CoreError::new("http-body-file")
                    .arg("path", src.as_str())
                    .arg("message", e.to_string())
            })?;
            return match String::from_utf8(bytes) {
                Ok(text) if !binary => Ok(OutMessage::Text(text)),
                Ok(text) => Ok(OutMessage::Binary(text.into_bytes())),
                Err(error) => Ok(OutMessage::Binary(error.into_bytes())),
            };
        }
        let text = render_text(loaded, message.content.as_deref().unwrap_or_default())?;
        Ok(if binary {
            OutMessage::Binary(decode(message.encoding, &text)?)
        } else {
            OutMessage::Text(self.numbered(text))
        })
    }

    /// JSON-RPC : numérote un appel qui n'a pas d'`id`.
    fn numbered(&self, text: String) -> String {
        if !self.correlation.as_ref().is_some_and(|c| c.json_rpc) {
            return text;
        }
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(mut call))
                if call.contains_key("method") && !call.contains_key("id") =>
            {
                let mut next = lock(&self.next_id);
                *next += 1;
                call.entry("jsonrpc").or_insert_with(|| json!("2.0"));
                call.insert("id".into(), json!(*next));
                Value::Object(call).to_string()
            }
            _ => text,
        }
    }

    /// Attend la réponse au message `seq` : acquittement, ou identifiant commun.
    pub fn wait_reply(
        &self,
        seq: u32,
        limit: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Event, CoreError> {
        let asked = self.correlation.as_ref().and_then(|correlation| {
            let sent = self.session.events_after(seq.saturating_sub(1));
            let sent = sent.first().filter(|event| event.seq == seq)?;
            Some((
                correlation.response.clone(),
                json_path(&correlation.request, &sent.text)?,
            ))
        });
        self.session.wait_for(seq, limit, cancelled, |event| {
            if event.direction != Direction::Received {
                return false;
            }
            event.reply_to == Some(seq)
                || asked.as_ref().is_some_and(|(path, id)| {
                    !event.binary && json_path(path, &event.text).as_ref() == Some(id)
                })
        })
    }

    /// Joue les appels MCP enregistrés, chacun une fois le précédent répondu. Une
    /// erreur est montrée au journal et arrête la suite.
    pub(crate) fn play_calls(&self, deadline: Option<Instant>, cancelled: &dyn Fn() -> bool) {
        for call in &self.calls {
            let left = deadline.map_or(DEFAULT_REPLY, |at| {
                at.saturating_duration_since(Instant::now())
            });
            let answered = self
                .send(&Draft::Call(call.clone()))
                .and_then(|seq| self.wait_reply(seq, left, cancelled));
            if let Err(error) = answered {
                self.session.system_error(&error);
                return;
            }
        }
    }

    fn hide(&self, event: &mut Event) {
        if !event.binary {
            event.text = mask(&event.text, &self.secrets);
        }
    }
}

/// Lignes actives d'une table, variables rendues.
fn pairs(
    loaded: &LoadedVariables,
    rows: &[uf_model::collection::KeyValue],
) -> Result<Vec<(String, String)>, CoreError> {
    rows.iter()
        .filter(|row| row.enabled)
        .map(|row| {
            let value = render_text(loaded, row.value.as_deref().unwrap_or_default())?;
            Ok((render_text(loaded, &row.name)?, value))
        })
        .collect()
}

fn stomp_subscribe(
    loaded: &LoadedVariables,
    wanted: &StompSubscription,
) -> Result<StompSubscribe, CoreError> {
    Ok(StompSubscribe {
        destination: render_text(loaded, &wanted.destination)?,
        ack: wanted.ack.as_str().to_owned(),
        auto_ack: wanted.auto_ack,
        headers: pairs(loaded, &wanted.headers)?,
    })
}

/// Appel MCP en JSON-RPC, sans numéro : le client le donne.
fn mcp_call(loaded: &LoadedVariables, call: &McpCall) -> Result<String, CoreError> {
    let target = render_text(loaded, call.target.trim())?;
    if call.kind == McpKind::Resource {
        return Ok(json!({ "method": "resources/read", "params": { "uri": target } }).to_string());
    }
    let mut params = json!({ "name": target });
    if let Some(text) = call.arguments.as_deref().filter(|t| !t.trim().is_empty()) {
        // Un guillemet dans une valeur ne casse rien ; `{{n}}` hors d'une chaîne
        // n'est pas encore du JSON et se rend d'abord.
        params["arguments"] = match serde_json::from_str(text) {
            Ok(value) => render_json(loaded, value)?,
            Err(_) => serde_json::from_str(&render_text(loaded, text)?).map_err(|e| {
                CoreError::new("mcp-arguments-invalid")
                    .arg("name", call.name.as_str())
                    .arg("message", e.to_string())
            })?,
        };
    }
    let method = match call.kind {
        McpKind::Prompt => "prompts/get",
        _ => "tools/call",
    };
    Ok(json!({ "method": method, "params": params }).to_string())
}

/// Processus d'un serveur stdio.
fn mcp_process(
    loaded: &LoadedVariables,
    r: &McpRequest,
    root: &std::path::Path,
) -> Result<McpProcess, CoreError> {
    let command = render_text(loaded, r.command.as_deref().unwrap_or_default().trim())?;
    if command.is_empty() {
        return Err(CoreError::new("mcp-command-missing"));
    }
    Ok(McpProcess {
        command,
        args: r
            .args
            .iter()
            .map(|arg| render_text(loaded, arg))
            .collect::<Result<_, _>>()?,
        env: pairs(loaded, &r.env)?,
        cwd: root.to_path_buf(),
    })
}

fn qos(value: u32) -> Result<u8, CoreError> {
    u8::try_from(value)
        .ok()
        .filter(|qos| *qos <= 2)
        .ok_or_else(|| CoreError::new("mqtt-qos-invalid").arg("qos", value))
}

fn mqtt_publish(loaded: &LoadedVariables, publish: &MqttPublish) -> Result<OutMessage, CoreError> {
    let text = |value: &Option<String>| {
        value
            .as_ref()
            .map(|text| render_text(loaded, text))
            .transpose()
    };
    let properties = match &publish.properties {
        None => PublishProperties::default(),
        Some(own) => PublishProperties {
            content_type: text(&own.content_type)?,
            response_topic: text(&own.response_topic)?,
            correlation_data: text(&own.correlation_data)?,
            message_expiry: own.message_expiry_secs,
            user: pairs(loaded, &own.user)?,
        },
    };
    Ok(OutMessage::Publish {
        topic: render_text(loaded, &publish.topic)?,
        payload: text(&publish.payload)?.unwrap_or_default().into_bytes(),
        qos: qos(publish.qos)?,
        retain: publish.retain,
        properties,
    })
}

/// Vrai si le nom attendu désigne l'événement `name` ; `+` et `#` : filtre MQTT.
pub(crate) fn name_matches(wanted: &str, name: &str) -> bool {
    wanted == name || (wanted.contains(['+', '#']) && topic_matches(wanted, name))
}

/// Appariement des messages envoyés et reçus.
struct Pairing {
    rule: Correlation,
    waiting: HashMap<String, (u32, f64, Instant)>,
    limit: Duration,
}

impl Pairing {
    fn new(rule: Correlation) -> Self {
        let limit = rule.timeout_ms.map_or(DEFAULT_REPLY, Duration::from_millis);
        Self {
            rule,
            waiting: HashMap::new(),
            limit,
        }
    }

    fn see(&mut self, event: &mut Event) {
        if event.binary || event.kind != "text" {
            return;
        }
        match event.direction {
            Direction::Sent => {
                if let Some(id) = json_path(&self.rule.request, &event.text) {
                    self.waiting
                        .insert(id, (event.seq, event.at, Instant::now()));
                }
            }
            Direction::Received => {
                if let Some(id) = json_path(&self.rule.response, &event.text) {
                    match self.waiting.remove(&id) {
                        Some((seq, at, _)) => {
                            event.reply_to = Some(seq);
                            event.latency_ms = Some((event.at - at).max(0.0));
                        }
                        // Réponse orpheline : personne ne l'a demandée.
                        None => event.detail = Some(json!({ "orphan": true }).to_string()),
                    }
                }
            }
            Direction::System => {}
        }
    }

    /// Messages restés sans réponse.
    fn late(&mut self) -> Vec<u32> {
        let limit = self.limit;
        let mut late: Vec<u32> = Vec::new();
        self.waiting.retain(|_, (seq, _, sent)| {
            let keep = sent.elapsed() < limit;
            if !keep {
                late.push(*seq);
            }
            keep
        });
        late.sort_unstable();
        late
    }
}

/// Ce qui réveille le fil des scripts.
enum Trigger {
    Open,
    Message(Box<Event>),
    Close,
}

fn options(settings: Option<&RealtimeSettings>) -> Options {
    let fallback = Options::default();
    let Some(settings) = settings else {
        return fallback;
    };
    let reconnect = settings
        .reconnect
        .as_ref()
        .map_or(fallback.reconnect.clone(), |r| Backoff {
            enabled: r.enabled,
            max_attempts: r.max_attempts.unwrap_or(fallback.reconnect.max_attempts),
            first: r
                .backoff_ms
                .map_or(fallback.reconnect.first, Duration::from_millis),
            factor: r.factor.unwrap_or(fallback.reconnect.factor),
        });
    Options {
        reconnect,
        log_size: settings.log_size.map_or(DEFAULT_LOG_SIZE, |n| n as usize),
    }
}

/// Partie d'un fichier temps réel commune à tous les protocoles.
struct Parts {
    protocol: &'static str,
    options: Options,
    messages: Vec<RealtimeMessage>,
    emits: Vec<SioEmit>,
    publishes: Vec<MqttPublish>,
    calls: Vec<McpCall>,
    on_open: Vec<OpenAction>,
    correlation: Option<Correlation>,
    scripts: Option<RealtimeScripts>,
}

fn parts(item: &Item) -> Option<Parts> {
    Some(match item {
        Item::Ws(r) => Parts {
            protocol: "ws",
            options: options(r.settings.as_ref()),
            messages: r.messages.clone(),
            emits: Vec::new(),
            publishes: Vec::new(),
            calls: Vec::new(),
            on_open: r.on_open.clone(),
            correlation: r.correlation.clone(),
            scripts: r.scripts.clone(),
        },
        Item::Sse(r) => {
            let mut options = Options::default();
            options.reconnect.enabled = r.sse.as_ref().is_none_or(|sse| sse.reconnect);
            Parts {
                protocol: "sse",
                options,
                messages: Vec::new(),
                emits: Vec::new(),
                publishes: Vec::new(),
                calls: Vec::new(),
                on_open: Vec::new(),
                correlation: None,
                scripts: r.scripts.clone(),
            }
        }
        Item::Sio(r) => Parts {
            protocol: "sio",
            options: options(r.settings.as_ref()),
            messages: Vec::new(),
            emits: r.emits.clone(),
            publishes: Vec::new(),
            calls: Vec::new(),
            on_open: r.on_open.clone(),
            correlation: None,
            scripts: r.scripts.clone(),
        },
        Item::Grpc(r) => {
            // Un appel ne se rejoue pas de lui-même : il peut avoir eu un effet.
            let mut options = Options::default();
            options.reconnect.enabled = false;
            Parts {
                protocol: "grpc",
                options,
                messages: Vec::new(),
                emits: Vec::new(),
                publishes: Vec::new(),
                calls: Vec::new(),
                on_open: Vec::new(),
                correlation: None,
                scripts: r.scripts.clone(),
            }
        }
        Item::Mqtt(r) => Parts {
            protocol: "mqtt",
            options: options(r.settings.as_ref()),
            messages: Vec::new(),
            emits: Vec::new(),
            publishes: r.publishes.clone(),
            calls: Vec::new(),
            on_open: r.on_open.clone(),
            correlation: None,
            scripts: r.scripts.clone(),
        },
        Item::Mcp(r) => {
            // Un appel ne se rejoue pas de lui-même, un processus non plus.
            let mut options = Options::default();
            options.reconnect.enabled = false;
            Parts {
                protocol: "mcp",
                options,
                messages: Vec::new(),
                emits: Vec::new(),
                publishes: Vec::new(),
                calls: r.calls.clone(),
                on_open: Vec::new(),
                correlation: None,
                scripts: None,
            }
        }
        Item::Graphql(_) if is_session(item) => Parts {
            protocol: "graphql",
            options: Options::default(),
            messages: Vec::new(),
            emits: Vec::new(),
            publishes: Vec::new(),
            calls: Vec::new(),
            on_open: Vec::new(),
            correlation: None,
            scripts: None,
        },
        _ => return None,
    })
}

/// Vrai si `item` s'ouvre comme une session.
pub fn is_session(item: &Item) -> bool {
    match item {
        Item::Ws(_)
        | Item::Sse(_)
        | Item::Sio(_)
        | Item::Grpc(_)
        | Item::Mqtt(_)
        | Item::Mcp(_) => true,
        // Transport des subscriptions (plan 45).
        Item::Graphql(r) => matches!(r.transport, GraphqlTransport::Ws | GraphqlTransport::Sse),
        _ => false,
    }
}

/// Session à traduire en code (plan 41) : `request` est la connexion déjà
/// convertie. Sont envoyés les messages de `onOpen`, sinon tous ceux du fichier ;
/// `loaded` absent : les variables restent visibles. Un message binaire n'a pas
/// d'écriture commune aux langages : il est laissé de côté.
pub fn codegen(
    item: &Item,
    mut request: uf_convert::codegen::CodegenRequest,
    loaded: Option<&LoadedVariables>,
) -> Result<Option<CodegenLive>, CoreError> {
    let text = |text: &str| match loaded {
        Some(loaded) => render_text(loaded, text),
        None => Ok(text.to_owned()),
    };
    let json = |value: &uf_model::node::Node| match loaded {
        Some(loaded) => render_json(loaded, to_json(value)),
        None => Ok(to_json(value)),
    };
    let kind = match item {
        // Les trames STOMP n'ont pas de modèle de code.
        Item::Ws(r) if r.stomp.is_some() => return Err(CoreError::new("codegen-stomp")),
        Item::Ws(r) => {
            let opened: Vec<&RealtimeMessage> = r
                .on_open
                .iter()
                .filter_map(|action| r.messages.iter().find(|m| m.name == action.message))
                .collect();
            let chosen = if opened.is_empty() {
                r.messages.iter().collect()
            } else {
                opened
            };
            LiveKind::Ws {
                subprotocols: r
                    .subprotocols
                    .iter()
                    .map(|p| text(p))
                    .collect::<Result<_, _>>()?,
                messages: chosen
                    .into_iter()
                    .filter(|m| m.kind != MessageType::Binary)
                    .filter_map(|m| m.content.as_deref())
                    .map(|content| text(content.trim_end()))
                    .collect::<Result<_, _>>()?,
            }
        }
        Item::Sse(_) => LiveKind::Sse,
        Item::Sio(r) => {
            let options = r.socketio.as_ref();
            let opened: Vec<&SioEmit> = r
                .on_open
                .iter()
                .filter_map(|action| r.emits.iter().find(|e| e.name == action.emit))
                .collect();
            let chosen = if opened.is_empty() {
                r.emits.iter().collect()
            } else {
                opened
            };
            LiveKind::Sio {
                path: text(
                    options
                        .and_then(|o| o.path.as_deref())
                        .unwrap_or("/socket.io"),
                )?,
                namespace: text(options.and_then(|o| o.namespace.as_deref()).unwrap_or("/"))?,
                msgpack: options.is_some_and(|o| o.parser == SioParser::Msgpack),
                auth: options
                    .and_then(|o| o.auth.as_ref())
                    .map(|auth| json(&auth.0))
                    .transpose()?,
                emits: chosen
                    .into_iter()
                    .map(|emit| {
                        Ok(CodegenEmit {
                            event: text(&emit.event)?,
                            args: emit
                                .args
                                .iter()
                                .map(|arg| json(&arg.0))
                                .collect::<Result<_, CoreError>>()?,
                            ack: emit.ack,
                        })
                    })
                    .collect::<Result<_, CoreError>>()?,
            }
        }
        Item::Grpc(r) => {
            // Variables laissées : le schéma se lit quand même dans ce qui est écrit.
            if let Some(url) = crate::grpc::http_url(&request.url) {
                request.url = url;
            }
            let mut messages = r.messages.clone();
            if messages.is_empty() {
                messages.extend(r.message.clone());
            }
            LiveKind::Grpc {
                service: text(&r.service)?,
                method: text(&r.method)?,
                proto: r.proto.as_deref().map(text).transpose()?,
                messages: messages
                    .iter()
                    .map(|message| text(message.trim()))
                    .collect::<Result<_, _>>()?,
                deadline_ms: r.settings.as_ref().and_then(|s| s.deadline_ms),
                verify: r.settings.as_ref().and_then(|s| s.verify_tls) != Some(false),
            }
        }
        // L'échange (`connection_ack` avant `subscribe`) n'a pas de modèle de code.
        Item::Graphql(r) if r.transport == GraphqlTransport::Ws => {
            return Err(CoreError::new("codegen-graphql-ws"));
        }
        _ => return Ok(None),
    };
    Ok(Some(CodegenLive { request, kind }))
}

/// Ouvre la session du brouillon `item` et rend la main aussitôt.
pub fn open(
    pipeline: &Pipeline<'_>,
    path: &str,
    item: &Item,
    context: &SendContext<'_>,
    policy: HistoryPolicy,
    sink: Arc<LiveSink>,
) -> Result<Arc<Live>, CoreError> {
    let mut parts = parts(item).ok_or_else(|| CoreError::new("item-unknown").arg("path", path))?;
    let realtime = pipeline
        .realtime
        .as_ref()
        .ok_or_else(|| CoreError::new("realtime-not-open"))?;
    let stdio = match item {
        Item::Mcp(r) if r.transport == McpTransport::Stdio => Some(r),
        _ => None,
    };
    // Le fichier choisit le programme à lancer : même accord que pour les scripts.
    if stdio.is_some() && !pipeline.trusted() {
        return Err(CoreError::new("mcp-untrusted"));
    }
    let mut blocked = None;
    let prepared = pipeline.prepare(path, item, context, &mut |report| {
        blocked = blocked.take().or(report.failure());
        sink(LiveUpdate::Script { report });
    })?;
    if prepared.skip {
        return Err(CoreError::new("request-cancelled"));
    }
    if let Some(error) = blocked.filter(|error| error.code != "automation-scripts-blocked") {
        return Err(error);
    }
    let loaded = match prepared.tail.post {
        Some(post) => post.loaded,
        None => pipeline.variables(path, context)?,
    };
    let request = prepared.resolved;
    if let Some(guard) = &pipeline.overrides.guard {
        // Un agent ne lance pas de programme ; ailleurs que dans un flux d'événements
        // en lecture, ouvrir une connexion permet d'écrire.
        if stdio.is_some() {
            return Err(CoreError::new("mcp-program-forbidden"));
        }
        if matches!(item, Item::Sse(_)) {
            guard.method(&request.method)?;
        } else {
            guard.method(parts.protocol)?;
        }
        guard.host(&request.url)?;
    }
    // Un modèle, variables comprises : ni secret ni adresse factice.
    let url = match stdio {
        Some(r) => std::iter::once(r.command.as_deref().unwrap_or_default())
            .chain(r.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" "),
        None => mask(&request.url, &prepared.tail.secret_values),
    };
    let trusted = pipeline.trusted();
    let mut scripts = parts.scripts.take().filter(|_| context.scripts);
    if scripts.is_some() && !trusted {
        sink(LiveUpdate::Script {
            report: ScriptReport::blocked(Phase::PostResponse),
        });
        scripts = None;
    }
    let root = pipeline.tree.root().to_path_buf();
    let (item_id, name) = identity(item);
    let mut db = LocalDb::open(&root.join(".ufetch").join("local.db")).ok();
    let archived = db.as_ref().and_then(|db| {
        let before = policy
            .retention_days
            .map(|days| now_ms() - f64::from(days) * 86_400_000.0);
        db.rt_prune(before, policy.max_entries as usize).ok()?;
        db.rt_session_insert(&item_id, parts.protocol, &url, now_ms())
            .ok()
    });
    if archived.is_none() {
        db = None;
    }
    // Le puits de la session a besoin de `Live`, qui a besoin de la session.
    let slot: Arc<std::sync::OnceLock<Weak<Live>>> = Arc::default();
    let (live_tx, live_rx) = mpsc::channel::<Arc<Live>>();
    let (trigger, triggers) = mpsc::channel::<Trigger>();
    let pending = Arc::new(AtomicU32::new(0));
    let mut feed = Feed {
        sink: sink.clone(),
        slot: slot.clone(),
        ready: live_rx,
        live: None,
        pairing: parts.correlation.clone().map(Pairing::new),
        db: db.zip(archived),
        bodies: policy.save_bodies,
        trigger: Some(trigger),
        pending: pending.clone(),
        watched: scripts
            .as_ref()
            .is_some_and(|s| s.on_message.is_some() || !s.on_event.0.is_empty()),
        counts: (0, 0),
    };
    let session = connect(
        realtime,
        pipeline.tree,
        item,
        request,
        &loaded,
        std::mem::take(&mut parts.options),
        move |session: &Arc<Session>, updates: Vec<Update>| feed.take(session, updates),
    )?;
    let live = Arc::new(Live {
        session,
        root: root.clone(),
        loaded: Mutex::new(loaded),
        secrets: if policy.save_secrets {
            Vec::new()
        } else {
            prepared.tail.secret_values
        },
        messages: parts.messages,
        emits: parts.emits,
        publishes: parts.publishes,
        calls: parts.calls,
        correlation: parts.correlation,
        next_id: Mutex::new(0),
        archived,
        pending: pending.clone(),
        runner: Mutex::default(),
    });
    let _ = slot.set(Arc::downgrade(&live));
    let _ = live_tx.send(live.clone());
    let runner = Scripts {
        live: Arc::downgrade(&live),
        sink,
        on_open: parts.on_open,
        // À part : un script qui attend un message n'occupe pas les envois.
        pool: scripts
            .is_some()
            .then(|| uf_script::ScriptPool::new(Some(1))),
        scripts,
        limits: crate::scripts::limits(&pipeline.settings.resolve_for(&root, Vec::new())),
        location: crate::scripts::location(path, &name),
        item: (item_id, name),
        grpc: matches!(item, Item::Grpc(_)),
        host: Arc::new(crate::scripts::Host::new(
            &root,
            pipeline
                .tree
                .effective(path, item, pipeline.settings)?
                .settings,
            crate::request::Network::default(),
            pipeline.sender(false),
        )),
    };
    let thread = std::thread::Builder::new()
        .name("uf-realtime-scripts".into())
        .spawn(move || runner.run(&triggers))
        .map_err(|e| CoreError::new("realtime-protocol").arg("message", e.to_string()))?;
    *lock(&live.runner) = Some(thread);
    Ok(live)
}

/// Ouvre une session WebSocket ou SSE sans rien autour : ni archive, ni scripts,
/// ni reconnexion (tests de charge, plan 62). Rend aussi les variables.
pub(crate) fn open_bare(
    pipeline: &Pipeline<'_>,
    path: &str,
    item: &Item,
    context: &SendContext<'_>,
) -> Result<(Arc<Session>, LoadedVariables), CoreError> {
    let plain = match item {
        Item::Ws(request) => request.stomp.is_none(),
        Item::Sse(_) => true,
        _ => false,
    };
    let mut parts = parts(item)
        .filter(|_| plain)
        .ok_or_else(|| CoreError::new("load-protocol-unsupported").arg("name", path))?;
    let realtime = pipeline
        .realtime
        .as_ref()
        .ok_or_else(|| CoreError::new("realtime-not-open"))?;
    let prepared = pipeline.prepare(path, item, context, &mut |_| {})?;
    let loaded = match prepared.tail.post {
        Some(post) => post.loaded,
        None => pipeline.variables(path, context)?,
    };
    let mut options = std::mem::take(&mut parts.options);
    options.reconnect.enabled = false;
    let session = connect(
        realtime,
        pipeline.tree,
        item,
        prepared.resolved,
        &loaded,
        options,
        |_, _| {},
    )?;
    Ok((session, loaded))
}

fn connect(
    realtime: &Realtime,
    tree: &crate::tree::Tree,
    item: &Item,
    request: uf_exec::ResolvedRequest,
    loaded: &LoadedVariables,
    options: Options,
    sink: impl FnMut(&Arc<Session>, Vec<Update>) + Send + 'static,
) -> Result<Arc<Session>, CoreError> {
    let engine = &realtime.engine;
    let limit = |settings: Option<&RealtimeSettings>| {
        settings
            .and_then(|s| s.max_message_bytes)
            .map_or(DEFAULT_MAX_MESSAGE, |n| n as usize)
    };
    let render = |list: &[String]| -> Result<Vec<String>, CoreError> {
        list.iter().map(|text| render_text(loaded, text)).collect()
    };
    Ok(match item {
        Item::Ws(r) => {
            let settings = r.settings.as_ref();
            if let Some(stomp) = &r.stomp {
                let text = |value: &Option<String>| {
                    value
                        .as_ref()
                        .map(|text| render_text(loaded, text))
                        .transpose()
                };
                let host = crate::history::host_of(&request.url);
                return Ok(engine.open_stomp(
                    StompConnection {
                        request,
                        subprotocols: render(&r.subprotocols)?,
                        compression: settings.and_then(|s| s.compression).unwrap_or(true),
                        max_message: limit(settings),
                        host: text(&stomp.host)?.unwrap_or(host),
                        login: text(&stomp.login)?,
                        passcode: text(&stomp.passcode)?,
                        headers: pairs(loaded, &stomp.headers)?,
                        heart_beat: Duration::from_millis(stomp.heart_beat_ms),
                        subscriptions: stomp
                            .subscriptions
                            .iter()
                            .map(|wanted| stomp_subscribe(loaded, wanted))
                            .collect::<Result<_, _>>()?,
                    },
                    options,
                    sink,
                ));
            }
            engine.open_ws(
                WsConnection {
                    request,
                    subprotocols: render(&r.subprotocols)?,
                    compression: settings.and_then(|s| s.compression).unwrap_or(true),
                    ping: settings
                        .and_then(|s| s.ping_interval_ms)
                        .filter(|ms| *ms > 0)
                        .map(Duration::from_millis),
                    max_message: limit(settings),
                },
                options,
                sink,
            )
        }
        Item::Sse(r) => {
            let sse = r.sse.as_ref();
            engine.open_sse(
                SseConnection {
                    http: realtime.http.clone(),
                    request,
                    events: sse.map_or(Ok(Vec::new()), |sse| render(&sse.events))?,
                    last_event_id: render_text(
                        loaded,
                        sse.and_then(|s| s.last_event_id.as_deref())
                            .unwrap_or_default(),
                    )?,
                    comments: sse.is_some_and(|sse| sse.show_comments),
                    max_message: DEFAULT_MAX_MESSAGE,
                },
                options,
                sink,
            )
        }
        Item::Sio(r) => {
            let sio = r.socketio.as_ref();
            let settings = r.settings.as_ref();
            let version = sio.map_or(4, |sio| sio.version);
            if !(2..=4).contains(&version) {
                return Err(CoreError::new("sio-version").arg("version", version));
            }
            let mut transports: Vec<Transport> = sio
                .map(|sio| sio.transports.as_slice())
                .unwrap_or_default()
                .iter()
                .map(|transport| match transport {
                    SioTransport::Websocket => Transport::WebSocket,
                    SioTransport::Polling => Transport::Polling,
                })
                .collect();
            if transports.is_empty() {
                transports = vec![Transport::WebSocket, Transport::Polling];
            }
            let text = |value: Option<&String>, fallback: &str| {
                value.map_or(Ok(fallback.to_owned()), |text| render_text(loaded, text))
            };
            let mut namespace = text(sio.and_then(|sio| sio.namespace.as_ref()), "/")?;
            if !namespace.starts_with('/') {
                namespace.insert(0, '/');
            }
            engine.open_sio(
                SioConnection {
                    http: realtime.http.clone(),
                    request,
                    version,
                    path: text(sio.and_then(|sio| sio.path.as_ref()), "/socket.io")?,
                    namespace,
                    transports,
                    msgpack: sio.is_some_and(|sio| sio.parser == SioParser::Msgpack),
                    auth: sio
                        .and_then(|sio| sio.auth.as_ref())
                        .map(|auth| render_json(loaded, to_json(&auth.0)))
                        .transpose()?,
                    listen: sio.map_or(Ok(Vec::new()), |sio| render(&sio.listen))?,
                    compression: settings.and_then(|s| s.compression).unwrap_or(true),
                    max_message: limit(settings),
                },
                options,
                sink,
            )
        }
        Item::Grpc(r) => {
            let settings = r.settings.as_ref();
            let schema = r
                .proto
                .as_deref()
                .map(|proto| crate::grpc::schema(tree.storage(), &render_text(loaded, proto)?))
                .transpose()?;
            engine.open_grpc(
                GrpcConnection {
                    request,
                    schema: schema.map(Arc::new),
                    service: render_text(loaded, r.service.trim())?,
                    method: render_text(loaded, r.method.trim())?,
                    message: render_text(loaded, r.message.as_deref().unwrap_or_default())?,
                    messages: render(&r.messages)?,
                    deadline: settings
                        .and_then(|s| s.deadline_ms)
                        .filter(|ms| *ms > 0)
                        .map(Duration::from_millis),
                    max_message: settings
                        .and_then(|s| s.max_message_bytes)
                        .map_or(DEFAULT_MAX_MESSAGE, |n| n as usize),
                },
                options,
                sink,
            )
        }
        Item::Mqtt(r) => {
            let text = |value: &Option<String>| {
                value
                    .as_ref()
                    .map(|text| render_text(loaded, text))
                    .transpose()
            };
            let broker = render_text(loaded, r.broker.trim())?.to_ascii_lowercase();
            let scheme = broker.split_once("://").map(|(scheme, _)| scheme);
            let websocket = match scheme {
                Some("mqtt" | "mqtts") => false,
                Some("ws" | "wss") => true,
                _ => return Err(CoreError::new("mqtt-broker-invalid").arg("url", broker)),
            };
            let will = r
                .will
                .as_ref()
                .map(|will| {
                    Ok::<_, CoreError>(Will {
                        topic: render_text(loaded, &will.topic)?,
                        payload: text(&will.payload)?.unwrap_or_default().into_bytes(),
                        qos: qos(will.qos)?,
                        retain: will.retain,
                    })
                })
                .transpose()?;
            engine.open_mqtt(
                MqttConnection {
                    request,
                    websocket,
                    v5: r.version == MqttVersion::V5,
                    client_id: match text(&r.client_id)?.filter(|id| !id.is_empty()) {
                        Some(id) => id,
                        None => format!("uf-{}", crate::collections::new_id()),
                    },
                    username: text(&r.username)?,
                    password: text(&r.password)?,
                    keep_alive: r
                        .keep_alive_secs
                        .map_or(60, |secs| u16::try_from(secs).unwrap_or(u16::MAX)),
                    clean: r.clean_session,
                    will,
                    subscriptions: r
                        .subscriptions
                        .iter()
                        .map(|wanted| Ok((render_text(loaded, &wanted.topic)?, qos(wanted.qos)?)))
                        .collect::<Result<_, CoreError>>()?,
                    max_message: limit(r.settings.as_ref()),
                },
                options,
                sink,
            )
        }
        Item::Mcp(r) => {
            let version = r
                .protocol_version
                .as_deref()
                .map(|version| render_text(loaded, version.trim()))
                .transpose()?;
            engine.open_mcp(
                McpConnection {
                    http: realtime.http.clone(),
                    request,
                    process: (r.transport == McpTransport::Stdio)
                        .then(|| mcp_process(loaded, r, tree.root()))
                        .transpose()?,
                    version: version.filter(|version| !version.is_empty()),
                    max_message: DEFAULT_MAX_MESSAGE,
                },
                options,
                sink,
            )
        }
        Item::Graphql(r) if r.transport == GraphqlTransport::Sse => engine.open_sse(
            SseConnection {
                http: realtime.http.clone(),
                request,
                events: Vec::new(),
                last_event_id: String::new(),
                comments: false,
                max_message: DEFAULT_MAX_MESSAGE,
            },
            options,
            sink,
        ),
        Item::Graphql(r) => {
            let operations = crate::request::graphql_operations(r)
                .iter()
                .map(|text| {
                    serde_json::from_str(&render_text(loaded, text)?).map_err(|e| {
                        CoreError::new("graphql-invalid").arg("message", e.to_string())
                    })
                })
                .collect::<Result<_, CoreError>>()?;
            engine.open_graphql(
                GraphqlConnection {
                    request,
                    operations,
                    init: r
                        .graphql
                        .connection_init
                        .as_ref()
                        .map(|init| render_json(loaded, to_json(&init.0)))
                        .transpose()?,
                    max_message: DEFAULT_MAX_MESSAGE,
                },
                options,
                sink,
            )
        }
        _ => return Err(CoreError::new("item-unknown").arg("path", "")),
    })
}

/// Reçoit les lots du moteur, sur le fil de la session : corrélation, archive,
/// puis interface et scripts.
struct Feed {
    sink: Arc<LiveSink>,
    slot: Arc<std::sync::OnceLock<Weak<Live>>>,
    ready: mpsc::Receiver<Arc<Live>>,
    /// Gardée jusqu'à la fin : la session vit même si l'appelant l'oublie.
    live: Option<Arc<Live>>,
    pairing: Option<Pairing>,
    db: Option<(LocalDb, f64)>,
    bodies: bool,
    trigger: Option<mpsc::Sender<Trigger>>,
    pending: Arc<AtomicU32>,
    /// Un script attend les messages.
    watched: bool,
    /// Messages envoyés et reçus.
    counts: (u32, u32),
}

impl Feed {
    fn take(&mut self, session: &Arc<Session>, updates: Vec<Update>) {
        if self.live.is_none() {
            // `open` a échoué après la connexion si personne ne répond.
            self.live = self.ready.recv_timeout(Duration::from_secs(10)).ok();
            debug_assert!(self.slot.get().is_some() || self.live.is_none());
        }
        let Some(live) = self.live.clone() else {
            return;
        };
        for update in updates {
            match update {
                Update::State {
                    state,
                    attempt,
                    mut handshake,
                    error,
                } => {
                    if let Some(handshake) = &mut handshake {
                        handshake.url = mask(&handshake.url, &live.secrets);
                        for header in &mut handshake.request_headers {
                            header.value = mask(&header.value, &live.secrets);
                        }
                    }
                    if let Some((db, id)) = &self.db {
                        let shown = handshake
                            .as_ref()
                            .and_then(|h| serde_json::to_string(h).ok());
                        let ended = state.is_over().then(now_ms);
                        let _ = db.rt_session_update(
                            *id,
                            json!(state).as_str().unwrap_or_default(),
                            shown.as_deref(),
                            ended,
                            self.counts,
                        );
                    }
                    let trigger = match state {
                        SessionState::Open => Some(Trigger::Open),
                        state if state.is_over() => Some(Trigger::Close),
                        _ => None,
                    };
                    (self.sink)(LiveUpdate::State {
                        state,
                        attempt,
                        handshake,
                        error,
                    });
                    if let (Some(trigger), Some(tx)) = (trigger, &self.trigger) {
                        self.pending.fetch_add(1, Ordering::SeqCst);
                        let _ = tx.send(trigger);
                    }
                    if state.is_over() {
                        self.trigger = None;
                        self.live = None;
                    }
                }
                Update::Events { mut events } => {
                    for event in &mut events {
                        if let Some(pairing) = &mut self.pairing {
                            pairing.see(event);
                        }
                        match event.direction {
                            Direction::Sent => self.counts.0 += 1,
                            Direction::Received => self.counts.1 += 1,
                            Direction::System => {}
                        }
                        let message = event.direction == Direction::Received
                            && matches!(&*event.kind, "text" | "binary" | "event" | "status");
                        if self.watched
                            && message
                            && let Some(tx) = &self.trigger
                        {
                            self.pending.fetch_add(1, Ordering::SeqCst);
                            let _ = tx.send(Trigger::Message(Box::new(event.clone())));
                        }
                        live.hide(event);
                    }
                    if let Some((db, id)) = &self.db {
                        let rows = events.iter().map(|event| {
                            let mut event = event.clone();
                            if !self.bodies {
                                event.text.clear();
                            }
                            (event.seq, serde_json::to_string(&event).unwrap_or_default())
                        });
                        if let Err(error) = db.rt_messages_insert(*id, rows) {
                            // Archive incomplète : dite tout de suite, puis arrêtée.
                            self.db = None;
                            (self.sink)(LiveUpdate::State {
                                state: session.state(),
                                attempt: 0,
                                handshake: None,
                                error: Some(error),
                            });
                        }
                    }
                    (self.sink)(LiveUpdate::Events { events });
                }
            }
        }
        for seq in self.pairing.as_mut().map(Pairing::late).unwrap_or_default() {
            session.note("timeout", seq);
        }
    }
}

/// Fil des scripts d'une session : messages `onOpen`, puis scripts.
struct Scripts {
    live: Weak<Live>,
    sink: Arc<LiveSink>,
    on_open: Vec<OpenAction>,
    scripts: Option<RealtimeScripts>,
    pool: Option<uf_script::ScriptPool>,
    limits: uf_script::Limits,
    location: Vec<String>,
    item: (String, String),
    host: Arc<crate::scripts::Host>,
    /// `uf.grpc` existe.
    grpc: bool,
}

impl Scripts {
    fn run(&self, triggers: &mpsc::Receiver<Trigger>) {
        for trigger in triggers {
            let Some(live) = self.live.upgrade() else {
                return;
            };
            match trigger {
                Trigger::Open => {
                    for action in &self.on_open {
                        if let Some(name) = action.message.as_ref().or(action.emit.as_ref())
                            && let Err(error) = live.send_named(name)
                        {
                            live.session.system_error(&error);
                        }
                    }
                    self.script(&live, "onOpen", |s| s.on_open.as_ref(), None);
                }
                Trigger::Message(event) => {
                    // Le statut final n'est pas un message : `onEvent: { status: … }`.
                    if event.kind != "status" {
                        self.script(&live, "onMessage", |s| s.on_message.as_ref(), Some(&event));
                    }
                    if let Some(name) = &event.name {
                        let find = |s: &RealtimeScripts| {
                            let list = &s.on_event.0;
                            list.iter().position(|(key, _)| name_matches(key, name))
                        };
                        if let Some(at) = self.scripts.as_ref().and_then(find) {
                            self.script(
                                &live,
                                &format!("onEvent:{name}"),
                                |s| Some(&s.on_event.0[at].1),
                                Some(&event),
                            );
                        }
                    }
                }
                Trigger::Close => {
                    self.script(&live, "onClose", |s| s.on_close.as_ref(), None);
                }
            }
            live.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn script(
        &self,
        live: &Arc<Live>,
        origin: &str,
        pick: impl Fn(&RealtimeScripts) -> Option<&String>,
        event: Option<&Event>,
    ) {
        let code = self
            .scripts
            .as_ref()
            .and_then(pick)
            .filter(|code| !code.trim().is_empty());
        let (Some(code), Some(pool)) = (code, &self.pool) else {
            return;
        };
        let loaded = lock(&live.loaded).clone();
        let job = ScriptJob {
            phase: Phase::PostResponse,
            dialect: Default::default(),
            sources: vec![ScriptSource {
                origin: origin.to_owned(),
                code: code.clone(),
            }],
            context: uf_script::ScriptContext {
                variables: crate::scripts::scopes(&loaded),
                environment_name: loaded.active_environment.clone(),
                info: uf_script::ScriptInfo {
                    iteration: 0,
                    iteration_count: 1,
                    location: self.location.clone(),
                    request_name: Some(self.item.1.clone()),
                    request_id: Some(self.item.0.clone()),
                },
                realtime: json!({ "message": event.map(message_view), "grpc": self.grpc }),
                ..Default::default()
            },
            limits: self.limits,
        };
        let host = LiveHost {
            live: live.clone(),
            inner: self.host.clone(),
            after: event.map_or_else(|| live.session.last_seq(), |event| event.seq),
        };
        let result = pool.run(job, Arc::new(host));
        // Les variables restent celles de la session : un script par message ne
        // doit pas réécrire les fichiers.
        crate::scripts::apply_to(&mut lock(&live.loaded), &result.changes, &result.locals);
        (self.sink)(LiveUpdate::Script {
            report: ScriptReport::from_result(Phase::PostResponse, &result),
        });
    }
}

/// Message tel que le voit `uf.rt`.
fn message_view(event: &Event) -> Value {
    let args: Option<Value> = (event.kind == "event" || event.kind == "ack")
        .then(|| serde_json::from_str(&event.text).ok())
        .flatten()
        .filter(Value::is_array);
    json!({
        "seq": event.seq,
        "kind": event.kind,
        "event": event.name,
        "data": event.text,
        "binary": event.binary,
        "args": args,
        "latencyMs": event.latency_ms,
    })
}

/// `uf.rt` : le script agit sur la session qui l'a déclenché.
struct LiveHost {
    live: Arc<Live>,
    inner: Arc<crate::scripts::Host>,
    /// Dernier message connu du script : `expect` attend les suivants.
    after: u32,
}

impl ScriptHost for LiveHost {
    fn send(&self, request: &SendRequest) -> Result<SendResponse, String> {
        self.inner.send(request)
    }

    fn cookies(&self, call: &Value) -> Result<Value, String> {
        self.inner.cookies(call)
    }

    fn local_library(&self, path: &str) -> Option<String> {
        self.inner.local_library(path)
    }

    fn realtime(&self, call: &Value) -> Result<Value, String> {
        let code = |error: CoreError| error.code;
        let text = |name: &str| call[name].as_str().unwrap_or_default().to_owned();
        let limit = Duration::from_millis(call["timeoutMs"].as_u64().unwrap_or(5000));
        let session = &self.live.session;
        match call["op"].as_str().unwrap_or_default() {
            "send" => {
                let message = if call["binary"].as_bool() == Some(true) {
                    OutMessage::Binary(decode(None, &text("data")).map_err(code)?)
                } else {
                    OutMessage::Text(self.live.numbered(text("data")))
                };
                session.send(message).map(Value::from).map_err(code)
            }
            "emit" => {
                let ack = call["ack"].as_bool().unwrap_or(false);
                let seq = session
                    .send(OutMessage::Emit {
                        event: text("event"),
                        args: call["args"].as_array().cloned().unwrap_or_default(),
                        ack: ack.then_some(limit),
                    })
                    .map_err(code)?;
                Ok(Value::from(seq))
            }
            "publish" => {
                use uf_model::record::FromNode;
                let node = crate::settings::from_json(&call["value"]);
                let publish = MqttPublish::from_node(node, "publish").map_err(code)?;
                let loaded = lock(&self.live.loaded).clone();
                let message = mqtt_publish(&loaded, &publish).map_err(code)?;
                session.send(message).map(Value::from).map_err(code)
            }
            "reply" => {
                let seq = call["seq"].as_u64().unwrap_or_default() as u32;
                self.live
                    .wait_reply(seq, limit, &|| false)
                    .map(|event| message_view(&event))
                    .map_err(code)
            }
            "next" => {
                let after = call["after"].as_u64().map_or(self.after, |seq| seq as u32);
                session
                    .wait_for(after, limit, &|| false, is_message)
                    .map(|event| message_view(&event))
                    .map_err(code)
            }
            "end" => session.send(OutMessage::End).map(Value::from).map_err(code),
            "status" => Ok(status_of(&session.events_after(0)).unwrap_or(Value::Null)),
            "close" => {
                let close = call["code"].as_u64().unwrap_or(1000);
                session.close(u16::try_from(close).unwrap_or(1000), &text("reason"));
                Ok(Value::Null)
            }
            _ => Err("uf.rt".into()),
        }
    }
}

/// Message d'application reçu.
pub fn is_message(event: &Event) -> bool {
    event.direction == Direction::Received
        && matches!(&*event.kind, "text" | "binary" | "event" | "message")
}

/// Statut final d'un appel gRPC.
fn status_of(events: &[Event]) -> Option<Value> {
    let event = events.iter().rfind(|event| event.kind == "status")?;
    serde_json::from_str(&event.text).ok()
}

/// Ce que valident les tests d'une session, vue comme une réponse. Un appel gRPC à
/// réponse unique rend cette réponse ; une erreur, son statut.
pub(crate) fn outcome(session: &Session, events: &[Event]) -> Value {
    let status = status_of(events).filter(|status| status["code"] != 0);
    let protocol = session.handshake().and_then(|h| h.protocol);
    let mut all = transcript(events);
    if matches!(protocol.as_deref(), Some("unary" | "client")) {
        let last = all.as_array_mut().and_then(Vec::pop);
        return status.or(last).unwrap_or(Value::Null);
    }
    if let (Some(status), Some(list)) = (status, all.as_array_mut()) {
        list.push(json!({ "event": "status", "data": status }));
    }
    all
}

/// Messages reçus en une valeur : ce que valident `expect:`, snapshots et scripts
/// d'une exécution sans interface.
pub fn transcript(events: &[Event]) -> Value {
    events
        .iter()
        .filter(|event| is_message(event))
        .map(|event| {
            let data = if event.binary {
                json!({ BINARY_KEY: event.text })
            } else {
                serde_json::from_str(&event.text).unwrap_or_else(|_| json!(event.text))
            };
            match &event.name {
                Some(name) => json!({ "event": name, "data": data }),
                None => data,
            }
        })
        .collect()
}

/// Réponse équivalente à une session, pour la suite commune des envois.
pub fn exchange(session: &Session, body: Vec<u8>) -> Exchange {
    let handshake = session.handshake().unwrap_or_default();
    Exchange {
        meta: ResponseMeta {
            status: handshake.status,
            reason: handshake.reason,
            version: "HTTP/1.1".into(),
            headers: handshake.headers,
            size: body.len() as f64,
            timings: handshake.timings,
            remote_ip: handshake.remote_ip,
            url: handshake.url,
            redirects: 0,
            on_disk: false,
            compressed_size: None,
            set_cookies: Vec::new(),
            tls_unverified: false,
            llm: None,
            ..ResponseMeta::default()
        },
        body,
    }
}

/// Session de l'archive.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ArchivedSession {
    pub id: f64,
    pub item_id: String,
    pub protocol: String,
    pub url: String,
    pub started_at: f64,
    pub ended_at: Option<f64>,
    pub state: String,
    pub sent: u32,
    pub received: u32,
    pub handshake: Option<JsonValue>,
}

fn local_db(root: &std::path::Path) -> Result<LocalDb, CoreError> {
    LocalDb::open(&root.join(".ufetch").join("local.db"))
}

/// Sessions archivées de `item_id`, de la plus récente à la plus ancienne.
pub fn archive(root: &std::path::Path, item_id: &str) -> Result<Vec<ArchivedSession>, CoreError> {
    let rows = local_db(root)?.rt_sessions(item_id)?;
    Ok(rows
        .into_iter()
        .map(|row| ArchivedSession {
            id: row.id,
            item_id: item_id.to_owned(),
            protocol: row.protocol,
            url: row.url,
            started_at: row.started_at,
            ended_at: row.ended_at,
            state: row.state,
            sent: row.sent,
            received: row.received,
            handshake: row
                .handshake
                .and_then(|text| serde_json::from_str(&text).ok())
                .map(JsonValue),
        })
        .collect())
}

/// Messages archivés d'une session, après `after`, au plus `limit`.
pub fn archived_events(
    root: &std::path::Path,
    id: f64,
    after: u32,
    limit: u32,
) -> Result<Vec<Event>, CoreError> {
    Ok(local_db(root)?
        .rt_messages(id, after, limit)?
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect())
}

/// Ligne de la comparaison de deux séquences de messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SequenceRow {
    /// Numéros dans chaque session ; absent : message propre à l'autre.
    pub left: Option<u32>,
    pub right: Option<u32>,
}

/// Aligne les messages de deux sessions archivées (sens, nom et contenu).
pub fn compare(
    root: &std::path::Path,
    left: f64,
    right: f64,
) -> Result<Vec<SequenceRow>, CoreError> {
    const MAX: u32 = 5000;
    let read = |id| -> Result<Vec<Event>, CoreError> {
        let mut events = archived_events(root, id, 0, MAX)?;
        events.retain(|e| {
            e.direction != Direction::System && !matches!(&*e.kind, "ping" | "pong" | "close")
        });
        Ok(events)
    };
    let (left, right) = (read(left)?, read(right)?);
    let line = |e: &Event| format!("{:?} {} {:?} {}", e.direction, e.kind, e.name, e.text);
    let (a, b): (Vec<_>, Vec<_>) = (
        left.iter().map(line).collect(),
        right.iter().map(line).collect(),
    );
    let mut out = Vec::new();
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, &a, &b) {
        let (old, new) = (op.old_range(), op.new_range());
        if op.tag() == similar::DiffTag::Equal {
            out.extend(old.zip(new).map(|(i, j)| SequenceRow {
                left: Some(left[i].seq),
                right: Some(right[j].seq),
            }));
        } else {
            out.extend(old.map(|i| SequenceRow {
                left: Some(left[i].seq),
                right: None,
            }));
            out.extend(new.map(|j| SequenceRow {
                left: None,
                right: Some(right[j].seq),
            }));
        }
    }
    Ok(out)
}

/// Prépare `item` à rejouer la session `id` : ses envois remplacent les messages
/// de l'ouverture, dans l'ordre.
pub fn replay(root: &std::path::Path, id: f64, item: &mut Item) -> Result<(), CoreError> {
    let sent: Vec<Event> = archived_events(root, id, 0, u32::MAX)?
        .into_iter()
        .filter(|event| {
            event.direction == Direction::Sent
                && matches!(&*event.kind, "text" | "binary" | "event")
        })
        .collect();
    // Masqué ou non gardé : le vrai contenu est perdu, ne pas envoyer autre chose.
    if sent
        .iter()
        .any(|event| event.text.contains("••••") || (event.text.is_empty() && event.size > 0))
    {
        return Err(CoreError::new("realtime-replay-incomplete"));
    }
    let name = |event: &Event| format!("#{}", event.seq);
    match item {
        Item::Ws(r) => {
            r.on_open = sent
                .iter()
                .map(|event| OpenAction {
                    message: Some(name(event)),
                    emit: None,
                    extra: Default::default(),
                })
                .collect();
            r.messages.extend(sent.iter().map(|event| RealtimeMessage {
                name: Some(name(event)),
                kind: if event.binary {
                    MessageType::Binary
                } else {
                    MessageType::Text
                },
                encoding: None,
                content: Some(event.text.clone()),
                src: None,
                destination: event.name.clone(),
                headers: Vec::new(),
                extra: Default::default(),
            }));
        }
        Item::Sio(r) => {
            r.on_open = sent
                .iter()
                .map(|event| OpenAction {
                    message: None,
                    emit: Some(name(event)),
                    extra: Default::default(),
                })
                .collect();
            r.emits.extend(sent.iter().map(|event| {
                let args: Vec<Value> = serde_json::from_str(&event.text).unwrap_or_default();
                SioEmit {
                    name: Some(name(event)),
                    event: event.name.clone().unwrap_or_default(),
                    args: args
                        .iter()
                        .map(|arg| uf_model::protocol::Any(crate::settings::from_json(arg)))
                        .collect(),
                    ack: false,
                    ack_timeout_ms: None,
                    extra: Default::default(),
                }
            }));
        }
        Item::Mqtt(r) => {
            r.on_open = sent
                .iter()
                .map(|event| OpenAction {
                    message: Some(name(event)),
                    emit: None,
                    extra: Default::default(),
                })
                .collect();
            for event in &sent {
                r.publishes.push(replayed_publish(event, name(event))?);
            }
        }
        Item::Grpc(r) => {
            // Un seul message sans streaming client : le même des deux façons.
            r.message = sent.first().map(|event| event.text.clone());
            r.messages = sent.iter().map(|event| event.text.clone()).collect();
        }
        _ => {}
    }
    Ok(())
}

/// Publication archivée, avec son QoS et ses propriétés.
fn replayed_publish(event: &Event, name: String) -> Result<MqttPublish, CoreError> {
    use uf_model::record::FromNode;
    // Le format n'écrit que du texte.
    if event.binary {
        return Err(CoreError::new("realtime-replay-incomplete"));
    }
    let detail: Value = event
        .detail
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    let mut publish = json!({
        "name": name,
        "topic": event.name,
        "qos": detail["qos"],
        "retain": detail["retain"],
        "payload": event.text,
    });
    if detail["properties"].is_object() {
        publish["properties"] = detail["properties"].clone();
    }
    MqttPublish::from_node(crate::settings::from_json(&publish), "publish")
}

/// Journal d'une session archivée en `jsonl`, `csv` ou `har`.
pub fn export(root: &std::path::Path, id: f64, format: &str) -> Result<String, CoreError> {
    let events = archived_events(root, id, 0, u32::MAX)?;
    let lines = |events: &[Event]| -> String {
        events
            .iter()
            .filter_map(|event| serde_json::to_string(event).ok())
            .map(|line| line + "\n")
            .collect()
    };
    match format {
        "jsonl" => Ok(lines(&events)),
        "csv" => {
            let quote = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
            let mut out = String::from("seq,direction,at,kind,name,size,latencyMs,content\n");
            for event in &events {
                out.push_str(&format!(
                    "{},{},{},{},{},{},{},{}\n",
                    event.seq,
                    json!(event.direction).as_str().unwrap_or_default(),
                    event.at,
                    event.kind,
                    quote(event.name.as_deref().unwrap_or_default()),
                    event.size,
                    event.latency_ms.map_or(String::new(), |ms| ms.to_string()),
                    quote(&event.text),
                ));
            }
            Ok(out)
        }
        "har" => {
            let row = local_db(root)?
                .rt_session(id)?
                .ok_or_else(|| CoreError::new("realtime-session-unknown"))?;
            let handshake: Handshake = row
                .handshake
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            let headers = |list: &[uf_exec::Header]| -> Value {
                list.iter()
                    .map(|h| json!({ "name": h.name, "value": h.value }))
                    .collect()
            };
            let messages: Vec<Value> = events
                .iter()
                .filter(|e| {
                    e.direction != Direction::System && matches!(&*e.kind, "text" | "binary")
                })
                .map(|e| {
                    json!({
                        "type": if e.direction == Direction::Sent { "send" } else { "receive" },
                        "time": e.at / 1000.0,
                        "opcode": if e.binary { 2 } else { 1 },
                        "data": e.text,
                    })
                })
                .collect();
            let started = uf_vars::dynamic::iso_timestamp((row.started_at / 1000.0) as i64);
            let har = json!({ "log": {
                "version": "1.2",
                "creator": { "name": "u-fetch", "version": env!("CARGO_PKG_VERSION") },
                "entries": [{
                    "startedDateTime": started,
                    "time": handshake.timings.total,
                    "request": {
                        "method": "GET", "url": handshake.url, "httpVersion": "HTTP/1.1",
                        "headers": headers(&handshake.request_headers), "queryString": [],
                        "cookies": [], "headersSize": -1, "bodySize": 0,
                    },
                    "response": {
                        "status": handshake.status, "statusText": handshake.reason,
                        "httpVersion": "HTTP/1.1", "headers": headers(&handshake.headers),
                        "cookies": [], "content": { "size": 0, "mimeType": "" },
                        "redirectURL": "", "headersSize": -1, "bodySize": 0,
                    },
                    "cache": {},
                    "timings": { "send": 0, "wait": handshake.timings.total, "receive": 0 },
                    "_resourceType": "websocket",
                    "_webSocketMessages": messages,
                }],
            }});
            serde_json::to_string_pretty(&har)
                .map_err(|e| CoreError::new("realtime-protocol").arg("message", e.to_string()))
        }
        other => Err(CoreError::new("export-format-unknown").arg("format", other)),
    }
}
