//! Exécution d'une automatisation (plans 31 à 33) : étapes dans l'ordre du
//! fichier, boucles et groupes, passage des sorties, attentes annulables,
//! tentatives, reconnexion ; pagination et fichiers de sortie dans [`files`].
//!
//! L'hôte fournit un [`StepExecutor`] (envoi complet : variables, scripts,
//! historique) et pilote l'exécution par un [`Control`]. Aucune valeur secrète
//! ne sort d'ici en clair : ni dans les événements, ni dans le rapport.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uf_model::automation::{
    Automation, Branch, Delay, ExtractFrom, Input, Join, Loop, LoopError, LoopSource, OnError,
    ParallelBranch, RateLimit, Reauth, SaveTo, Step, is_xpath,
};
use uf_model::node::Node;
use uf_model::{CoreError, ErrorArg};
use uf_vars::dynamic::Rng;
use uf_vars::mask;

use crate::expr::{self, Expr, Names, is_reference, text_of};
use crate::extract::{self, Response};
use crate::items::{self, Format, Items};
use crate::output::{Opening, OutputFile, Partial};
use crate::paginate::Position;
pub use crate::validate::check;
use crate::validate::{DEFAULT_ITEM, RESERVED, children, fail, find};
use crate::{ItemResult, IterationSummary, RunReport, RunSummary, RunnerTest};

mod files;

/// Longueur affichée d'une valeur extraite.
const SHOWN_VALUE: usize = 200;

/// Statuts qui déclenchent `reauth` si `onStatus` est absent.
const REAUTH_STATUS: u16 = 401;

// --- Contexte ---

/// Sorties d'une étape exécutée. Celles d'une étape répétée sont de sa dernière
/// itération, sauf `collected` et `iterations` qui couvrent toute la boucle.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepOutput {
    /// Dernière réponse ; absente pour un groupe.
    pub response: Option<Response>,
    pub extracts: Vec<(String, Value)>,
    /// Tableau des éléments de `collect` ; absent si un fichier de sortie est
    /// seul à les lire.
    collected: Option<Value>,
    /// Nombre d'éléments de `collect`.
    count: Option<u64>,
    /// Page demandée par une étape paginée.
    page: Option<Position>,
    /// Tableau des sorties de chaque itération, sans les bodies.
    iterations: Option<Value>,
}

impl StepOutput {
    fn get(&self, segments: &[String]) -> Option<Value> {
        let (output, rest) = segments.split_first()?;
        let response = self.response.as_ref();
        let value = match output.as_str() {
            "status" => Value::from(response?.status),
            "durationMs" => Value::from(response?.duration_ms),
            "body" => Value::from(response?.text()),
            "headers" => {
                let [header] = rest else { return None };
                return response?.header(header).map(Value::from);
            }
            "page" => {
                let (name, rest) = rest.split_first()?;
                let value = match name.as_str() {
                    "body" => Value::from(response?.text()),
                    name => self.page.as_ref()?.get(name)?,
                };
                return descend(&value, rest);
            }
            "collected" => return descend(self.collected.as_ref()?, rest),
            "iterations" => return descend(self.iterations.as_ref()?, rest),
            name => {
                let (_, value) = self.extracts.iter().find(|(key, _)| key == name)?;
                return descend(value, rest);
            }
        };
        descend(&value, rest)
    }

    /// Statut, durée et extraits : ce que retient le détail d'une itération.
    fn brief(&self) -> Map<String, Value> {
        let mut out = Map::new();
        if let Some(response) = &self.response {
            out.insert("status".into(), response.status.into());
            out.insert("durationMs".into(), response.duration_ms.into());
        }
        out.extend(self.extracts.iter().cloned());
        out
    }

    /// `brief`, avec ce qu'une boucle a cumulé.
    fn summary(&self) -> Map<String, Value> {
        let mut out = self.brief();
        for (key, list) in [
            ("collected", &self.collected),
            ("iterations", &self.iterations),
        ] {
            if let Some(list) = list {
                out.insert(key.into(), list.clone());
            }
        }
        out
    }
}

/// `steps.login.user.name` descend dans une valeur structurée.
fn descend(value: &Value, path: &[String]) -> Option<Value> {
    path.iter()
        .try_fold(value, |value, key| match value {
            Value::Object(map) => map.get(key),
            Value::Array(items) => items.get(key.parse::<usize>().ok()?),
            _ => None,
        })
        .cloned()
}

/// Ajoute à une liste du contexte, créée au besoin.
fn push(list: &mut Option<Value>, items: impl IntoIterator<Item = Value>) {
    if let Value::Array(list) = list.get_or_insert_with(|| Value::Array(Vec::new())) {
        list.extend(items);
    }
}

/// Identifiants d'étapes d'une liste, groupes et branches compris.
fn collect_ids(steps: &[Step], out: &mut Vec<String>) {
    for step in steps {
        out.push(step.id.clone());
        for inner in children(step) {
            collect_ids(inner, out);
        }
    }
}

/// Itération en cours d'une boucle.
#[derive(Debug, Clone)]
struct Frame {
    /// Nom de l'élément ; `None` hors de `forEach`.
    name: Option<String>,
    item: Value,
    index: u32,
    count: Option<u32>,
}

/// Entrées et sorties accumulées. Contient des secrets en clair : reste en
/// mémoire, jamais écrit ni envoyé à l'interface.
#[derive(Clone, Default)]
pub struct RunContext {
    inputs: Vec<(String, String)>,
    steps: Vec<(String, StepOutput)>,
    /// Boucles ouvertes, de la plus grande à la plus petite.
    loops: Vec<Frame>,
    secrets: Vec<String>,
}

impl std::fmt::Debug for RunContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunContext").finish_non_exhaustive()
    }
}

impl RunContext {
    pub fn step(&self, id: &str) -> Option<&StepOutput> {
        self.steps.iter().find(|(key, _)| key == id).map(|(_, s)| s)
    }

    /// Valeurs à masquer partout.
    pub fn secrets(&self) -> &[String] {
        &self.secrets
    }

    fn add_secrets(&mut self, values: impl IntoIterator<Item = String>) {
        for value in values {
            if !value.is_empty() && !self.secrets.contains(&value) {
                self.secrets.push(value);
            }
        }
    }

    /// Sorties de l'étape, créées au besoin.
    fn output(&mut self, id: &str) -> &mut StepOutput {
        let index = self
            .steps
            .iter()
            .position(|(key, _)| key == id)
            .unwrap_or_else(|| {
                self.steps.push((id.to_owned(), StepOutput::default()));
                self.steps.len() - 1
            });
        &mut self.steps[index].1
    }

    /// Oublie les sorties d'une étape et de ses sous-étapes.
    fn forget(&mut self, step: &Step) {
        self.steps.retain(|(key, _)| key != &step.id);
        for inner in children(step) {
            for child in inner {
                self.forget(child);
            }
        }
    }

    /// Oublie l'itération précédente, sans toucher à ce que la boucle a cumulé.
    fn forget_iteration(&mut self, step: &Step) {
        let output = self.output(&step.id);
        output.response = None;
        output.extracts.clear();
        for inner in children(step) {
            for child in inner {
                self.forget(child);
            }
        }
    }

    /// Rassemble les sorties d'une branche : seules les étapes qu'elle a
    /// exécutées sont reprises, pour ne pas écraser celles des autres.
    fn absorb(&mut self, other: RunContext, ids: &[String]) {
        for (id, output) in other.steps {
            if !ids.contains(&id) {
                continue;
            }
            match self.steps.iter_mut().find(|(key, _)| key == &id) {
                Some((_, slot)) => *slot = output,
                None => self.steps.push((id, output)),
            }
        }
        self.add_secrets(other.secrets);
    }

    /// Sorties des étapes d'un groupe, par identifiant.
    fn members(&self, steps: &[Step]) -> Value {
        let members = steps.iter().filter_map(|step| {
            let value = match (&step.group, &step.looping) {
                (Some(group), None) => self.members(&group.steps),
                _ => Value::Object(self.step(&step.id)?.summary()),
            };
            Some((step.id.clone(), value))
        });
        Value::Object(members.collect())
    }

    /// Ajoute l'itération qui se termine à `steps.<id>.iterations`.
    fn record_iteration(&mut self, step: &Step) {
        let record = match &step.group {
            Some(group) => self.members(&group.steps),
            None => Value::Object(self.output(&step.id).brief()),
        };
        push(&mut self.output(&step.id).iterations, [record]);
    }

    /// `loop.index`, `loop.count`, `loop.<as>…` et leurs `loop.parent.…`.
    fn loop_value(&self, segments: &[String]) -> Option<Value> {
        let up = segments.iter().take_while(|s| *s == "parent").count();
        let frame = self.loops.iter().rev().nth(up)?;
        let (name, rest) = segments[up..].split_first()?;
        match name.as_str() {
            "index" => Some(frame.index.into()),
            "count" => frame.count.map(Value::from),
            name if frame.name.as_deref() == Some(name) => descend(&frame.item, rest),
            _ => None,
        }
    }

    /// Texte d'une référence `{{steps.…}}`, `{{inputs.…}}` ou `{{loop.…}}`, et
    /// s'il contient un secret. Une valeur absente est une erreur : l'envoyer
    /// vide masquerait la faute.
    pub fn render(&self, token: &str) -> Result<(String, bool), CoreError> {
        let value = Expr::parse(token)?.eval(self);
        if value.is_null() {
            return Err(CoreError::new("automation-value-missing").arg("name", token));
        }
        let text = text_of(&value);
        let secret = self.secrets.iter().any(|secret| text.contains(secret));
        Ok((text, secret))
    }

    /// `uf.steps` des scripts. Sans `collected`, qui peut être très gros, si aucun
    /// d'eux ne le lit.
    pub fn steps_json(&self, collected: bool) -> Value {
        let steps = self.steps.iter().map(|(id, step)| {
            let mut out = if collected {
                step.summary()
            } else {
                step.brief()
            };
            if !collected && let Some(iterations) = &step.iterations {
                out.insert("iterations".into(), iterations.clone());
            }
            if let Some(response) = &step.response {
                let headers = response.headers.iter().cloned();
                out.insert(
                    "headers".into(),
                    headers.map(|(k, v)| (k, Value::from(v))).collect(),
                );
                out.insert("body".into(), response.text().into());
            }
            (id.clone(), Value::Object(out))
        });
        Value::Object(steps.collect())
    }
}

impl Names for RunContext {
    fn get(&self, segments: &[String]) -> Option<Value> {
        let [root, rest @ ..] = segments else {
            return None;
        };
        if root == "loop" {
            return self.loop_value(rest);
        }
        let (name, rest) = rest.split_first()?;
        match root.as_str() {
            "inputs" if rest.is_empty() => {
                let (_, value) = self.inputs.iter().find(|(key, _)| key == name)?;
                Some(Value::from(value.as_str()))
            }
            "steps" => self.step(name)?.get(rest),
            _ => None,
        }
    }
}

/// Références au contexte de l'exécution parmi les jetons `{{ … }}` d'un texte.
pub fn references(text: &str) -> Vec<String> {
    uf_vars::token_names(text)
        .into_iter()
        .filter(|token| is_reference(token))
        .collect()
}

// --- Pilotage ---

#[derive(Debug, Default)]
struct ControlState {
    paused: bool,
    stopped: bool,
    /// Étapes autorisées une à une pendant la pause (pas à pas).
    permits: u32,
}

/// Pause, reprise, pas à pas et arrêt d'une exécution, depuis un autre thread.
#[derive(Debug, Default)]
pub struct Control {
    state: Mutex<ControlState>,
    changed: Condvar,
}

enum Gate {
    Open,
    /// Passage d'une seule étape, l'exécution restant en pause.
    Single,
    Stopped,
}

impl Control {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, ControlState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update(&self, change: impl FnOnce(&mut ControlState)) {
        change(&mut self.state());
        self.changed.notify_all();
    }

    /// Suspend avant l'étape suivante ; la requête en cours va à son terme.
    pub fn pause(&self) {
        self.update(|state| state.paused = true);
    }

    pub fn resume(&self) {
        self.update(|state| {
            state.paused = false;
            state.permits = 0;
        });
    }

    /// Exécute une seule étape, puis se remet en pause.
    pub fn step(&self) {
        self.update(|state| {
            state.paused = true;
            state.permits += 1;
        });
    }

    pub fn stop(&self) {
        self.update(|state| state.stopped = true);
    }

    pub fn stopped(&self) -> bool {
        self.state().stopped
    }

    /// Attend jusqu'à `at` ; faux si l'arrêt a été demandé entre-temps.
    fn wait_until(&self, at: Instant) -> bool {
        let mut state = self.state();
        loop {
            if state.stopped {
                return false;
            }
            let left = at.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Bloque tant que l'exécution est en pause ; `on_pause` est appelé une fois.
    fn gate(&self, on_pause: &mut dyn FnMut()) -> Gate {
        let mut told = false;
        loop {
            let state = self.state();
            if state.stopped {
                return Gate::Stopped;
            }
            if !state.paused {
                return Gate::Open;
            }
            if state.permits > 0 {
                let mut state = state;
                state.permits -= 1;
                return Gate::Single;
            }
            if !told {
                told = true;
                drop(state);
                on_pause();
                continue;
            }
            drop(self.changed.wait(state).unwrap_or_else(|e| e.into_inner()));
        }
    }
}

// --- Hôte ---

/// Ce que l'hôte doit envoyer.
#[derive(Debug)]
pub struct Call<'a> {
    pub automation: &'a Automation,
    pub step: &'a Step,
    pub context: &'a RunContext,
    /// Temps restant avant `maxDurationMs`.
    pub time_left: Option<Duration>,
}

/// Bilan d'un envoi complet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attempt {
    pub tests: Vec<RunnerTest>,
    /// `uf.output(nom, valeur)` des scripts.
    pub outputs: Vec<(String, String)>,
    /// `pm.execution.skipRequest()` : rien n'est parti.
    pub skip: bool,
    /// Valeurs secrètes de la requête envoyée, à masquer dans les fichiers.
    pub secrets: Vec<String>,
    pub error: Option<CoreError>,
}

/// Hôte d'une automatisation : envoi complet, scripts et environnement. Il est
/// partagé par les branches parallèles et les itérations concurrentes.
pub trait StepExecutor: Sync {
    /// Nom lisible de l'étape (celui de sa requête).
    fn name(&self, step: &Step) -> String;

    /// Envoie la requête de l'étape. `on_response` est appelé dès la réponse
    /// reçue, **avant** toute écriture (historique) : il rend les valeurs que
    /// cette réponse rend secrètes, à masquer avec celles du contexte.
    fn run(
        &self,
        call: &Call<'_>,
        on_response: &mut dyn FnMut(&Response) -> Vec<String>,
    ) -> Attempt;

    /// Évalue un extracteur `from: script`.
    fn script(
        &self,
        code: &str,
        response: &Response,
        context: &RunContext,
    ) -> Result<Option<Value>, CoreError>;

    /// Ouvre un fichier de données de la collection (`forEach: { file }`).
    fn open(&self, file: &str) -> Result<Box<dyn Read>, CoreError>;

    /// Écrit une valeur dans l'environnement actif (`saveTo: environment`).
    fn save(&self, name: &str, value: &str, secret: bool) -> Result<(), CoreError>;

    /// Valeur d'une variable de la collection, pour un nom de fichier.
    fn variable(&self, name: &str) -> Result<Option<String>, CoreError>;

    /// Ouvre un fichier de sortie ; rend aussi son nom, horodaté au besoin.
    fn create(&self, opening: &Opening<'_>) -> Result<(String, Box<dyn OutputFile>), CoreError>;

    /// Vrai si un script lit `uf.steps.<id>.collected` : il faut alors le garder.
    fn scripts_read_collected(&self, automation: &Automation) -> bool;

    /// Retient où reprendre après une interruption ; `None` l'oublie.
    fn checkpoint(&self, state: Option<&Checkpoint>) -> Result<(), CoreError>;
}

/// Où reprendre une pagination interrompue, sans aucun secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub step: String,
    /// Page à demander.
    pub position: Position,
    /// Pages déjà reçues.
    pub pages: u32,
    /// Éléments déjà cumulés.
    pub items: u64,
    /// Fichiers inachevés, dans l'ordre des sorties.
    pub files: Vec<Partial>,
}

// --- Rapport ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum StepState {
    Passed,
    Failed,
    /// Durée maximale de la requête dépassée.
    Timeout,
    /// Condition `if` fausse, ou envoi annulé par un script.
    Skipped,
    /// Interrompue par l'arrêt de l'exécution.
    Cancelled,
}

impl StepState {
    pub fn failed(self) -> bool {
        matches!(self, StepState::Failed | StepState::Timeout)
    }
}

/// Valeur extraite, telle qu'affichée (masquée si elle est secrète).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Extracted {
    pub name: String,
    pub value: String,
    pub secret: bool,
}

/// Bilan d'une boucle ou d'une pagination (une page compte pour une itération).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoopSummary {
    /// Itérations terminées.
    pub iterations: u32,
    /// Itérations en échec.
    pub failed: u32,
    /// Éléments cumulés par `collect`.
    pub collected: Option<u32>,
    /// Les itérations sont les pages d'une étape paginée.
    #[serde(default)]
    pub pages: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct StepResult {
    pub step: String,
    pub name: String,
    pub state: StepState,
    pub status: Option<u16>,
    pub duration_ms: f64,
    /// Envois faits, nouvelles tentatives comprises.
    pub attempts: u32,
    /// Étape relancée par `reauth`, hors de l'ordre du fichier.
    pub rerun: bool,
    /// Rang (depuis 0) dans chaque boucle ouverte, de la plus grande à la plus
    /// petite, puis celui de la page.
    #[serde(default)]
    pub iteration: Vec<u32>,
    /// Présent sur le résultat qui clôt une boucle, après ceux de ses itérations.
    #[serde(default)]
    pub summary: Option<LoopSummary>,
    pub extracts: Vec<Extracted>,
    pub tests: Vec<RunnerTest>,
    pub error: Option<CoreError>,
}

impl StepResult {
    /// Nom suivi du rang dans les boucles, compté depuis 1 : `Produits [2.1]`.
    fn full_name(&self) -> String {
        if self.iteration.is_empty() {
            return self.name.clone();
        }
        let ranks: Vec<String> = self.iteration.iter().map(|i| (i + 1).to_string()).collect();
        format!("{} [{}]", self.name, ranks.join("."))
    }

    /// Même résultat au format du Collection Runner.
    pub fn to_item(&self, index: u32) -> ItemResult {
        ItemResult {
            iteration: 0,
            index,
            id: self.step.clone(),
            name: self.full_name(),
            skipped: matches!(self.state, StepState::Skipped | StepState::Cancelled),
            tests: self.tests.clone(),
            error: self.error.clone(),
            status: self.status,
            duration_ms: Some(self.duration_ms),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Outcome {
    Passed,
    Failed,
    /// Arrêtée par l'utilisateur.
    Stopped,
    /// `maxDurationMs` atteint.
    Expired,
}

/// Rapport d'une exécution, sans aucun secret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AutomationReport {
    pub run_id: String,
    pub automation_id: String,
    pub name: String,
    /// Millisecondes Unix.
    pub started_at: f64,
    pub duration_ms: f64,
    pub outcome: Outcome,
    pub steps: Vec<StepResult>,
    #[serde(default)]
    pub outputs: Vec<OutputResult>,
}

/// Fichier de sortie écrit, ou qui n'a pas pu l'être.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OutputResult {
    pub file: String,
    pub items: f64,
    /// Taille en octets.
    pub bytes: f64,
    pub error: Option<CoreError>,
}

impl AutomationReport {
    /// Même rapport au format du Collection Runner : une étape = un cas de test,
    /// pour les sorties `cli`, `json`, `junit` et `html`. Le bilan d'une boucle
    /// n'est un cas que s'il porte sa propre erreur.
    pub fn to_run_report(&self) -> RunReport {
        let steps: Vec<&StepResult> = self
            .steps
            .iter()
            .filter(|step| step.summary.is_none() || step.error.is_some())
            .collect();
        let mut results: Vec<ItemResult> = steps
            .iter()
            .enumerate()
            .map(|(index, step)| step.to_item(index as u32))
            .collect();
        let unwritten = self.outputs.iter().filter(|output| output.error.is_some());
        for output in unwritten.clone() {
            results.push(ItemResult {
                iteration: 0,
                index: results.len() as u32,
                id: output.file.clone(),
                name: output.file.clone(),
                skipped: false,
                tests: Vec::new(),
                error: output.error.clone(),
                status: None,
                duration_ms: None,
            });
        }
        let count = |wanted: &dyn Fn(StepState) -> bool| {
            steps.iter().filter(|s| wanted(s.state)).count() as u32
        };
        let iteration = IterationSummary {
            iteration: 0,
            passed: count(&|s| s == StepState::Passed),
            failed: count(&StepState::failed) + unwritten.count() as u32,
            skipped: count(&|s| matches!(s, StepState::Skipped | StepState::Cancelled)),
        };
        let tests = || steps.iter().flat_map(|step| &step.tests);
        RunReport {
            summary: RunSummary {
                iterations: 1,
                requests: steps.len() as u32,
                passed: iteration.passed,
                failed: iteration.failed,
                skipped: iteration.skipped,
                tests: tests().count() as u32,
                failed_tests: tests().filter(|t| !t.passed && !t.skipped).count() as u32,
                stopped: matches!(self.outcome, Outcome::Stopped | Outcome::Expired),
            },
            results,
            iterations: vec![iteration],
        }
    }
}

/// Raison d'une attente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum WaitReason {
    Delay,
    Retry,
    RateLimit,
}

/// Événements en direct.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum AutoEvent {
    StepStarted {
        step: String,
        name: String,
        attempt: u32,
        rerun: bool,
    },
    /// Attente avant `step`, jusqu'à `until` (millisecondes Unix).
    Waiting {
        step: String,
        until: f64,
        reason: WaitReason,
    },
    /// Début d'une itération de la boucle `step`, ou d'une de ses pages.
    Iteration {
        step: String,
        index: u32,
        /// Page d'une étape paginée, plutôt qu'itération de sa boucle.
        page: bool,
        /// Nombre d'itérations, s'il est connu d'avance.
        count: Option<u32>,
        /// Au-delà de 1, l'itération est rejouée (`onError: retry`) : elle
        /// remplace les résultats de sa tentative précédente.
        attempt: u32,
    },
    /// En pause avant `step`.
    Paused {
        step: String,
    },
    StepDone {
        result: StepResult,
    },
    Finished {
        report: AutomationReport,
    },
}

/// Lancement d'une automatisation.
#[derive(Debug, Clone, Default)]
pub struct Launch {
    pub run_id: String,
    pub inputs: HashMap<String, String>,
    /// Reprend à cette étape, avec les sorties de `context`.
    pub from_step: Option<String>,
    pub context: RunContext,
    /// Reprend une pagination interrompue ; les étapes d'avant sont refaites.
    pub resume: Option<Checkpoint>,
}

// --- Exécution ---

fn unix_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

/// `Retry-After` en secondes ou en date HTTP, sur une réponse qui demande d'attendre.
fn retry_after(response: &Response) -> Option<Duration> {
    if !matches!(response.status, 429 | 503) {
        return None;
    }
    let text = response.header("retry-after")?.trim();
    if let Ok(seconds) = text.parse::<u32>() {
        return Some(Duration::from_secs(seconds.into()));
    }
    let date = httpdate::parse_http_date(text).ok()?;
    date.duration_since(SystemTime::now()).ok()
}

/// Valeurs des entrées : celles du lancement, sinon les défauts.
fn resolve_inputs(
    declared: &[Input],
    given: &HashMap<String, String>,
) -> Result<Vec<(String, String)>, CoreError> {
    declared
        .iter()
        .map(|input| {
            let value = given
                .get(&input.name)
                .or(input.default.as_ref())
                .ok_or_else(|| {
                    CoreError::new("automation-input-missing").arg("name", input.name.as_str())
                })?;
            Ok((input.name.clone(), value.clone()))
        })
        .collect()
}

/// Ce qu'une réponse a donné, avant de savoir si l'étape est retenue.
struct Received {
    response: Response,
    extracts: Vec<(String, Value)>,
    error: Option<CoreError>,
    at: Instant,
}

/// Interruption de l'exécution entière.
enum Halt {
    Stopped,
    Expired,
}

/// Fin anticipée d'une boucle.
enum Broken {
    Halt(Halt),
    /// Une itération a échoué : son résultat porte déjà l'erreur.
    Iteration,
    /// La boucle elle-même est en faute.
    Failed(CoreError),
}

impl From<Halt> for Broken {
    fn from(halt: Halt) -> Self {
        Broken::Halt(halt)
    }
}

impl From<CoreError> for Broken {
    fn from(error: CoreError) -> Self {
        Broken::Failed(error)
    }
}

/// Fin de la dernière requête : base du délai avant la suivante.
#[derive(Clone, Copy)]
struct Ended {
    at: Instant,
    /// `Retry-After` du serveur.
    asked: Duration,
    /// `delayMs` propre à l'étape.
    own: Option<Delay>,
}

/// État d'une branche parallèle, rendu à la jonction.
struct BranchOutcome {
    ran: Result<bool, Halt>,
    context: RunContext,
    results: Vec<StepResult>,
    files: files::Files,
    next_at: Option<Instant>,
}

/// État d'une itération de boucle concurrente, à ranger dans l'ordre source.
struct IterationOutcome {
    ran: Result<bool, Halt>,
    context: RunContext,
    results: Vec<StepResult>,
    files: files::Files,
}

struct Runner<'a> {
    automation: &'a Automation,
    executor: &'a dyn StepExecutor,
    control: &'a Control,
    /// Reçoit chaque événement : l'appelant directement, ou un canal pour les
    /// branches exécutées dans d'autres threads.
    events: &'a dyn Fn(&AutoEvent),
    context: RunContext,
    expires: Option<Instant>,
    /// Départs récents, par limite (étape, ou `""` pour celle par défaut).
    sent: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
    /// Départ au plus tôt de l'étape suivante.
    next_at: Option<Instant>,
    /// Arrivée de la réponse en cours de traitement.
    received_at: Option<Instant>,
    /// Dernière requête terminée de l'itération ou du groupe en cours.
    ended: Option<Ended>,
    /// `delayMs` des boucles ouvertes.
    loop_delays: Vec<Delay>,
    rng: Rng,
    results: Vec<StepResult>,
    files: files::Files,
    /// Étape dont les fichiers sont écrits à la jonction (itération parallèle).
    defer_outputs: Option<String>,
}

/// Exécute `automation` (déjà vérifiée par [`check`]) et rend son rapport et le
/// contexte, à garder pour relancer depuis une étape.
pub fn run(
    automation: &Automation,
    launch: Launch,
    executor: &dyn StepExecutor,
    control: &Control,
    on_event: &mut dyn FnMut(&AutoEvent),
) -> Result<(AutomationReport, RunContext), CoreError> {
    check(automation)?;
    let first = match &launch.from_step {
        None => 0,
        Some(id) => automation
            .steps
            .iter()
            .position(|step| &step.id == id)
            .ok_or_else(|| fail("automation-step-unknown", id))?,
    };
    let resume = launch.resume;
    if let Some(checkpoint) = &resume
        && find(&automation.steps, &checkpoint.step).is_none()
    {
        return Err(fail("automation-step-unknown", &checkpoint.step));
    }
    let mut context = launch.context;
    context.inputs = resolve_inputs(&automation.inputs, &launch.inputs)?;
    let secret_inputs: Vec<String> = automation
        .inputs
        .iter()
        .zip(&context.inputs)
        .filter(|(input, _)| input.secret)
        .map(|(_, (_, value))| value.clone())
        .collect();
    context.add_secrets(secret_inputs);
    context.loops.clear();

    let started_at = unix_ms();
    let start = Instant::now();
    let hub = std::cell::RefCell::new(on_event);
    let emit = |event: &AutoEvent| {
        (hub.borrow_mut())(event);
    };
    let mut runner = Runner {
        automation,
        executor,
        control,
        events: &emit,
        context,
        expires: automation
            .max_duration_ms
            .map(|ms| start + Duration::from_millis(ms)),
        sent: Arc::new(Mutex::new(HashMap::new())),
        next_at: None,
        received_at: None,
        ended: None,
        loop_delays: Vec::new(),
        rng: Rng::new(started_at.to_bits()),
        results: Vec::new(),
        files: files::Files::new(automation, executor, resume)?,
        defer_outputs: None,
    };
    let halted = runner.steps(&automation.steps[first..]);
    let outputs = runner.close_outputs(matches!(halted, Ok(false)));
    let outcome = match halted {
        Err(Halt::Stopped) => Outcome::Stopped,
        Err(Halt::Expired) => Outcome::Expired,
        Ok(_) if runner.results.iter().any(|r| r.state.failed()) => Outcome::Failed,
        Ok(_) if outputs.iter().any(|output| output.error.is_some()) => Outcome::Failed,
        Ok(_) => Outcome::Passed,
    };
    let mut report = AutomationReport {
        run_id: launch.run_id,
        automation_id: automation.id.clone(),
        name: automation.name.clone(),
        started_at,
        duration_ms: start.elapsed().as_secs_f64() * 1000.0,
        outcome,
        steps: std::mem::take(&mut runner.results),
        outputs,
    };
    runner.write_report(&mut report);
    runner.emit(AutoEvent::Finished {
        report: report.clone(),
    });
    Ok((report, runner.context))
}

impl Runner<'_> {
    fn emit(&mut self, event: AutoEvent) {
        (self.events)(&event);
    }

    fn halted(&self) -> Result<(), Halt> {
        if self.control.stopped() {
            Err(Halt::Stopped)
        } else if self.expires.is_some_and(|at| Instant::now() >= at) {
            Err(Halt::Expired)
        } else {
            Ok(())
        }
    }

    /// Exécute des étapes à la suite ; vrai si l'échec de l'une a interrompu la suite.
    fn steps(&mut self, steps: &[Step]) -> Result<bool, Halt> {
        for step in steps {
            self.halted()?;
            let failed = match step.condition.as_deref().map(|c| self.test(c)) {
                Some(Ok(false)) => {
                    let result = self.result(step, StepState::Skipped, false);
                    self.done(result);
                    continue;
                }
                Some(Err(error)) => {
                    let mut result = self.result(step, StepState::Failed, false);
                    result.error = Some(error);
                    self.done(result);
                    true
                }
                None | Some(Ok(true)) => {
                    if let Some(ms) = step.delay_before_ms.filter(|&ms| ms > 0) {
                        let base = self.next_at.unwrap_or_else(Instant::now);
                        self.next_at = Some(base + Duration::from_millis(ms));
                    }
                    match &step.looping {
                        Some(looping) => self.repeat(step, looping)?,
                        None => self.once(step)?,
                    }
                }
            };
            if failed && self.on_error(step) == OnError::Stop {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Exécute une fois l'étape, ou les étapes de son groupe, et écrit ses
    /// fichiers ; vrai si elle échoue.
    fn once(&mut self, step: &Step) -> Result<bool, Halt> {
        let failed = if let Some(group) = &step.group {
            self.ended = None;
            let failed = self.steps(&group.steps)?;
            self.close(step);
            failed
        } else if let Some(branches) = &step.branch {
            self.ended = None;
            let failed = self.branched(step, branches)?;
            self.close(step);
            failed
        } else if let Some(branches) = &step.parallel {
            self.ended = None;
            let failed = self.parallel(branches, step.join.unwrap_or(Join::All))?;
            // Chaque branche a son propre départ suivant : l'étape attend le plus
            // tardif, puis son `delayMs` s'ajoute à partir de la jonction.
            let branch_next = self.next_at;
            if step.delay_ms.is_some() {
                let ended = Ended {
                    at: Instant::now(),
                    asked: Duration::ZERO,
                    own: None,
                };
                self.delay(ended, step.delay_ms);
                if let Some(next) = branch_next {
                    self.next_at = Some(self.next_at.map_or(next, |own| own.max(next)));
                }
            }
            self.ended = Some(Ended {
                at: Instant::now(),
                asked: Duration::ZERO,
                own: None,
            });
            failed
        } else if let Some(paginate) = &step.paginate {
            self.paginated(step, paginate)?
        } else {
            self.request(step)?
        };
        if failed
            || step.outputs.is_empty()
            || self.defer_outputs.as_deref() == Some(step.id.as_str())
        {
            return Ok(failed);
        }
        let Err(error) = self.write_step(step) else {
            return Ok(false);
        };
        let mut result = self.result(step, StepState::Failed, false);
        result.error = Some(error);
        self.done(result);
        Ok(true)
    }

    /// Exécute la suite de la première branche dont la condition est vraie, sinon
    /// celle de `else`. Une condition illisible fait échouer l'étape.
    fn branched(&mut self, step: &Step, branches: &[Branch]) -> Result<bool, Halt> {
        for branch in branches {
            if let Some(condition) = &branch.when {
                match self.test(condition) {
                    Ok(false) => continue,
                    Ok(true) => return self.steps(&branch.steps),
                    Err(error) => {
                        let mut result = self.result(step, StepState::Failed, false);
                        result.error = Some(error);
                        self.done(result);
                        return Ok(true);
                    }
                }
            } else if branch.else_ == Some(true) {
                return self.steps(&branch.steps);
            }
        }
        Ok(false)
    }

    /// Lance les branches en même temps, attend la jonction, puis rassemble
    /// contextes, résultats et fichiers dans l'ordre des branches.
    fn parallel(&mut self, branches: &[ParallelBranch], join: Join) -> Result<bool, Halt> {
        let automation = self.automation;
        let executor = self.executor;
        let control = self.control;
        let expires = self.expires;
        let loop_delays = self.loop_delays.clone();
        let next_at = self.next_at;
        let sent = Arc::clone(&self.sent);
        let base = self.context.clone();
        let seed = self.rng.state();
        let reads_collected = self.files.reads_collected;
        let resume = self.files.resume.take();
        let branch_ids: Vec<Vec<String>> = branches
            .iter()
            .map(|branch| {
                let mut ids = Vec::new();
                collect_ids(&branch.steps, &mut ids);
                ids
            })
            .collect();
        let (tx, rx) = mpsc::channel::<AutoEvent>();
        let outcomes = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (rank, branch) in branches.iter().enumerate() {
                let tx = tx.clone();
                let context = base.clone();
                let mut files = files::Files::fork(reads_collected);
                files.resume.clone_from(&resume);
                let sent = Arc::clone(&sent);
                let loop_delays = loop_delays.clone();
                let rng = Rng::new(seed.wrapping_add(rank as u64 + 1));
                let handle = scope.spawn(move || -> BranchOutcome {
                    let events = |event: &AutoEvent| {
                        let _ = tx.send(event.clone());
                    };
                    let mut runner = Runner {
                        automation,
                        executor,
                        control,
                        events: &events,
                        context,
                        expires,
                        sent,
                        next_at,
                        received_at: None,
                        ended: None,
                        loop_delays,
                        rng,
                        results: Vec::new(),
                        files,
                        defer_outputs: None,
                    };
                    let ran = runner.steps(&branch.steps);
                    BranchOutcome {
                        ran,
                        context: runner.context,
                        results: runner.results,
                        files: runner.files,
                        next_at: runner.next_at,
                    }
                });
                handles.push(handle);
            }
            drop(tx);
            while let Ok(event) = rx.recv() {
                self.emit(event);
            }
            handles
                .into_iter()
                .map(|handle| match handle.join() {
                    Ok(outcome) => outcome,
                    Err(panic) => std::panic::resume_unwind(panic),
                })
                .collect::<Vec<_>>()
        });
        let mut halt: Option<Halt> = None;
        let mut failed_flags = Vec::with_capacity(outcomes.len());
        let mut max_next = next_at;
        for (rank, outcome) in outcomes.into_iter().enumerate() {
            let BranchOutcome {
                ran,
                context,
                results,
                files,
                next_at,
            } = outcome;
            match ran {
                Ok(failed) => failed_flags.push(failed),
                Err(Halt::Stopped) => {
                    halt = Some(Halt::Stopped);
                    failed_flags.push(true);
                }
                Err(Halt::Expired) => {
                    if !matches!(halt, Some(Halt::Stopped)) {
                        halt = Some(Halt::Expired);
                    }
                    failed_flags.push(true);
                }
            }
            self.context.absorb(context, &branch_ids[rank]);
            self.results.extend(results);
            self.files.absorb(files);
            if let Some(at) = next_at {
                max_next = Some(max_next.map_or(at, |known| known.max(at)));
            }
        }
        self.next_at = max_next;
        self.received_at = None;
        if let Some(halt) = halt {
            return Err(halt);
        }
        Ok(match join {
            Join::All => failed_flags.iter().any(|failed| *failed),
            Join::Any => failed_flags.iter().all(|failed| *failed),
        })
    }

    /// Attend son tour, puis envoie la requête de l'étape ; vrai si elle échoue.
    fn request(&mut self, step: &Step) -> Result<bool, Halt> {
        let single = matches!(self.gate(step)?, Gate::Single);
        let at = self.next_at.take().unwrap_or_else(Instant::now);
        self.wait(step, at, WaitReason::Delay)?;
        if !single {
            // Une pause demandée pendant l'attente vaut avant cette étape.
            self.gate(step)?;
        }
        self.step(step, false)
    }

    /// Exécute une boucle et publie son bilan ; vrai si elle échoue.
    fn repeat(&mut self, step: &Step, looping: &Loop) -> Result<bool, Halt> {
        let start = Instant::now();
        let mut summary = LoopSummary::default();
        self.context.forget(step);
        push(&mut self.context.output(&step.id).iterations, []);
        self.ended = None;
        let (loops, delays) = (self.context.loops.len(), self.loop_delays.len());
        self.loop_delays.extend(looping.delay_ms);
        let mut ran = if looping.concurrency.is_some_and(|count| count > 1) {
            // Les itérations sont réunies dans l'ordre source : le cumul reste en
            // mémoire et le fichier est écrit d'un seul coup à la fin.
            if step.collect.is_some() {
                let output = self.context.output(&step.id);
                output.collected = Some(Value::Array(Vec::new()));
                output.count = Some(0);
            }
            self.iterate(step, looping, &mut summary)
        } else {
            match self.open_streams(step, None) {
                Ok(()) => self.iterate(step, looping, &mut summary),
                Err(error) => Err(error.into()),
            }
        };
        self.context.loops.truncate(loops);
        self.loop_delays.truncate(delays);
        self.close(step);
        if let Err(error) = self.close_streams(step, ran.is_ok()) {
            ran = Err(error.into());
        }
        self.conclude(step, start, summary, ran)
    }

    /// Publie le bilan d'une boucle ou d'une pagination ; vrai si elle échoue.
    fn conclude(
        &mut self,
        step: &Step,
        start: Instant,
        mut summary: LoopSummary,
        ran: Result<(), Broken>,
    ) -> Result<bool, Halt> {
        let count = self.context.output(&step.id).count;
        summary.collected = count.map(|count| count.min(u32::MAX.into()) as u32);
        let mut result = self.result(step, StepState::Passed, false);
        result.duration_ms = start.elapsed().as_secs_f64() * 1000.0;
        result.summary = Some(summary);
        result.state = match &ran {
            Ok(()) => StepState::Passed,
            Err(Broken::Halt(_)) => StepState::Cancelled,
            Err(_) => StepState::Failed,
        };
        let failed = result.state.failed();
        let halt = match ran {
            Err(Broken::Halt(halt)) => Some(halt),
            Err(Broken::Failed(error)) => {
                result.error = Some(error);
                None
            }
            _ => None,
        };
        self.done(result);
        halt.map_or(Ok(failed), Err)
    }

    fn iterate(
        &mut self,
        step: &Step,
        looping: &Loop,
        summary: &mut LoopSummary,
    ) -> Result<(), Broken> {
        if let Some(concurrency) = looping.concurrency.filter(|count| *count > 1) {
            return self.iterate_concurrently(step, looping, summary, concurrency);
        }
        let (mut items, count) = self.items(looping)?;
        let conditional = looping.while_.is_some() || looping.until.is_some();
        let max = looping.max_iterations.unwrap_or(u32::MAX);
        let count = count.map(|count| count.min(max));
        let name = looping.name.as_deref().unwrap_or(DEFAULT_ITEM);
        let depth = self.context.loops.len();
        self.context.loops.push(Frame {
            name: looping.for_each.as_ref().map(|_| name.to_owned()),
            item: Value::Null,
            index: 0,
            count,
        });
        for index in 0.. {
            self.halted()?;
            self.context.loops[depth].index = index;
            if let Some(condition) = &looping.while_
                && !self.test(condition)?
            {
                break;
            }
            if index >= max {
                if conditional {
                    return Err(fail("automation-loop-exhausted", &step.id)
                        .arg("max", max)
                        .into());
                }
                break;
            }
            let Some(item) = items.next() else { break };
            self.context.loops[depth].item = item?;
            if index > 0 {
                self.between(looping);
            }
            let failed = self.iteration(step, looping, index, count)?;
            summary.iterations += 1;
            if failed {
                summary.failed += 1;
                if looping.on_error != Some(LoopError::Skip) {
                    return Err(Broken::Iteration);
                }
            }
            let ends = [&looping.break_when, &looping.until];
            for condition in ends.into_iter().flatten() {
                if self.test(condition)? {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Boucle dont les itérations se recouvrent : un petit pool de threads tire
    /// les éléments dans l'ordre source, puis contextes, résultats et éléments
    /// cumulés sont rassemblés dans cet ordre.
    fn iterate_concurrently(
        &mut self,
        step: &Step,
        looping: &Loop,
        summary: &mut LoopSummary,
        concurrency: u32,
    ) -> Result<(), Broken> {
        let (items, count) = self.items(looping)?;
        let max = looping.max_iterations.unwrap_or(u32::MAX);
        let count = count.map(|count| count.min(max));
        let total = count.unwrap_or(max) as usize;
        let mut all: Vec<Value> = Vec::new();
        for item in items.take(total) {
            all.push(item?);
        }
        let length = all.len();
        if length == 0 {
            return Ok(());
        }
        let name = looping.name.as_deref().unwrap_or(DEFAULT_ITEM);
        let frame_name = looping.for_each.as_ref().map(|_| name.to_owned());
        let workers = (concurrency as usize).min(length);
        let automation = self.automation;
        let executor = self.executor;
        let control = self.control;
        let expires = self.expires;
        let base_next = self.next_at;
        let base = self.context.clone();
        let seed = self.rng.state();
        let sent = Arc::clone(&self.sent);
        let loop_delays = self.loop_delays.clone();
        let reads_collected = self.files.reads_collected;
        let next = AtomicUsize::new(0);
        let stop = AtomicBool::new(false);
        let slots: Vec<Mutex<Option<IterationOutcome>>> =
            (0..length).map(|_| Mutex::new(None)).collect();
        let (tx, rx) = mpsc::channel::<AutoEvent>();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let tx = tx.clone();
                let slots = &slots;
                let next = &next;
                let stop = &stop;
                let all = &all;
                let base = &base;
                let sent = Arc::clone(&sent);
                let loop_delays = &loop_delays;
                let frame_name = frame_name.clone();
                scope.spawn(move || {
                    let events = |event: &AutoEvent| {
                        let _ = tx.send(event.clone());
                    };
                    loop {
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        let index = next.fetch_add(1, Ordering::SeqCst);
                        if index >= length {
                            break;
                        }
                        let mut context = base.clone();
                        context.loops.push(Frame {
                            name: frame_name.clone(),
                            item: all[index].clone(),
                            index: index as u32,
                            count: Some(length as u32),
                        });
                        let mut runner = Runner {
                            automation,
                            executor,
                            control,
                            events: &events,
                            context,
                            expires,
                            sent: Arc::clone(&sent),
                            next_at: base_next,
                            received_at: None,
                            ended: None,
                            loop_delays: loop_delays.clone(),
                            rng: Rng::new(seed.wrapping_add(index as u64 + 1)),
                            results: Vec::new(),
                            files: files::Files::fork(reads_collected),
                            defer_outputs: Some(step.id.clone()),
                        };
                        let ran =
                            runner.iteration(step, looping, index as u32, Some(length as u32));
                        if matches!(ran, Ok(true)) && looping.on_error != Some(LoopError::Skip) {
                            stop.store(true, Ordering::SeqCst);
                        }
                        let outcome = IterationOutcome {
                            ran,
                            context: runner.context,
                            results: runner.results,
                            files: runner.files,
                        };
                        *slots[index].lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
                    }
                });
            }
            drop(tx);
            while let Ok(event) = rx.recv() {
                self.emit(event);
            }
        });
        let mut ids = vec![step.id.clone()];
        for inner in children(step) {
            collect_ids(inner, &mut ids);
        }
        let mut halt: Option<Halt> = None;
        let mut failure = false;
        for slot in slots {
            let Some(outcome) = slot.into_inner().unwrap_or_else(|e| e.into_inner()) else {
                continue;
            };
            let IterationOutcome {
                ran,
                context,
                results,
                files,
            } = outcome;
            self.merge_iteration(step, &ids, context);
            self.results.extend(results);
            self.files.absorb(files);
            match ran {
                Ok(failed) => {
                    summary.iterations += 1;
                    if failed {
                        summary.failed += 1;
                        if looping.on_error != Some(LoopError::Skip) {
                            failure = true;
                        }
                    }
                }
                Err(Halt::Stopped) => halt = Some(Halt::Stopped),
                Err(Halt::Expired) => {
                    if !matches!(halt, Some(Halt::Stopped)) {
                        halt = Some(Halt::Expired);
                    }
                }
            }
        }
        if let Some(halt) = halt {
            return Err(Broken::Halt(halt));
        }
        if failure {
            return Err(Broken::Iteration);
        }
        // Les fichiers de l'étape, retenus pendant les itérations, partent une
        // fois le cumul ordonné.
        if !step.outputs.is_empty()
            && let Err(error) = self
                .write_step(step)
                .and_then(|()| self.write_collected_step(step))
        {
            let mut result = self.result(step, StepState::Failed, false);
            result.error = Some(error);
            self.done(result);
            return Err(Broken::Iteration);
        }
        Ok(())
    }

    /// Rassemble le contexte d'une itération dans celui de la boucle, dans
    /// l'ordre des éléments source : `collected` et `iterations` s'allongent,
    /// le reste vient de la dernière itération.
    fn merge_iteration(&mut self, step: &Step, ids: &[String], other: RunContext) {
        let RunContext { steps, secrets, .. } = other;
        let mut mine = None;
        for (id, output) in steps {
            if id == step.id {
                mine = Some(output);
            } else if ids.contains(&id) {
                match self.context.steps.iter_mut().find(|(key, _)| key == &id) {
                    Some((_, slot)) => *slot = output,
                    None => self.context.steps.push((id, output)),
                }
            }
        }
        if let Some(mut output) = mine {
            let slot = self.context.output(&step.id);
            if let (Some(Value::Array(mine)), Some(Value::Array(theirs))) =
                (&mut slot.collected, &mut output.collected)
            {
                mine.append(theirs);
            }
            if output.count.is_some() {
                slot.count = Some(slot.count.unwrap_or(0) + output.count.unwrap_or(0));
            }
            if let Some(Value::Array(mut theirs)) = output.iterations.take() {
                push(&mut slot.iterations, theirs.drain(..));
            }
            slot.response = output.response;
            slot.extracts = output.extracts;
            slot.page = output.page;
        }
        self.context.add_secrets(secrets);
    }

    /// Une itération, rejouée une fois avec `onError: retry` ; vrai si elle échoue.
    fn iteration(
        &mut self,
        step: &Step,
        looping: &Loop,
        index: u32,
        count: Option<u32>,
    ) -> Result<bool, Halt> {
        let kept = self.results.len();
        let replayed = looping.on_error == Some(LoopError::Retry);
        // Une pagination rejouée depuis sa première page oublie ce qu'elle a cumulé.
        let mark = (replayed && step.paginate.is_some()).then(|| self.mark(step));
        let mut attempt = 1;
        let failed = loop {
            self.context.forget_iteration(step);
            self.ended = None;
            self.emit(AutoEvent::Iteration {
                step: step.id.clone(),
                index,
                page: false,
                count,
                attempt,
            });
            let failed = self.once(step)?;
            if !failed || attempt > 1 || !replayed {
                break failed;
            }
            if let Some(Err(error)) = mark.as_ref().map(|mark| self.rollback(step, mark)) {
                let mut result = self.result(step, StepState::Failed, false);
                result.error = Some(error);
                self.done(result);
                break true;
            }
            attempt += 1;
            self.results.truncate(kept);
            self.between(looping);
        };
        self.context.record_iteration(step);
        Ok(failed)
    }

    /// Éléments d'une boucle, et leur nombre s'il est connu.
    fn items(&self, looping: &Loop) -> Result<(Items, Option<u32>), CoreError> {
        let listed = |items: Vec<Value>| -> (Items, Option<u32>) {
            let count = items.len() as u32;
            (Box::new(items.into_iter().map(Ok)), Some(count))
        };
        match (&looping.for_each, looping.times) {
            (Some(LoopSource::Expression(text)), _) => {
                let value = Expr::parse(text)?.eval(&self.context);
                if value.is_null() {
                    let name = text.trim().trim_matches(['{', '}']).trim();
                    return Err(CoreError::new("automation-value-missing").arg("name", name));
                }
                items::list(value).map(listed)
            }
            (Some(LoopSource::List(nodes)), _) => {
                Ok(listed(nodes.iter().map(node_value).collect()))
            }
            (Some(LoopSource::File(file)), _) => {
                let format = Format::of(file)
                    .ok_or_else(|| CoreError::new("automation-loop-file").arg("file", &**file))?;
                Ok((items::read(file, format, self.executor.open(file)?)?, None))
            }
            (None, times) => Ok((
                Box::new(std::iter::repeat_with(|| Ok(Value::Null)).take(
                    // `while` et `until` n'ont de borne que `maxIterations`.
                    times.map_or(usize::MAX, |times| times as usize),
                )),
                times,
            )),
        }
    }

    fn test(&self, condition: &str) -> Result<bool, CoreError> {
        Ok(Expr::parse(condition)?.test(&self.context))
    }

    fn on_error(&self, step: &Step) -> OnError {
        let default = self.automation.defaults.as_ref();
        step.on_error
            .or(default.and_then(|d| d.on_error))
            .unwrap_or(OnError::Stop)
    }

    fn gate(&mut self, step: &Step) -> Result<Gate, Halt> {
        let events = self.events;
        let paused = AutoEvent::Paused {
            step: step.id.clone(),
        };
        match self.control.gate(&mut || events(&paused)) {
            Gate::Stopped => Err(Halt::Stopped),
            gate => Ok(gate),
        }
    }

    /// Attend `at`, sans dépasser la durée maximale de l'automatisation.
    fn wait(&mut self, step: &Step, at: Instant, reason: WaitReason) -> Result<(), Halt> {
        let left = at.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            self.emit(AutoEvent::Waiting {
                step: step.id.clone(),
                until: unix_ms() + left.as_secs_f64() * 1000.0,
                reason,
            });
            let end = self.expires.map_or(at, |expires| expires.min(at));
            self.control.wait_until(end);
        }
        self.halted()
    }

    /// Fait respecter la limite de débit de l'étape, sinon celle par défaut.
    fn rate_limit(&mut self, step: &Step) -> Result<(), Halt> {
        let default = self.automation.defaults.as_ref();
        let (key, limit): (&str, Option<&RateLimit>) = match &step.rate_limit {
            Some(limit) => (&step.id, Some(limit)),
            None => ("", default.and_then(|d| d.rate_limit.as_ref())),
        };
        let Some(limit) = limit.filter(|limit| limit.requests > 0) else {
            return Ok(());
        };
        let window = Duration::try_from_secs_f64(limit.per_seconds).unwrap_or_default();
        let ready = {
            let sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
            sent.get(key).and_then(|queue| {
                queue
                    .len()
                    .checked_sub(limit.requests as usize)
                    .and_then(|index| queue.get(index))
                    .map(|&oldest| oldest + window)
            })
        };
        if let Some(at) = ready {
            self.wait(step, at, WaitReason::RateLimit)?;
        }
        let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
        let queue = sent.entry(key.to_owned()).or_default();
        while queue.len() >= limit.requests as usize {
            queue.pop_front();
        }
        queue.push_back(Instant::now());
        Ok(())
    }

    fn result(&self, step: &Step, state: StepState, rerun: bool) -> StepResult {
        StepResult {
            step: step.id.clone(),
            name: self.executor.name(step),
            state,
            status: None,
            duration_ms: 0.0,
            attempts: 0,
            rerun,
            iteration: self
                .context
                .loops
                .iter()
                .map(|frame| frame.index)
                .chain(self.files.page)
                .collect(),
            summary: None,
            extracts: Vec::new(),
            tests: Vec::new(),
            error: None,
        }
    }

    /// Publie un résultat, secrets masqués.
    fn done(&mut self, mut result: StepResult) {
        let secrets = self.context.secrets();
        for test in &mut result.tests {
            test.name = mask(&test.name, secrets);
            test.error = test.error.as_deref().map(|error| mask(error, secrets));
        }
        for extracted in &mut result.extracts {
            extracted.value = mask(&extracted.value, secrets);
            if extracted.value.chars().count() > SHOWN_VALUE {
                extracted.value = extracted
                    .value
                    .chars()
                    .take(SHOWN_VALUE)
                    .collect::<String>()
                    + "…";
            }
        }
        if let Some(error) = &mut result.error {
            for arg in error.args.values_mut() {
                if let ErrorArg::Text(text) = arg {
                    *text = mask(text, secrets);
                }
            }
        }
        self.results.push(result.clone());
        self.emit(AutoEvent::StepDone { result });
    }

    /// Exécute une étape, tentatives et reconnexion comprises ; vrai si elle échoue.
    fn step(&mut self, step: &Step, rerun: bool) -> Result<bool, Halt> {
        let mut result = self.result(step, StepState::Passed, rerun);
        let alone = step.looping.is_none() && step.paginate.is_none();
        if alone && let Err(error) = self.open_streams(step, None) {
            result.state = StepState::Failed;
            result.error = Some(error);
            self.done(result);
            return Ok(true);
        }
        let mut retries = 0u32;
        // La reconnexion ne sert qu'une fois par requête, et jamais à l'étape de connexion.
        let mut reauth = step.reauth.as_ref().filter(|_| !rerun);
        loop {
            self.rate_limit(step)?;
            result.attempts += 1;
            self.emit(AutoEvent::StepStarted {
                step: step.id.clone(),
                name: result.name.clone(),
                attempt: result.attempts,
                rerun,
            });
            let (attempt, received) = self.send(step);
            let status = received.as_ref().map(|r| r.response.status);
            let asked = received.as_ref().and_then(|r| retry_after(&r.response));
            let timeout = attempt.error.as_ref().is_some_and(is_timeout);

            if self.control.stopped() && attempt.error.is_some() {
                result.state = StepState::Cancelled;
                self.done(result);
                return Err(Halt::Stopped);
            }
            if timeout && self.expires.is_some_and(|at| Instant::now() >= at) {
                result.state = StepState::Cancelled;
                self.done(result);
                return Err(Halt::Expired);
            }

            let rejected = |reauth: &Reauth, status: u16| {
                reauth.on_status.contains(&status)
                    || (reauth.on_status.is_empty() && status == REAUTH_STATUS)
            };
            if let (Some(rule), Some(status)) = (reauth, status)
                && rejected(rule, status)
            {
                reauth = None;
                if let Some(login) = find(&self.automation.steps, &rule.rerun)
                    && !self.step(login, true)?
                {
                    continue;
                }
                result.error = Some(fail("automation-reauth-failed", &rule.rerun));
            }
            let retry = step.retry.as_ref().filter(|retry| {
                result.error.is_none()
                    && (status.is_some_and(|s| retry.on_status.contains(&s))
                        || (timeout && retry.on_timeout))
            });
            if let Some(retry) = retry.filter(|retry| retries < retry.max) {
                let factor = retry.factor.unwrap_or(1.0).max(0.0);
                let backoff = retry.backoff_ms.unwrap_or(0) as f64 * factor.powi(retries as i32);
                let backoff = Duration::try_from_secs_f64(backoff / 1000.0).unwrap_or_default();
                retries += 1;
                let at = Instant::now() + backoff.max(asked.unwrap_or_default());
                self.wait(step, at, WaitReason::Retry)?;
                continue;
            }

            // Un statut que l'étape demandait de réessayer reste un échec.
            // Une page en erreur, sans élément ni suite, passerait pour la dernière.
            let paged = step.paginate.is_some() && step.expect.is_none();
            let refused = status.filter(|&status| {
                retry.is_some()
                    || (paged && status >= 400)
                    || step.reauth.as_ref().is_some_and(|r| rejected(r, status))
            });
            self.finish(step, &mut result, attempt, received);
            if let Some(status) = refused {
                result.error.get_or_insert_with(|| {
                    fail("automation-status-refused", &step.id).arg("status", status)
                });
            }
            let failed_test = result.tests.iter().any(|t| !t.passed && !t.skipped);
            if timeout {
                result.state = StepState::Timeout;
            } else if result.error.is_some() || failed_test {
                result.state = StepState::Failed;
            } else if let Some(path) = &step.collect
                && let Err(error) = self.collect(step, path)
            {
                result.error = Some(error.arg("step", step.id.as_str()));
                result.state = StepState::Failed;
            }
            if !rerun {
                self.schedule(step, asked);
            }
            if alone && let Err(error) = self.close_streams(step, !result.state.failed()) {
                result.error = Some(error);
                result.state = StepState::Failed;
            }
            let failed = result.state.failed();
            self.done(result);
            return Ok(failed);
        }
    }

    /// Cumule les éléments de la réponse : dans les fichiers qui les attendent, et
    /// dans `steps.<id>.collected`. Une liste apporte ses éléments, une valeur
    /// seule s'ajoute telle quelle.
    fn collect(&mut self, step: &Step, path: &str) -> Result<(), CoreError> {
        let output = self.context.output(&step.id);
        let Some(response) = &output.response else {
            return Ok(());
        };
        let found = if is_xpath(path) {
            uf_soap::xpath::items(path, &extract::xml_text(response))?
        } else {
            let body: Value = serde_json::from_slice(&response.body).map_err(|error| {
                CoreError::new("response-not-json").arg("message", error.to_string())
            })?;
            expr::jsonpath(path, &body)?
        };
        let items = match found {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items,
            Some(value) => vec![value],
        };
        *output.count.get_or_insert(0) += items.len() as u64;
        if let Some(Value::Array(collected)) = &mut output.collected {
            collected.extend(items.iter().cloned());
        }
        self.stream(step, items)
    }

    /// Prévoit le départ de l'étape suivante d'après la fin de celle-ci.
    fn schedule(&mut self, step: &Step, asked: Option<Duration>) {
        let ended = Ended {
            at: self.received_at.take().unwrap_or_else(Instant::now),
            asked: asked.unwrap_or_default(),
            own: step.delay_ms,
        };
        self.ended = Some(ended);
        self.delay(ended, step.delay_ms);
    }

    /// Prévoit le départ de l'itération suivante. Sans requête dans celle qui se
    /// termine, l'attente part de maintenant : une boucle ne tourne pas à vide.
    fn between(&mut self, looping: &Loop) {
        if looping.delay_ms.is_some() {
            let ended = self.ended.unwrap_or_else(|| Ended {
                at: Instant::now(),
                asked: Duration::ZERO,
                own: None,
            });
            self.delay(ended, looping.delay_ms);
        }
    }

    /// Fin d'une boucle ou d'un groupe : l'étape suivante n'attend plus leur
    /// `delayMs` intérieur, mais celui de l'étape qui les porte.
    fn close(&mut self, step: &Step) {
        if let Some(ended) = self.ended {
            self.delay(ended, step.delay_ms.or(ended.own));
        }
    }

    /// Départ suivant : `delay`, sinon celui de la boucle la plus proche, sinon
    /// celui de l'automatisation, et jamais avant ce que demande le serveur.
    fn delay(&mut self, ended: Ended, delay: Option<Delay>) {
        let default = self.automation.defaults.as_ref();
        let delay = delay
            .or(self.loop_delays.last().copied())
            .or(default.and_then(|d| d.delay_ms));
        let delay = Duration::from_millis(match delay {
            None => 0,
            Some(Delay::Fixed(ms)) => ms,
            Some(Delay::Range { min, max }) => {
                min + self.rng.next_u64() % (max - min).saturating_add(1)
            }
        });
        self.next_at = Some(ended.at + delay.max(ended.asked));
    }

    /// Un envoi complet et l'extraction de sa réponse.
    fn send(&mut self, step: &Step) -> (Attempt, Option<Received>) {
        let mut received: Option<Received> = None;
        let time_left = self
            .expires
            .map(|at| at.saturating_duration_since(Instant::now()));
        let context = &self.context;
        let executor = self.executor;
        let attempt = executor.run(
            &Call {
                automation: self.automation,
                step,
                context,
                time_left,
            },
            &mut |response| {
                let at = Instant::now();
                let mut extracts = Vec::new();
                let mut secrets = Vec::new();
                let mut error = None;
                for (name, extractor) in &step.extract.0 {
                    let found = match (&extractor.from, &extractor.code) {
                        (ExtractFrom::Script, Some(code)) => {
                            executor.script(code, response, context)
                        }
                        _ => extract::extract(extractor, response),
                    };
                    // Un `default` couvre aussi une réponse illisible (page d'erreur HTML).
                    let found = match (found, &extractor.default) {
                        (Ok(None) | Err(_), Some(default)) => {
                            Ok(Some(Value::from(default.as_str())))
                        }
                        (found, _) => found,
                    };
                    match found {
                        Ok(Some(value)) => {
                            if extractor.secret {
                                secrets.extend(secret_texts(&value));
                            }
                            extracts.push((name.clone(), value));
                        }
                        Ok(None) => {
                            let missing = fail("automation-extract-missing", &step.id);
                            error.get_or_insert(missing.arg("name", name.as_str()));
                        }
                        Err(reason) => {
                            error.get_or_insert(reason);
                        }
                    }
                }
                received = Some(Received {
                    response: response.clone(),
                    extracts,
                    error,
                    at,
                });
                secrets
            },
        );
        self.context.add_secrets(attempt.secrets.iter().cloned());
        // Un secret reçu reste à masquer, même si cette tentative est rejetée.
        if let Some(received) = &received {
            let secret = |name: &str| step.extract.0.iter().any(|(n, e)| n == name && e.secret);
            let values: Vec<String> = received
                .extracts
                .iter()
                .filter(|(name, _)| secret(name))
                .flat_map(|(_, value)| secret_texts(value))
                .collect();
            self.context.add_secrets(values);
            // Le délai suivant part de la réponse, pas de la fin des scripts et de l'historique.
            self.received_at = Some(received.at);
        } else {
            self.received_at = None;
        }
        (attempt, received)
    }

    /// Retient la dernière tentative : sorties, tests, valeurs à enregistrer.
    fn finish(
        &mut self,
        step: &Step,
        result: &mut StepResult,
        attempt: Attempt,
        received: Option<Received>,
    ) {
        result.tests = attempt.tests;
        if attempt.skip {
            result.state = StepState::Skipped;
        }
        if result.error.is_none() {
            result.error = attempt.error;
        }
        let Some(received) = received else { return };
        result.status = Some(received.response.status);
        result.duration_ms = received.response.duration_ms;
        if result.error.is_none() {
            result.error = received.error;
        }
        let mut extracts = received.extracts;
        for (name, value) in attempt.outputs {
            if RESERVED.contains(&name.as_str()) {
                let error = fail("automation-extract-name", &step.id).arg("name", name);
                result.error.get_or_insert(error);
                continue;
            }
            extracts.retain(|(known, _)| known != &name);
            extracts.push((name, Value::from(value)));
        }
        for (name, value) in &extracts {
            let extractor = step.extract.0.iter().find(|(n, _)| n == name);
            let secret = extractor.is_some_and(|(_, e)| e.secret);
            result.extracts.push(Extracted {
                name: name.clone(),
                value: if secret {
                    "••••".to_owned()
                } else {
                    text_of(value)
                },
                secret,
            });
            let save = extractor.and_then(|(_, e)| e.save_to);
            if save == Some(SaveTo::Environment)
                && let Err(error) = self.executor.save(name, &text_of(value), secret)
            {
                result.error.get_or_insert(error);
            }
        }
        let output = self.context.output(&step.id);
        output.response = Some(received.response);
        output.extracts = extracts;
    }
}

/// Élément écrit dans l'automatisation : ses textes restent tels qu'écrits (`01`).
fn node_value(node: &Node) -> Value {
    match node {
        Node::Scalar(scalar) => Value::from(scalar.text.as_str()),
        Node::Seq(items) => items.iter().map(node_value).collect(),
        Node::Map(map) => Value::Object(
            map.0
                .iter()
                .map(|(key, value)| (key.clone(), node_value(value)))
                .collect(),
        ),
    }
}

/// Textes à masquer pour une valeur secrète : la valeur, et chaque chaîne
/// qu'elle contient si elle est structurée.
fn secret_texts(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items.iter().flat_map(secret_texts).collect(),
        Value::Object(map) => map.values().flat_map(secret_texts).collect(),
        Value::Null | Value::Bool(_) => Vec::new(),
        other => vec![text_of(other)],
    }
}

fn is_timeout(error: &CoreError) -> bool {
    error.code == "http-timeout"
}
