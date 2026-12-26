//! Types échangés avec les scripts (JSON des deux côtés).

use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};

/// Phase d'exécution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Phase {
    PreRequest,
    PostResponse,
}

impl Phase {
    /// `pm.info.eventName`.
    pub fn event_name(self) -> &'static str {
        match self {
            Phase::PreRequest => "prerequest",
            Phase::PostResponse => "test",
        }
    }
}

/// Dialecte des scripts (`scripts.dialect` d'une collection importée).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Dialect {
    #[default]
    Pm,
    Insomnia,
    Bru,
    Jetbrains,
}

impl Dialect {
    /// Dialecte d'après son nom (`pm` par défaut).
    pub fn parse(name: Option<&str>) -> Self {
        match name.map(str::trim) {
            Some("insomnia") => Dialect::Insomnia,
            Some("bru") | Some("bruno") => Dialect::Bru,
            Some("jetbrains") | Some("http-client") => Dialect::Jetbrains,
            _ => Dialect::Pm,
        }
    }
}

/// Limites d'une exécution (`scripts.timeoutMs`, `scripts.memoryMb`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub timeout: Duration,
    pub memory: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_millis(10_000),
            memory: 64 * 1024 * 1024,
        }
    }
}

/// Un script et sa provenance (collection, dossier, requête).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptSource {
    /// Chemin du fichier qui porte le script (`collection/_folder.yaml`…).
    pub origin: String,
    pub code: String,
}

/// Une valeur JSON quelconque lue comme texte (un nombre écrit par un script…).
fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    })
}

/// Entrée clé/valeur (header, champ urlencoded) au format du SDK Postman.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptPair {
    #[serde(deserialize_with = "text")]
    pub key: String,
    #[serde(default, deserialize_with = "text")]
    pub value: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

/// Champ de formulaire multipart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptFormField {
    #[serde(deserialize_with = "text")]
    pub key: String,
    #[serde(default, deserialize_with = "text")]
    pub value: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

/// Body d'une requête au format du SDK Postman.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub urlencoded: Vec<ScriptPair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formdata: Vec<ScriptFormField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub graphql: Option<serde_json::Value>,
}

/// Requête vue (et modifiable en pre-request) par le script.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub url: String,
    pub method: String,
    #[serde(default)]
    pub header: Vec<ScriptPair>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<ScriptBody>,
}

/// Réponse vue par un script post-response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptResponse {
    pub code: u16,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// Body en texte (UTF-8, remplacement des octets invalides).
    #[serde(default)]
    pub body: String,
    /// Body brut en base64 si ce n'est pas du texte valide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
    /// Durée en millisecondes.
    #[serde(default)]
    pub response_time: f64,
    #[serde(default)]
    pub response_size: u64,
}

/// Cookie de la requête (`pm.cookies`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptCookie {
    pub name: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Variables par portée, dans l'ordre de leurs fichiers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Scopes {
    /// `pm.variables.set` : vit le temps d'une requête (pre-request → tests).
    #[serde(default)]
    pub local: Vec<(String, String)>,
    /// Données d'itération du runner (`pm.iterationData`).
    #[serde(default)]
    pub data: Vec<(String, String)>,
    #[serde(default)]
    pub environment: Vec<(String, String)>,
    #[serde(default)]
    pub collection: Vec<(String, String)>,
    #[serde(default)]
    pub global: Vec<(String, String)>,
}

impl Scopes {
    /// Applique des modifications faites par un script.
    pub fn apply(&mut self, changes: &[VarChange]) {
        for change in changes {
            let scope = match change.scope.as_str() {
                "environment" => &mut self.environment,
                "collection" => &mut self.collection,
                "global" => &mut self.global,
                "local" => &mut self.local,
                _ => continue,
            };
            let at = scope.iter().position(|(name, _)| name == &change.name);
            match (&change.value, at) {
                (Some(value), Some(i)) => scope[i].1 = value.clone(),
                (Some(value), None) => scope.push((change.name.clone(), value.clone())),
                (None, Some(i)) => {
                    scope.remove(i);
                }
                (None, None) => {}
            }
        }
    }
}

/// `pm.info`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptInfo {
    #[serde(default)]
    pub iteration: u32,
    #[serde(default)]
    pub iteration_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// Chemin de la requête dans la collection (`pm.execution.location`).
    #[serde(default)]
    pub location: Vec<String>,
}

/// Ce que voit un script : variables, requête, réponse, cookies, informations.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptContext {
    pub variables: Scopes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_name: Option<String>,
    pub request: ScriptRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<ScriptResponse>,
    #[serde(default)]
    pub cookies: Vec<ScriptCookie>,
    pub info: ScriptInfo,
    /// Sorties des étapes précédentes (`uf.steps`, automatisations) ; `null` ailleurs.
    #[serde(default)]
    pub steps: serde_json::Value,
    /// Message d'une session temps réel (`uf.rt`) ; `null` ailleurs.
    #[serde(default)]
    pub realtime: serde_json::Value,
}

/// Une exécution : les scripts d'une phase, collection → dossiers → requête.
#[derive(Debug, Clone)]
pub struct ScriptJob {
    pub phase: Phase,
    pub dialect: Dialect,
    pub sources: Vec<ScriptSource>,
    pub context: ScriptContext,
    pub limits: Limits,
}

/// Résultat d'un `pm.test`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    #[serde(default)]
    pub skipped: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// Diagnostic de syntaxe d'un éditeur de script (`script_lint`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptDiagnostic {
    pub message: String,
    /// Ligne à 1 base dans le texte édité.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Colonne à 1 base, quand QuickJS la fournit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
}

/// Ligne de la console d'un script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LogEntry {
    pub level: String,
    pub message: String,
}

/// Variable modifiée (`value` absente : supprimée).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct VarChange {
    /// `environment`, `collection` ou `global`.
    pub scope: String,
    pub name: String,
    pub value: Option<String>,
}

/// Sortie nommée `uf.output(name, value)` (automatisations, plan 31).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Output {
    pub name: String,
    pub value: String,
}

/// Requête faite par `pm.sendRequest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SentRequest {
    pub method: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Erreur qui a interrompu un script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptFailure {
    /// `script-error`, `script-timeout` ou `script-memory`.
    #[serde(default = "script_error")]
    pub code: String,
    pub message: String,
    /// Fichier qui porte le script fautif.
    #[serde(default)]
    pub origin: String,
    #[serde(default, skip_serializing)]
    #[cfg_attr(feature = "specta", specta(skip))]
    pub source: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

fn script_error() -> String {
    "script-error".into()
}

/// Rendu personnalisé d'une réponse (`pm.visualizer.set(template, data)`,
/// plan 59). Le rendu a lieu dans une iframe isolée, pas dans le cœur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Visualizer {
    pub template: String,
    #[serde(default)]
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Unknown))]
    pub data: serde_json::Value,
    /// Origines distantes autorisées par la collection (`ufetch.yaml >
    /// visualizer.allowedOrigins`) ; posé par le cœur, vide par défaut.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_origins: Vec<String>,
}

/// Résultat d'une exécution.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptResult {
    #[serde(default)]
    pub tests: Vec<TestResult>,
    #[serde(default)]
    pub logs: Vec<LogEntry>,
    #[serde(default)]
    pub changes: Vec<VarChange>,
    #[serde(default)]
    pub outputs: Vec<Output>,
    #[serde(default)]
    pub sent: Vec<SentRequest>,
    #[serde(default)]
    pub errors: Vec<ScriptFailure>,
    /// `pm.execution.skipRequest()` en pre-request.
    #[serde(default)]
    pub skip: bool,
    /// `setNextRequest` : `Some(None)` arrête le runner.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "next_request"
    )]
    pub next_request: Option<Option<String>>,
    /// Requête après le pre-request (absente en post-response).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<ScriptRequest>,
    /// Variables locales (`pm.variables.set`) à la fin : reprises par la phase suivante.
    #[serde(default)]
    pub locals: Vec<(String, String)>,
    /// Rendu personnalisé posé par `pm.visualizer.set` (plan 59).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visualizer: Option<Visualizer>,
}

impl ScriptResult {
    /// Aucun moteur n'a pu exécuter le script.
    pub(crate) fn unavailable() -> Self {
        Self {
            errors: vec![ScriptFailure {
                code: "script-error".into(),
                message: "script worker unavailable".into(),
                origin: String::new(),
                source: None,
                line: None,
            }],
            ..Self::default()
        }
    }
}

fn next_request<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

impl ScriptResult {
    /// Vrai si aucun test n'a échoué et aucun script n'a levé d'erreur.
    pub fn ok(&self) -> bool {
        self.errors.is_empty() && self.tests.iter().all(|t| t.passed)
    }

    /// Ajoute le résultat d'une autre phase (tests, logs, variables…).
    pub fn extend(&mut self, other: ScriptResult) {
        self.tests.extend(other.tests);
        self.logs.extend(other.logs);
        self.changes.extend(other.changes);
        self.outputs.extend(other.outputs);
        self.sent.extend(other.sent);
        self.errors.extend(other.errors);
        self.skip |= other.skip;
        if other.next_request.is_some() {
            self.next_request = other.next_request;
        }
        if other.request.is_some() {
            self.request = other.request;
        }
        self.locals = other.locals;
        if other.visualizer.is_some() {
            self.visualizer = other.visualizer;
        }
    }
}

/// Requête demandée par `pm.sendRequest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: Option<String>,
    /// Champs texte d'un formulaire multipart.
    #[serde(default)]
    pub form: Vec<(String, String)>,
}

/// Réponse rendue à `pm.sendRequest`.
pub type SendResponse = ScriptResponse;
