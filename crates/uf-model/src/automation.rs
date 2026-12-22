//! Automatisations `automations/*.auto.yaml` (plans 31 et 32) : étapes
//! séquentielles, passage des sorties, temps, erreurs, boucles et groupes.
//!
//! Les clés du plan 33 (`paginate`, `outputs`) restent dans `extra` : elles
//! survivent à une réécriture, et l'exécuteur refuse de les ignorer en silence.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::collection::{FORMAT, Request};
use crate::error::CoreError;
use crate::expect::Expect;
use crate::node::{Map, Node};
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
    /// Étape : une requête de la collection (`request`), une requête intégrée
    /// (`http`) ou un groupe d'étapes (`group`).
    pub struct Step {
        req id: String = "id",
        /// Condition `{{ … }}` : fausse, l'étape est ignorée.
        opt condition: Option<String> = "if",
        /// Répétition de l'étape ou du groupe.
        opt looping: Option<Loop> = "loop",
        opt group: Option<Group> = "group",
        /// Identifiant d'une requête de la collection.
        opt request: Option<String> = "request",
        /// Champs remplacés dans la requête référencée ; les listes sont
        /// fusionnées par `name`.
        opt overrides: Option<Patch> = "override",
        opt http: Option<InlineRequest> = "http",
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
        /// JSONPath des éléments à cumuler dans `steps.<id>.collected`.
        opt collect: Option<String> = "collect",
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

/// Requête intégrée à une étape : un `.req.yaml` dont `format`, `id` et `name`
/// sont facultatifs, l'étape en tenant lieu.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineRequest(pub Request);

impl FromNode for InlineRequest {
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
        Request::from_node(Node::Map(map), field).map(InlineRequest)
    }
}

impl ToNode for InlineRequest {
    fn to_node(&self) -> Node {
        let Node::Map(mut map) = self.0.to_node() else {
            unreachable!("une requête est une table")
        };
        map.take("format");
        if self.0.id.is_empty() {
            map.take("id");
        }
        if self.0.name.is_empty() {
            map.take("name");
        }
        Node::Map(map)
    }
}

impl JsonSchema for InlineRequest {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("InlineRequest")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = Request::json_schema(generator);
        let required = json_schema!({ "required": ["method", "url"] }).remove("required");
        if let Some(required) = required {
            schema.insert("required".into(), required);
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
