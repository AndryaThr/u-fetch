//! Automatisations `automations/*.auto.yaml` (plans 31 à 33) : étapes
//! séquentielles, passage des sorties, temps, erreurs, boucles, groupes,
//! pagination et fichiers de sortie.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::collection::{FORMAT, GraphqlRequest, Request, SoapRequest};
use crate::error::CoreError;
use crate::expect::Expect;
use crate::node::{Map, Node};
use crate::protocol::{
    GrpcRequest, McpCall, McpRequest, MqttPublish, MqttRequest, RealtimeMessage, SioEmit,
    SioRequest, SseRequest, WsRequest,
};
use crate::record::{FromNode, Named, ToNode, child, invalid, mapping};
use crate::{record, string_enum};

record! {
    /// Automatisation `automations/*.auto.yaml`.
    pub struct Automation {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt docs: Option<String> = "docs",
        #[schemars(default)]
        list inputs: Vec<Input> = "inputs",
        opt defaults: Option<Defaults> = "defaults",
        /// Durée maximale de toute l'exécution : arrêt propre au-delà.
        opt max_duration_ms: Option<u64> = "maxDurationMs",
        #[schemars(default)]
        list steps: Vec<Step> = "steps",
        /// Fichiers écrits à la fin de l'automatisation.
        #[schemars(default)]
        list outputs: Vec<Output> = "outputs",
    }
}

record! {
    /// Entrée `{{inputs.<nom>}}`, fournie au lancement.
    pub struct Input {
        req name: String = "name",
        opt description: Option<String> = "description",
        opt default: Option<String> = "default",
        /// Valeur masquée partout.
        #[schemars(extend("default" = false))]
        def(false) secret: bool = "secret",
    }
}

string_enum! {
    /// Suite donnée à l'échec d'une étape.
    pub enum OnError { Stop = "stop", Continue = "continue" }
}

record! {
    /// Réglages communs à toutes les étapes.
    pub struct Defaults {
        /// Attente entre la fin d'une requête et le début de la suivante.
        opt delay_ms: Option<Delay> = "delayMs",
        opt timeout_ms: Option<u64> = "timeoutMs",
        opt connect_timeout_ms: Option<u64> = "connectTimeoutMs",
        opt rate_limit: Option<RateLimit> = "rateLimit",
        opt on_error: Option<OnError> = "onError",
    }
}

record! {
    /// Au plus `requests` requêtes par fenêtre glissante de `perSeconds` secondes.
    pub struct RateLimit {
        req requests: u32 = "requests",
        req per_seconds: f64 = "perSeconds",
    }
}

record! {
    /// Nouvelles tentatives après un statut ou un dépassement de temps.
    pub struct Retry {
        req max: u32 = "max",
        opt backoff_ms: Option<u64> = "backoffMs",
        /// Multiplicateur de l'attente à chaque tentative (1 : constante).
        opt factor: Option<f64> = "factor",
        #[schemars(default)]
        list on_status: Vec<u16> = "onStatus",
        #[schemars(extend("default" = false))]
        def(false) on_timeout: bool = "onTimeout",
    }
}

record! {
    /// Relance une étape de connexion puis rejoue la requête, une seule fois.
    pub struct Reauth {
        /// Statuts qui déclenchent la relance (401 par défaut).
        #[schemars(default)]
        list on_status: Vec<u16> = "onStatus",
        req rerun: String = "rerun",
    }
}

string_enum! {
    /// Où lire la valeur extraite.
    pub enum ExtractFrom {
        Body = "body",
        Header = "header",
        Cookie = "cookie",
        Status = "status",
        Regex = "regex",
        Script = "script",
    }
}

string_enum! {
    /// Où enregistrer une valeur extraite, en plus du contexte de l'exécution.
    pub enum SaveTo { Environment = "environment" }
}

record! {
    /// Valeur tirée d'une réponse. Sans valeur ni `default`, l'étape échoue.
    pub struct Extractor {
        req from: ExtractFrom = "from",
        /// JSONPath du body.
        opt path: Option<String> = "path",
        /// XPath du body XML.
        opt xpath: Option<String> = "xpath",
        /// Préfixes du XPath. Ceux de la réponse sont déjà connus.
        #[schemars(default)]
        def(Named::default()) namespaces: Named<String> = "namespaces",
        /// Nom du header ou du cookie.
        opt name: Option<String> = "name",
        opt pattern: Option<String> = "pattern",
        /// Groupe de `pattern` (par défaut : le premier s'il existe).
        opt group: Option<u32> = "group",
        opt code: Option<String> = "code",
        opt default: Option<String> = "default",
        /// Valeur masquée partout.
        #[schemars(extend("default" = false))]
        def(false) secret: bool = "secret",
        opt save_to: Option<SaveTo> = "saveTo",
    }
}

string_enum! {
    /// Suite donnée à l'échec d'une itération. `retry` la rejoue une fois, puis
    /// arrête la boucle si elle échoue encore.
    pub enum LoopError { Stop = "stop", Skip = "skip", Retry = "retry" }
}

record! {
    /// Boucle d'une étape ou d'un groupe : un seul de `forEach`, `times`,
    /// `while` et `until`.
    pub struct Loop {
        opt for_each: Option<LoopSource> = "forEach",
        /// Nom de l'élément : `{{loop.<as>}}` (par défaut `item`).
        opt name: Option<String> = "as",
        opt times: Option<u32> = "times",
        /// Condition lue avant chaque itération.
        opt while_: Option<String> = "while",
        /// Condition lue après chaque itération.
        opt until: Option<String> = "until",
        /// Obligatoire avec `while` et `until`, qui échouent s'il est atteint.
        opt max_iterations: Option<u32> = "maxIterations",
        /// Attente entre deux itérations et entre deux requêtes d'un groupe.
        opt delay_ms: Option<Delay> = "delayMs",
        /// Condition lue après chaque itération : vraie, la boucle se termine.
        opt break_when: Option<String> = "breakWhen",
        opt on_error: Option<LoopError> = "onError",
        /// Itérations simultanées (plan 58) ; séquentiel jusque-là.
        opt concurrency: Option<u32> = "concurrency",
    }
}

record! {
    /// Étapes répétées ou exécutées ensemble.
    pub struct Group {
        #[schemars(default)]
        list steps: Vec<Step> = "steps",
    }
}

record! {
    /// Branche conditionnelle d'une étape `branch` : la première condition vraie
    /// l'emporte, sinon `else: true`.
    pub struct Branch {
        opt when: Option<String> = "when",
        /// Repli quand aucune condition n'est vraie ; doit valoir `true` et venir en dernier.
        opt else_: Option<bool> = "else",
        #[schemars(default)]
        list steps: Vec<Step> = "steps",
    }
}

record! {
    /// Branche d'une étape `parallel`.
    pub struct ParallelBranch {
        #[schemars(default)]
        list steps: Vec<Step> = "steps",
    }
}

string_enum! {
    /// Condition de réussite d'une jonction de branches parallèles.
    pub enum Join { All = "all", Any = "any" }
}

record! {
    /// Message attendu : le premier, après le dernier déjà lu, qui remplit
    /// toutes les conditions.
    pub struct RealtimeExpect {
        /// Nom d'événement (SSE, Socket.IO) ou topic (MQTT).
        opt event: Option<String> = "event",
        /// Valeur comparée : JSONPath du contenu ; absent : tout le texte.
        opt path: Option<String> = "path",
        opt equals: Option<String> = "equals",
        opt contains: Option<String> = "contains",
        /// Expression régulière.
        opt pattern: Option<String> = "pattern",
        /// Attendre la réponse au dernier message envoyé (acquittement ou
        /// identifiant commun).
        #[schemars(extend("default" = false))]
        def(false) reply: bool = "reply",
        /// 5 000 ms par défaut.
        opt timeout_ms: Option<u64> = "timeoutMs",
    }
}

record! {
    /// Attente d'une durée (`ms`) ou d'un nombre de messages (`messages`).
    pub struct RealtimeWait {
        opt ms: Option<u64> = "ms",
        opt messages: Option<u32> = "messages",
        /// Limite de l'attente de `messages` : 30 000 ms par défaut.
        opt timeout_ms: Option<u64> = "timeoutMs",
    }
}

record! {
    /// Fermeture d'une connexion.
    pub struct RealtimeClose {
        opt code: Option<u16> = "code",
        opt reason: Option<String> = "reason",
    }
}

record! {
    /// Action d'une étape sur sa connexion ; une seule clé par action.
    pub struct RealtimeAction {
        /// Message ou émission enregistrés dans la requête, par leur nom.
        opt message: Option<String> = "message",
        opt send: Option<RealtimeMessage> = "send",
        opt emit: Option<SioEmit> = "emit",
        /// Publication MQTT.
        opt publish: Option<MqttPublish> = "publish",
        /// Appel à un serveur MCP.
        opt call: Option<McpCall> = "call",
        opt expect: Option<RealtimeExpect> = "expect",
        opt wait: Option<RealtimeWait> = "wait",
        /// `true` : plus de messages du client, la réponse suit (streaming gRPC).
        opt end: Option<bool> = "end",
        opt close: Option<RealtimeClose> = "close",
    }
}

impl RealtimeAction {
    /// Vrai si l'action a une clé, et une seule.
    pub fn is_single(&self) -> bool {
        let keys = [
            self.message.is_some(),
            self.send.is_some(),
            self.emit.is_some(),
            self.publish.is_some(),
            self.call.is_some(),
            self.expect.is_some(),
            self.wait.is_some(),
            self.end.is_some(),
            self.close.is_some(),
        ];
        keys.into_iter().filter(|key| *key).count() == 1
    }
}

record! {
    /// Étape : une requête de la collection (`request`), une requête intégrée
    /// (`http`, `graphql`, `soap`) ou un groupe d'étapes (`group`).
    pub struct Step {
        req id: String = "id",
        /// Condition `{{ … }}` : fausse, l'étape est ignorée.
        opt condition: Option<String> = "if",
        /// Répétition de l'étape ou du groupe.
        opt looping: Option<Loop> = "loop",
        opt group: Option<Group> = "group",
        /// Choix conditionnel : la première condition vraie, sinon `else`.
        opt branch: Option<Vec<Branch>> = "branch",
        /// Branches exécutées simultanément, puis réunies.
        opt parallel: Option<Vec<ParallelBranch>> = "parallel",
        /// Jonction des branches parallèles : `all` (défaut) ou `any`.
        opt join: Option<Join> = "join",
        /// Identifiant d'une requête de la collection.
        opt request: Option<String> = "request",
        /// Champs remplacés dans la requête référencée ; les listes sont
        /// fusionnées par `name`.
        opt overrides: Option<Patch> = "override",
        opt http: Option<InlineRequest> = "http",
        opt graphql: Option<Inline<GraphqlRequest>> = "graphql",
        opt soap: Option<Inline<SoapRequest>> = "soap",
        /// Connexions intégrées (plan 41).
        opt ws: Option<Inline<WsRequest>> = "ws",
        opt sse: Option<Inline<SseRequest>> = "sse",
        opt sio: Option<Inline<SioRequest>> = "sio",
        /// Appel gRPC intégré (plan 47).
        opt grpc: Option<Inline<GrpcRequest>> = "grpc",
        /// Connexion MQTT intégrée (plan 48).
        opt mqtt: Option<Inline<MqttRequest>> = "mqtt",
        /// Serveur MCP intégré (plan 51).
        opt mcp: Option<Inline<McpRequest>> = "mcp",
        /// Nom d'une connexion gardée ouverte après l'étape. Sans requête,
        /// l'étape reprend cette connexion.
        opt connection: Option<String> = "connection",
        /// Ce que fait l'étape sur sa connexion, dans l'ordre.
        #[schemars(default)]
        list actions: Vec<RealtimeAction> = "actions",
        /// Variables visibles pendant cette étape seulement.
        #[schemars(default)]
        def(Named::default()) with: Named<String> = "with",
        /// Attente supplémentaire avant cette étape.
        opt delay_before_ms: Option<u64> = "delayBeforeMs",
        /// Attente après cette étape, avant la suivante.
        opt delay_ms: Option<Delay> = "delayMs",
        opt timeout_ms: Option<u64> = "timeoutMs",
        opt connect_timeout_ms: Option<u64> = "connectTimeoutMs",
        opt rate_limit: Option<RateLimit> = "rateLimit",
        opt expect: Option<Expect> = "expect",
        #[schemars(default)]
        def(Named::default()) extract: Named<Extractor> = "extract",
        opt retry: Option<Retry> = "retry",
        opt reauth: Option<Reauth> = "reauth",
        opt on_error: Option<OnError> = "onError",
        /// Éléments à cumuler dans `steps.<id>.collected` : JSONPath, ou XPath (`/…`).
        opt collect: Option<String> = "collect",
        /// Parcours des pages d'une liste.
        opt paginate: Option<Paginate> = "paginate",
        /// Fichiers écrits à chaque exécution de l'étape.
        #[schemars(default)]
        list outputs: Vec<Output> = "outputs",
    }
}

string_enum! {
    /// Façon de passer à la page suivante.
    pub enum PaginateKind {
        /// `param` vaut `start`, puis augmente de `step`.
        Page = "page",
        /// `param` augmente de `limit`.
        Offset = "offset",
        /// `param` reçoit le curseur lu dans la réponse par `nextFrom`.
        Cursor = "cursor",
        /// Lien `rel="next"` du header `Link` (RFC 8288).
        LinkHeader = "link-header",
        /// URL lue dans la réponse par `nextFrom`.
        NextUrl = "next-url",
        /// Connexion GraphQL (`pageInfo { hasNextPage endCursor }`) : `variable`
        /// reçoit le curseur.
        Relay = "relay",
    }
}

record! {
    /// Pagination : l'étape est renvoyée page après page.
    pub struct Paginate {
        req kind: PaginateKind = "type",
        /// Paramètre de requête modifié (`page`, `offset` et `cursor`).
        opt param: Option<String> = "param",
        /// Première valeur : 1 pour `page`, 0 pour `offset`.
        opt start: Option<u64> = "start",
        /// Pas de `page` (1 par défaut).
        opt step: Option<u64> = "step",
        /// Paramètre de requête (ou variable GraphQL, pour `relay`) qui porte `limit`.
        opt limit_param: Option<String> = "limitParam",
        /// Éléments par page. Avec `collect`, une page plus courte est la dernière.
        opt limit: Option<u64> = "limit",
        /// Curseur ou URL de la page suivante ; absent de la réponse, c'est la fin.
        opt next_from: Option<NextFrom> = "nextFrom",
        /// `relay` : JSONPath de la connexion, `$.data.products`.
        opt connection: Option<String> = "connection",
        /// `relay` : variable GraphQL du curseur (`after` par défaut).
        opt variable: Option<String> = "variable",
        /// Condition lue après chaque page : vraie, c'était la dernière.
        opt stop_when: Option<String> = "stopWhen",
        /// Nombre maximal de pages, obligatoire si rien d'autre ne borne l'étape.
        opt max_pages: Option<u32> = "maxPages",
    }
}

string_enum! {
    /// Format d'un fichier de sortie.
    pub enum OutputFormat { Json = "json", Jsonl = "jsonl", Csv = "csv", Raw = "raw" }
}

string_enum! {
    /// Que faire d'un fichier déjà présent. `timestamped` ajoute la date au nom.
    pub enum OutputMode {
        Overwrite = "overwrite",
        Append = "append",
        Timestamped = "timestamped",
    }
}

record! {
    /// Fichier écrit par une automatisation ou une étape.
    pub struct Output {
        /// `steps.<id>.collected`, `steps.<id>.body`, `steps.<id>.<extrait>`, ou
        /// `all` pour le rapport complet.
        req from: String = "from",
        /// Chemin relatif à la collection, ou absolu ; variables autorisées.
        req file: String = "file",
        /// D'après l'extension du fichier si absent.
        opt format: Option<OutputFormat> = "format",
        /// Colonnes du CSV ; par défaut celles de la première page.
        #[schemars(default)]
        list columns: Vec<String> = "columns",
        /// Séparateur du CSV (`,` par défaut).
        opt separator: Option<String> = "separator",
        #[schemars(extend("default" = true))]
        def(true) header: bool = "header",
        opt mode: Option<OutputMode> = "mode",
        /// Un fichier par page plutôt qu'un seul pour toutes.
        #[schemars(extend("default" = false))]
        def(false) per_page: bool = "perPage",
        /// Écrit aussi les valeurs secrètes, masquées sinon.
        #[schemars(extend("default" = false))]
        def(false) include_secrets: bool = "includeSecrets",
    }
}

/// Vrai pour un XPath, là où un JSONPath (`$…`) est aussi admis.
pub fn is_xpath(path: &str) -> bool {
    path.trim_start().starts_with('/')
}

/// Où lire la suite d'une pagination : JSONPath ou XPath du body, ou extracteur complet.
#[derive(Debug, Clone, PartialEq)]
pub enum NextFrom {
    Path(String),
    Extractor(Box<Extractor>),
}

impl NextFrom {
    pub fn extractor(&self) -> Cow<'_, Extractor> {
        match self {
            NextFrom::Extractor(extractor) => Cow::Borrowed(extractor),
            NextFrom::Path(path) => Cow::Owned(Extractor {
                from: ExtractFrom::Body,
                path: (!is_xpath(path)).then(|| path.clone()),
                xpath: is_xpath(path).then(|| path.clone()),
                namespaces: Named::default(),
                name: None,
                pattern: None,
                group: None,
                code: None,
                default: None,
                secret: false,
                save_to: None,
                extra: Map::new(),
            }),
        }
    }
}

impl FromNode for NextFrom {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        match node {
            Node::Map(_) => {
                Extractor::from_node(node, field).map(|e| NextFrom::Extractor(Box::new(e)))
            }
            scalar => String::from_node(scalar, field).map(NextFrom::Path),
        }
    }
}

impl ToNode for NextFrom {
    fn to_node(&self) -> Node {
        match self {
            NextFrom::Path(path) => path.to_node(),
            NextFrom::Extractor(extractor) => extractor.to_node(),
        }
    }
}

impl JsonSchema for NextFrom {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("NextFrom")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let extractor = generator.subschema_for::<Extractor>();
        json_schema!({
            "description": "JSONPath du body, ou extracteur complet.",
            "anyOf": [{ "type": "string" }, extractor]
        })
    }
}

/// Liste parcourue par `forEach`.
#[derive(Debug, Clone, PartialEq)]
pub enum LoopSource {
    /// Expression `{{ … }}` : sortie d'étape ou entrée.
    Expression(String),
    /// Éléments écrits dans l'automatisation.
    List(Vec<Node>),
    /// Fichier `.csv` ou `.json` de la collection, un objet par ligne.
    File(String),
}

impl FromNode for LoopSource {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        match node {
            Node::Seq(items) => Ok(LoopSource::List(items)),
            Node::Map(mut map) => {
                let path = child(field, "file");
                let file = map
                    .take("file")
                    .ok_or_else(|| crate::record::missing(&path))?;
                String::from_node(file, &path).map(LoopSource::File)
            }
            scalar => String::from_node(scalar, field).map(LoopSource::Expression),
        }
    }
}

impl ToNode for LoopSource {
    fn to_node(&self) -> Node {
        match self {
            LoopSource::Expression(text) => text.to_node(),
            LoopSource::List(items) => Node::Seq(items.clone()),
            LoopSource::File(file) => {
                let mut map = Map::new();
                map.push("file", file.to_node());
                Node::Map(map)
            }
        }
    }
}

impl JsonSchema for LoopSource {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("LoopSource")
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Expression `{{ … }}`, liste écrite, ou fichier CSV/JSON de la collection.",
            "anyOf": [
                { "type": "string" },
                { "type": "array" },
                {
                    "type": "object",
                    "properties": { "file": { "type": "string" } },
                    "required": ["file"]
                }
            ]
        })
    }
}

/// Attente fixe, ou tirée au hasard entre deux bornes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delay {
    Fixed(u64),
    Range { min: u64, max: u64 },
}

impl FromNode for Delay {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        let Node::Map(mut map) = node else {
            return u64::from_node(node, field).map(Delay::Fixed);
        };
        let mut bound = |key: &str| {
            let path = child(field, key);
            let node = map.take(key).ok_or_else(|| crate::record::missing(&path))?;
            u64::from_node(node, &path)
        };
        let (min, max) = (bound("min")?, bound("max")?);
        if min > max {
            return Err(invalid(&child(field, "min"), "min ≤ max"));
        }
        Ok(Delay::Range { min, max })
    }
}

impl ToNode for Delay {
    fn to_node(&self) -> Node {
        match self {
            Delay::Fixed(ms) => ms.to_node(),
            Delay::Range { min, max } => {
                let mut map = Map::new();
                map.push("min", min.to_node());
                map.push("max", max.to_node());
                Node::Map(map)
            }
        }
    }
}

impl JsonSchema for Delay {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Delay")
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Attente en millisecondes, fixe ou tirée au hasard entre deux bornes.",
            "anyOf": [
                { "type": "integer", "minimum": 0 },
                {
                    "type": "object",
                    "properties": {
                        "min": { "type": "integer", "minimum": 0 },
                        "max": { "type": "integer", "minimum": 0 }
                    },
                    "required": ["min", "max"]
                }
            ]
        })
    }
}

/// Fichier de requête intégré à une étape, dont `format`, `id` et `name` sont
/// facultatifs, l'étape en tenant lieu.
#[derive(Debug, Clone, PartialEq)]
pub struct Inline<T>(pub T);

pub type InlineRequest = Inline<Request>;

const OWN: [&str; 3] = ["format", "id", "name"];

impl<T: FromNode> FromNode for Inline<T> {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        let mut map = mapping(node, field)?;
        if map.get("format").is_none() {
            map.push("format", FORMAT.to_node());
        }
        for key in ["id", "name"] {
            if map.get(key).is_none() {
                map.push(key, Node::string(""));
            }
        }
        T::from_node(Node::Map(map), field).map(Inline)
    }
}

impl<T: ToNode> ToNode for Inline<T> {
    fn to_node(&self) -> Node {
        let Node::Map(mut map) = self.0.to_node() else {
            unreachable!("une requête est une table")
        };
        map.take("format");
        for key in ["id", "name"] {
            if matches!(map.get(key), Some(Node::Scalar(text)) if text.text.is_empty()) {
                map.take(key);
            }
        }
        Node::Map(map)
    }
}

impl<T: JsonSchema> JsonSchema for Inline<T> {
    fn schema_name() -> Cow<'static, str> {
        format!("Inline{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = T::json_schema(generator);
        if let Some(required) = schema.get_mut("required").and_then(|r| r.as_array_mut()) {
            required.retain(|key| !key.as_str().is_some_and(|key| OWN.contains(&key)));
        }
        schema
    }
}

/// Champs quelconques d'une requête, à fusionner sur celle de la collection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Patch(pub Map);

impl FromNode for Patch {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        mapping(node, field).map(Patch)
    }
}

impl ToNode for Patch {
    fn to_node(&self) -> Node {
        Node::Map(self.0.clone())
    }
}

impl JsonSchema for Patch {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("RequestPatch")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = Request::json_schema(generator);
        schema.remove("required");
        schema
    }
}

impl Patch {
    /// Applique les champs sur `base` : les tables sont fusionnées clé par clé,
    /// les listes d'éléments nommés par `name`, le reste est remplacé. `null`
    /// retire un champ.
    pub fn apply(&self, base: &mut Node) {
        merge(base, &Node::Map(self.0.clone()));
    }
}

fn merge(base: &mut Node, patch: &Node) {
    match (base, patch) {
        (Node::Map(base), Node::Map(patch)) => {
            for (key, value) in &patch.0 {
                if is_null(value) {
                    base.0.retain(|(name, _)| name != key);
                    continue;
                }
                match base.0.iter_mut().find(|(name, _)| name == key) {
                    Some((_, current)) => merge(current, value),
                    None => base.push(key.clone(), value.clone()),
                }
            }
        }
        (Node::Seq(base), Node::Seq(patch)) if named(base) && named(patch) => {
            merge_named(base, patch);
        }
        (base, patch) => *base = patch.clone(),
    }
}

fn is_null(node: &Node) -> bool {
    matches!(node, Node::Scalar(scalar) if scalar.plain && scalar.text == "null")
}

fn name_of(node: &Node) -> Option<&str> {
    let Node::Map(map) = node else { return None };
    match map.get("name") {
        Some(Node::Scalar(name)) => Some(&name.text),
        _ => None,
    }
}

fn named(items: &[Node]) -> bool {
    items.iter().all(|item| name_of(item).is_some())
}

/// Le n-ième élément d'un nom remplace le n-ième du même nom (`tag=a&tag=b`) ;
/// ceux qui manquent sont ajoutés à la fin.
fn merge_named(base: &mut Vec<Node>, patch: &[Node]) {
    let known = base.len();
    let mut taken = vec![false; known];
    for item in patch {
        let found = (0..known).find(|&i| !taken[i] && name_of(&base[i]) == name_of(item));
        match found {
            Some(i) => {
                taken[i] = true;
                merge(&mut base[i], item);
            }
            None => base.push(item.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: Vec<(&str, Node)>) -> Node {
        Node::Map(Map(entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect()))
    }

    fn row(name: &str, value: &str) -> Node {
        map(vec![
            ("name", Node::string(name)),
            ("value", Node::string(value)),
        ])
    }

    #[test]
    fn patch_merges_fields_and_named_lists() {
        let mut base = map(vec![
            ("method", Node::string("GET")),
            (
                "params",
                Node::Seq(vec![row("tag", "a"), row("page", "1"), row("tag", "b")]),
            ),
            ("settings", map(vec![("timeoutMs", Node::plain("5"))])),
        ]);
        let Node::Map(patch) = map(vec![
            ("method", Node::string("POST")),
            (
                "params",
                Node::Seq(vec![row("tag", "x"), row("tag", "y"), row("new", "1")]),
            ),
            ("settings", map(vec![("verifyTls", Node::plain("false"))])),
        ]) else {
            unreachable!()
        };
        Patch(patch).apply(&mut base);
        assert_eq!(
            base,
            map(vec![
                ("method", Node::string("POST")),
                (
                    "params",
                    Node::Seq(vec![
                        row("tag", "x"),
                        row("page", "1"),
                        row("tag", "y"),
                        row("new", "1"),
                    ]),
                ),
                (
                    "settings",
                    map(vec![
                        ("timeoutMs", Node::plain("5")),
                        ("verifyTls", Node::plain("false")),
                    ]),
                ),
            ])
        );
    }

    #[test]
    fn delays_are_fixed_or_bounded() {
        assert_eq!(
            Delay::from_node(Node::plain("20"), "d").unwrap(),
            Delay::Fixed(20)
        );
        let range = |min, max| map(vec![("min", Node::plain(min)), ("max", Node::plain(max))]);
        let delay = Delay::from_node(range("1", "3"), "d").unwrap();
        assert_eq!(delay, Delay::Range { min: 1, max: 3 });
        assert_eq!(delay.to_node(), range("1", "3"));
        assert!(Delay::from_node(range("4", "3"), "d").is_err());
    }

    #[test]
    fn inline_requests_do_not_need_an_identity() {
        let node = map(vec![
            ("method", Node::string("GET")),
            ("url", Node::string("/x")),
        ]);
        let request = InlineRequest::from_node(node.clone(), "http").unwrap();
        assert_eq!(request.0.format, FORMAT);
        assert_eq!(request.to_node(), node);
        assert_eq!(
            InlineRequest::from_node(map(vec![("method", Node::string("GET"))]), "http")
                .unwrap_err()
                .code,
            "format-missing-field"
        );
    }
}
