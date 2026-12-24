//! Fichiers des protocoles autres que HTTP (plans 42 à 51) : WebSocket, SSE,
//! Socket.IO, gRPC, MQTT, LLM et MCP.
//!
//! L'ordre des champs de chaque `record!` est l'ordre canonique des clés.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::collection::{Auth, Body, KeyValue};
use crate::error::CoreError;
use crate::node::Node;
use crate::record::{FromNode, Named, ToNode};
use crate::settings::RequestDefaults;
use crate::{record, string_enum};

/// Valeur libre (JSON) : payload d'auth, argument d'événement…
#[derive(Debug, Clone, PartialEq)]
pub struct Any(pub Node);

impl FromNode for Any {
    fn from_node(node: Node, _field: &str) -> Result<Self, CoreError> {
        Ok(Any(node))
    }
}

impl ToNode for Any {
    fn to_node(&self) -> Node {
        self.0.clone()
    }
}

impl JsonSchema for Any {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Any")
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!(true)
    }
}

record! {
    /// Reconnexion après une coupure : attente `backoffMs`, multipliée par
    /// `factor` à chaque essai.
    pub struct Reconnect {
        #[schemars(extend("default" = true))]
        def(true) enabled: bool = "enabled",
        opt max_attempts: Option<u32> = "maxAttempts",
        opt backoff_ms: Option<u64> = "backoffMs",
        opt factor: Option<f64> = "factor",
    }
}

record! {
    /// Réglages d'une connexion temps réel. Les réglages réseau absents viennent
    /// des dossiers et de la collection.
    pub struct RealtimeSettings {
        opt connect_timeout_ms: Option<u64> = "connectTimeoutMs",
        opt verify_tls: Option<bool> = "verifyTls",
        opt proxy: Option<String> = "proxy",
        /// Ping automatique ; 0 : désactivé.
        opt ping_interval_ms: Option<u64> = "pingIntervalMs",
        opt reconnect: Option<Reconnect> = "reconnect",
        /// Compression `permessage-deflate` (WebSocket).
        opt compression: Option<bool> = "compression",
        opt max_message_bytes: Option<u64> = "maxMessageBytes",
        /// Messages gardés en mémoire ; l'archive locale les garde tous.
        opt log_size: Option<u32> = "logSize",
    }
}

string_enum! {
    /// Type d'un message enregistré.
    pub enum MessageType { Text = "text", Json = "json", Xml = "xml", Binary = "binary" }
}

string_enum! {
    /// Écriture d'un contenu binaire dans le fichier.
    pub enum BinaryEncoding { Base64 = "base64", Hex = "hex" }
}

record! {
    /// Message enregistré.
    pub struct RealtimeMessage {
        opt name: Option<String> = "name",
        def(MessageType::Text) kind: MessageType = "type",
        opt encoding: Option<BinaryEncoding> = "encoding",
        opt content: Option<String> = "content",
        /// Fichier de la collection envoyé tel quel.
        opt src: Option<String> = "src",
        /// Destination STOMP.
        opt destination: Option<String> = "destination",
        /// Headers de la trame STOMP.
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
    }
}

string_enum! {
    /// Accusés d'un abonnement STOMP.
    pub enum StompAck { Auto = "auto", Client = "client", ClientIndividual = "client-individual" }
}

record! {
    /// Abonnement STOMP pris à l'ouverture.
    pub struct StompSubscription {
        req destination: String = "destination",
        #[schemars(extend("default" = "auto"))]
        def(StompAck::Auto) ack: StompAck = "ack",
        /// Accuse chaque message dès sa réception ; sans effet avec `ack: auto`.
        #[schemars(extend("default" = true))]
        def(true) auto_ack: bool = "autoAck",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
    }
}

record! {
    /// STOMP sur WebSocket (Spring, RabbitMQ Web-STOMP).
    pub struct StompOptions {
        /// Hôte virtuel ; absent : celui de l'URL.
        opt host: Option<String> = "host",
        opt login: Option<String> = "login",
        opt passcode: Option<String> = "passcode",
        /// Battement proposé dans les deux sens ; 0 : aucun.
        #[schemars(extend("default" = 10000))]
        def(10_000u64) heart_beat_ms: u64 = "heartBeatMs",
        /// Headers ajoutés à la trame `CONNECT`.
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        #[schemars(default)]
        list subscriptions: Vec<StompSubscription> = "subscriptions",
    }
}

record! {
    /// Envoi fait à l'ouverture et à chaque reconnexion : nom d'un message, d'une
    /// publication ou d'une émission enregistrés.
    pub struct OpenAction {
        opt message: Option<String> = "message",
        opt emit: Option<String> = "emit",
    }
}

record! {
    /// Appariement des requêtes et des réponses d'après un champ commun.
    pub struct Correlation {
        /// JSONPath de l'identifiant dans un message envoyé.
        req request: String = "request",
        /// JSONPath de l'identifiant dans un message reçu.
        req response: String = "response",
        opt timeout_ms: Option<u64> = "timeoutMs",
        /// JSON-RPC 2.0 : `id` numéroté automatiquement s'il manque.
        #[schemars(extend("default" = false))]
        def(false) json_rpc: bool = "jsonRpc",
    }
}

record! {
    /// Scripts déclenchés par les événements d'une session.
    pub struct RealtimeScripts {
        opt on_open: Option<String> = "onOpen",
        opt on_message: Option<String> = "onMessage",
        opt on_close: Option<String> = "onClose",
        /// Scripts par nom d'événement (SSE, Socket.IO) ou de topic (MQTT).
        #[schemars(default)]
        def(Named::default()) on_event: Named<String> = "onEvent",
    }
}

record! {
    /// WebSocket `*.ws.yaml` (plan 42).
    pub struct WsRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        /// `ws://` ou `wss://`.
        req url: String = "url",
        #[schemars(default)]
        list params: Vec<KeyValue> = "params",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt auth: Option<Auth> = "auth",
        /// Sous-protocoles demandés, par préférence.
        #[schemars(default)]
        list subprotocols: Vec<String> = "subprotocols",
        /// Présent : la connexion parle STOMP, et chaque message a sa `destination`.
        opt stomp: Option<StompOptions> = "stomp",
        opt settings: Option<RealtimeSettings> = "settings",
        #[schemars(default)]
        list messages: Vec<RealtimeMessage> = "messages",
        #[schemars(default)]
        list on_open: Vec<OpenAction> = "onOpen",
        opt correlation: Option<Correlation> = "correlation",
        opt scripts: Option<RealtimeScripts> = "scripts",
        opt docs: Option<String> = "docs",
    }
}

record! {
    /// Lecture d'un flux d'événements.
    pub struct SseOptions {
        /// Événements gardés ; vide : tous.
        #[schemars(default)]
        list events: Vec<String> = "events",
        opt last_event_id: Option<String> = "lastEventId",
        #[schemars(extend("default" = true))]
        def(true) reconnect: bool = "reconnect",
        #[schemars(extend("default" = false))]
        def(false) show_comments: bool = "showComments",
        /// JSONPath d'un fragment : ses valeurs sont mises bout à bout.
        opt assemble: Option<String> = "assemble",
    }
}

record! {
    /// Flux d'événements `*.sse.yaml` (plan 43).
    pub struct SseRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req method: String = "method",
        req url: String = "url",
        #[schemars(default)]
        list path_params: Vec<KeyValue> = "pathParams",
        #[schemars(default)]
        list params: Vec<KeyValue> = "params",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt body: Option<Body> = "body",
        opt auth: Option<Auth> = "auth",
        opt sse: Option<SseOptions> = "sse",
        opt scripts: Option<RealtimeScripts> = "scripts",
        opt settings: Option<RequestDefaults> = "settings",
        /// Événements enregistrés, venus d'un HAR ou du proxy de capture.
        #[schemars(default)]
        list messages: Vec<RealtimeMessage> = "messages",
        opt docs: Option<String> = "docs",
    }
}

string_enum! {
    /// Transport d'Engine.IO.
    pub enum SioTransport { Websocket = "websocket", Polling = "polling" }
}

string_enum! {
    /// Écriture des paquets de Socket.IO ; la même des deux côtés.
    pub enum SioParser { Json = "json", Msgpack = "msgpack" }
}

record! {
    /// Connexion Socket.IO.
    pub struct SioOptions {
        /// Version du protocole : 2, 3 ou 4.
        #[schemars(extend("default" = 4))]
        def(4u32) version: u32 = "version",
        opt path: Option<String> = "path",
        opt namespace: Option<String> = "namespace",
        /// Transports essayés dans l'ordre ; vide : WebSocket puis polling.
        #[schemars(default)]
        list transports: Vec<SioTransport> = "transports",
        /// Parser du serveur (`socket.io-msgpack-parser`).
        #[schemars(extend("default" = "json"))]
        def(SioParser::Json) parser: SioParser = "parser",
        /// Payload d'authentification du namespace (versions 3 et 4).
        opt auth: Option<Any> = "auth",
        /// Événements écoutés ; vide : tous.
        #[schemars(default)]
        list listen: Vec<String> = "listen",
    }
}

record! {
    /// Émission enregistrée.
    pub struct SioEmit {
        opt name: Option<String> = "name",
        req event: String = "event",
        #[schemars(default)]
        list args: Vec<Any> = "args",
        /// Attendre l'acquittement du serveur.
        #[schemars(extend("default" = false))]
        def(false) ack: bool = "ack",
        opt ack_timeout_ms: Option<u64> = "ackTimeoutMs",
    }
}

record! {
    /// Socket.IO `*.sio.yaml` (plan 44).
    pub struct SioRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req url: String = "url",
        #[schemars(default)]
        list params: Vec<KeyValue> = "params",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt auth: Option<Auth> = "auth",
        opt socketio: Option<SioOptions> = "socketio",
        opt settings: Option<RealtimeSettings> = "settings",
        #[schemars(default)]
        list emits: Vec<SioEmit> = "emits",
        #[schemars(default)]
        list on_open: Vec<OpenAction> = "onOpen",
        opt scripts: Option<RealtimeScripts> = "scripts",
        opt docs: Option<String> = "docs",
    }
}

record! {
    /// Réglages d'un appel gRPC.
    pub struct GrpcSettings {
        opt deadline_ms: Option<u64> = "deadlineMs",
        opt connect_timeout_ms: Option<u64> = "connectTimeoutMs",
        /// Absent : d'après le schéma de l'URL, TLS sur le port 443.
        opt tls: Option<bool> = "tls",
        opt verify_tls: Option<bool> = "verifyTls",
        opt max_message_bytes: Option<u64> = "maxMessageBytes",
    }
}

record! {
    /// Appel gRPC `*.grpc.yaml` (plan 47).
    pub struct GrpcRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req url: String = "url",
        /// Fichier `.proto` de la collection ; absent : server reflection.
        opt proto: Option<String> = "proto",
        req service: String = "service",
        req method: String = "method",
        #[schemars(default)]
        list metadata: Vec<KeyValue> = "metadata",
        opt auth: Option<Auth> = "auth",
        opt settings: Option<GrpcSettings> = "settings",
        opt message: Option<String> = "message",
        /// Messages envoyés l'un après l'autre (streaming client).
        #[schemars(default)]
        list messages: Vec<String> = "messages",
        opt scripts: Option<RealtimeScripts> = "scripts",
        opt docs: Option<String> = "docs",
    }
}

string_enum! {
    /// Version de MQTT.
    pub enum MqttVersion { V311 = "3.1.1", V5 = "5" }
}

record! {
    /// Message publié par le broker si la connexion est coupée.
    pub struct MqttWill {
        req topic: String = "topic",
        opt payload: Option<String> = "payload",
        #[schemars(extend("default" = 0))]
        def(0u32) qos: u32 = "qos",
        #[schemars(extend("default" = false))]
        def(false) retain: bool = "retain",
    }
}

record! {
    /// Abonnement ; `+` et `#` acceptés.
    pub struct MqttSubscription {
        req topic: String = "topic",
        #[schemars(extend("default" = 0))]
        def(0u32) qos: u32 = "qos",
    }
}

record! {
    /// Propriétés MQTT 5 d'une publication.
    pub struct MqttProperties {
        opt content_type: Option<String> = "contentType",
        opt response_topic: Option<String> = "responseTopic",
        opt correlation_data: Option<String> = "correlationData",
        opt message_expiry_secs: Option<u32> = "messageExpirySecs",
        #[schemars(default)]
        list user: Vec<KeyValue> = "user",
    }
}

record! {
    /// Publication enregistrée.
    pub struct MqttPublish {
        opt name: Option<String> = "name",
        req topic: String = "topic",
        #[schemars(extend("default" = 0))]
        def(0u32) qos: u32 = "qos",
        #[schemars(extend("default" = false))]
        def(false) retain: bool = "retain",
        opt payload: Option<String> = "payload",
        opt properties: Option<MqttProperties> = "properties",
    }
}

record! {
    /// Client MQTT `*.mqtt.yaml` (plan 48).
    pub struct MqttRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        /// `mqtt://`, `mqtts://`, `ws://` ou `wss://`.
        req broker: String = "broker",
        #[schemars(extend("default" = "5"))]
        def(MqttVersion::V5) version: MqttVersion = "version",
        opt client_id: Option<String> = "clientId",
        opt username: Option<String> = "username",
        opt password: Option<String> = "password",
        opt keep_alive_secs: Option<u32> = "keepAliveSecs",
        #[schemars(extend("default" = true))]
        def(true) clean_session: bool = "cleanSession",
        opt will: Option<MqttWill> = "will",
        opt settings: Option<RealtimeSettings> = "settings",
        #[schemars(default)]
        list subscriptions: Vec<MqttSubscription> = "subscriptions",
        #[schemars(default)]
        list publishes: Vec<MqttPublish> = "publishes",
        /// Publications envoyées à la connexion, une fois les abonnements demandés.
        #[schemars(default)]
        list on_open: Vec<OpenAction> = "onOpen",
        opt scripts: Option<RealtimeScripts> = "scripts",
        opt docs: Option<String> = "docs",
    }
}

string_enum! {
    /// Forme de l'API d'un modèle de langage.
    pub enum LlmProvider {
        Openai = "openai",
        Anthropic = "anthropic",
        Ollama = "ollama",
        /// API d'un autre fournisseur, compatible avec celle d'OpenAI.
        Compatible = "compatible",
    }
}

string_enum! {
    /// Auteur d'un message.
    pub enum LlmRole {
        System = "system",
        User = "user",
        Assistant = "assistant",
        Tool = "tool",
    }
}

record! {
    /// Paramètres de génération ; les autres clés sont envoyées telles quelles.
    pub struct LlmParams {
        opt temperature: Option<f64> = "temperature",
        opt top_p: Option<f64> = "topP",
        opt max_tokens: Option<u32> = "maxTokens",
        #[schemars(extend("default" = true))]
        def(true) stream: bool = "stream",
    }
}

record! {
    /// Appel d'outil demandé par le modèle, rappelé dans la conversation.
    pub struct LlmToolCall {
        req id: String = "id",
        req name: String = "name",
        /// Arguments, en JSON.
        req arguments: String = "arguments",
    }
}

record! {
    /// Message d'une conversation.
    pub struct LlmMessage {
        req role: LlmRole = "role",
        req content: String = "content",
        /// Message `assistant` : outils demandés.
        #[schemars(default)]
        list tool_calls: Vec<LlmToolCall> = "toolCalls",
        /// Message `tool` : appel auquel il répond.
        opt tool_call_id: Option<String> = "toolCallId",
    }
}

record! {
    /// Outil proposé au modèle ; jamais exécuté.
    pub struct LlmTool {
        req name: String = "name",
        opt description: Option<String> = "description",
        /// JSON Schema des arguments.
        opt input_schema: Option<Any> = "inputSchema",
    }
}

record! {
    /// Prix par million de tokens, pour le coût estimé.
    pub struct LlmPricing {
        #[schemars(extend("default" = 0.0))]
        def(0.0) input_per_mtok: f64 = "inputPerMTok",
        #[schemars(extend("default" = 0.0))]
        def(0.0) output_per_mtok: f64 = "outputPerMTok",
    }
}

record! {
    /// Requête à un modèle de langage `*.llm.yaml` (plan 50).
    pub struct LlmRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req provider: LlmProvider = "provider",
        /// Adresse de base ou complète ; absente : celle du fournisseur.
        opt url: Option<String> = "url",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt auth: Option<Auth> = "auth",
        req model: String = "model",
        opt params: Option<LlmParams> = "params",
        opt system: Option<String> = "system",
        #[schemars(default)]
        list messages: Vec<LlmMessage> = "messages",
        #[schemars(default)]
        list tools: Vec<LlmTool> = "tools",
        opt pricing: Option<LlmPricing> = "pricing",
        opt settings: Option<RequestDefaults> = "settings",
        opt docs: Option<String> = "docs",
    }
}

string_enum! {
    /// Transport d'un serveur MCP.
    pub enum McpTransport { Stdio = "stdio", Http = "http" }
}

string_enum! {
    /// Élément appelé d'un serveur MCP.
    pub enum McpKind { Tool = "tool", Resource = "resource", Prompt = "prompt" }
}

record! {
    /// Appel enregistré.
    pub struct McpCall {
        req name: String = "name",
        def(McpKind::Tool) kind: McpKind = "kind",
        /// Nom de l'outil ou du prompt, URI de la ressource.
        req target: String = "target",
        /// Arguments en JSON.
        opt arguments: Option<String> = "arguments",
    }
}

record! {
    /// Serveur MCP à tester `*.mcp.yaml` (plan 51).
    pub struct McpRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req transport: McpTransport = "transport",
        opt command: Option<String> = "command",
        #[schemars(default)]
        list args: Vec<String> = "args",
        #[schemars(default)]
        list env: Vec<KeyValue> = "env",
        opt url: Option<String> = "url",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt auth: Option<Auth> = "auth",
        opt protocol_version: Option<String> = "protocolVersion",
        #[schemars(default)]
        list calls: Vec<McpCall> = "calls",
        opt settings: Option<RequestDefaults> = "settings",
        opt docs: Option<String> = "docs",
    }
}
