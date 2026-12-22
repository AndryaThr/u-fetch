//! Exécution d'une automatisation (plan 31) : étapes dans l'ordre du fichier,
//! passage des sorties, attentes annulables, tentatives, reconnexion.
//!
//! L'hôte fournit un [`StepExecutor`] (envoi complet : variables, scripts,
//! historique) et pilote l'exécution par un [`Control`]. Aucune valeur secrète
//! ne sort d'ici en clair : ni dans les événements, ni dans le rapport.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uf_model::automation::{
    Automation, Delay, ExtractFrom, Input, OnError, RateLimit, Reauth, SaveTo, Step,
};
use uf_model::{CoreError, ErrorArg};
use uf_vars::dynamic::Rng;
use uf_vars::mask;

use crate::expr::{Expr, Names, Reference, is_reference, text_of};
use crate::extract::{self, Response};
use crate::{ItemResult, IterationSummary, RunReport, RunSummary, RunnerTest};

/// Sorties propres à toute étape, qu'un extracteur ne peut pas remplacer.
const RESERVED: [&str; 7] = [
    "status",
    "durationMs",
    "headers",
    "body",
    "page",
    "collected",
    "iterations",
];

/// Clés du format prévues par les plans 32 et 33, pas encore exécutées.
const PLANNED: [&str; 6] = ["group", "loop", "paginate", "collect", "outputs", "saveTo"];

/// Longueur affichée d'une valeur extraite.
const SHOWN_VALUE: usize = 200;

/// Statuts qui déclenchent `reauth` si `onStatus` est absent.
const REAUTH_STATUS: u16 = 401;

// --- Validation ---

fn fail(code: &str, step: &str) -> CoreError {
    CoreError::new(code).arg("step", step)
}

/// Vérifie une automatisation avant de l'exécuter : identifiants, formes
/// d'étape, expressions, extracteurs et références.
pub fn check(automation: &Automation) -> Result<(), CoreError> {
    if automation.steps.is_empty() {
        return Err(CoreError::new("automation-empty"));
    }
    let planned = |extra: &uf_model::node::Map| {
        PLANNED
            .into_iter()
            .find(|key| extra.get(key).is_some())
            .map_or(Ok(()), |key| {
                Err(CoreError::new("automation-unsupported").arg("field", key))
            })
    };
    planned(&automation.extra)?;
    let all: HashSet<&str> = automation.steps.iter().map(|s| s.id.as_str()).collect();
    let mut known: HashSet<&str> = HashSet::new();
    let inputs: HashSet<&str> = automation.inputs.iter().map(|i| i.name.as_str()).collect();
    for step in &automation.steps {
        let id = step.id.as_str();
        let named = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        if id.is_empty() || !id.chars().all(named) {
            return Err(fail("automation-step-id-invalid", id));
        }
        if known.contains(id) {
            return Err(fail("automation-step-duplicate", id));
        }
        planned(&step.extra)?;
        if step.request.is_some() == step.http.is_some() {
            return Err(fail("automation-step-form", id));
        }
        if step.overrides.is_some() && step.request.is_none() {
            return Err(fail("automation-override-orphan", id));
        }
        if let Some(condition) = &step.condition {
            for reference in Expr::parse(condition)?.references() {
                check_reference(reference, id, &all, &known, &inputs)?;
            }
        }
        for (name, extractor) in &step.extract.0 {
            if name.is_empty() || !name.chars().all(named) || RESERVED.contains(&name.as_str()) {
                return Err(fail("automation-extract-name", id).arg("name", name.as_str()));
            }
            extract::check(extractor).map_err(|error| error.arg("step", id))?;
        }
        if let Some(reauth) = &step.reauth
            && !known.contains(reauth.rerun.as_str())
        {
            return Err(fail("automation-reauth-step", id).arg("rerun", reauth.rerun.as_str()));
        }
        known.insert(id);
    }
    Ok(())
}

fn check_reference(
    reference: &Reference,
    step: &str,
    all: &HashSet<&str>,
    known: &HashSet<&str>,
    inputs: &HashSet<&str>,
) -> Result<(), CoreError> {
    let name = reference.segments.join(".");
    let target = reference.segments.get(1).map_or("", String::as_str);
    let unknown = || fail("automation-reference-unknown", step).arg("name", name.as_str());
    match reference.segments[0].as_str() {
        "steps" if known.contains(target) => Ok(()),
        "steps" if all.contains(target) => {
            Err(fail("automation-reference-later", step).arg("name", name.as_str()))
        }
        "inputs" if inputs.contains(target) => Ok(()),
        _ => Err(unknown()),
    }
}

// --- Contexte ---

/// Sorties d'une étape exécutée.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepOutput {
    pub response: Response,
    pub extracts: Vec<(String, Value)>,
}

/// Entrées et sorties accumulées. Contient des secrets en clair : reste en
/// mémoire, jamais écrit ni envoyé à l'interface.
#[derive(Clone, Default)]
pub struct RunContext {
    inputs: Vec<(String, String)>,
    steps: Vec<(String, StepOutput)>,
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

    fn set_step(&mut self, id: &str, output: StepOutput) {
        match self.steps.iter_mut().find(|(key, _)| key == id) {
            Some((_, current)) => *current = output,
            None => self.steps.push((id.to_owned(), output)),
        }
    }

    /// Texte d'une référence `{{steps.…}}` ou `{{inputs.…}}` d'une requête, et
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

    /// `uf.steps` des scripts.
    pub fn steps_json(&self) -> Value {
        let steps = self.steps.iter().map(|(id, step)| {
            let mut out = Map::new();
            let response = &step.response;
            out.insert("status".into(), response.status.into());
            out.insert("durationMs".into(), response.duration_ms.into());
            let headers = response.headers.iter().cloned();
            out.insert(
                "headers".into(),
                headers.map(|(k, v)| (k, Value::from(v))).collect(),
            );
            out.insert("body".into(), response.text().into());
            out.extend(step.extracts.iter().cloned());
            (id.clone(), Value::Object(out))
        });
        Value::Object(steps.collect())
    }
}

impl Names for RunContext {
    fn get(&self, segments: &[String]) -> Option<Value> {
        let [root, name, rest @ ..] = segments else {
            return None;
        };
        let (value, rest) = match (root.as_str(), rest) {
            ("inputs", rest) => {
                let (_, value) = self.inputs.iter().find(|(key, _)| key == name)?;
                (Value::from(value.as_str()), rest)
            }
            ("steps", [output, rest @ ..]) => {
                let step = self.step(name)?;
                let value = match (output.as_str(), rest) {
                    ("status", _) => step.response.status.into(),
                    ("durationMs", _) => step.response.duration_ms.into(),
                    ("body", _) => step.response.text().into(),
                    ("headers", [header]) => {
                        return step.response.header(header).map(Value::from);
                    }
                    _ => step
                        .extracts
                        .iter()
                        .find(|(key, _)| key == output)
                        .map(|(_, value)| value.clone())?,
                };
                (value, rest)
            }
            _ => return None,
        };
        // `steps.login.user.name` descend dans une valeur extraite structurée.
        rest.iter().try_fold(value, |value, key| match &value {
            Value::Object(map) => map.get(key).cloned(),
            Value::Array(items) => items.get(key.parse::<usize>().ok()?).cloned(),
            _ => None,
        })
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
    pub error: Option<CoreError>,
}

/// Hôte d'une automatisation : envoi complet, scripts et environnement.
pub trait StepExecutor {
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

    /// Écrit une valeur dans l'environnement actif (`saveTo: environment`).
    fn save(&self, name: &str, value: &str, secret: bool) -> Result<(), CoreError>;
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
    fn failed(self) -> bool {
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
    pub extracts: Vec<Extracted>,
    pub tests: Vec<RunnerTest>,
    pub error: Option<CoreError>,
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
}

impl AutomationReport {
    /// Même rapport au format du Collection Runner : une étape = un cas de test,
    /// pour les sorties `cli`, `json`, `junit` et `html`.
    pub fn to_run_report(&self) -> RunReport {
        let results: Vec<ItemResult> = self
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| ItemResult {
                iteration: 0,
                index: index as u32,
                id: step.step.clone(),
                name: step.name.clone(),
                skipped: matches!(step.state, StepState::Skipped | StepState::Cancelled),
                tests: step.tests.clone(),
                error: step.error.as_ref().map(|error| error.code.clone()),
            })
            .collect();
        let count = |wanted: &dyn Fn(StepState) -> bool| {
            self.steps.iter().filter(|s| wanted(s.state)).count() as u32
        };
        let iteration = IterationSummary {
            iteration: 0,
            passed: count(&|s| s == StepState::Passed),
            failed: count(&StepState::failed),
            skipped: count(&|s| matches!(s, StepState::Skipped | StepState::Cancelled)),
        };
        let tests = || self.steps.iter().flat_map(|step| &step.tests);
        RunReport {
            summary: RunSummary {
                iterations: 1,
                requests: results.len() as u32,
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

struct Runner<'a> {
    automation: &'a Automation,
    executor: &'a dyn StepExecutor,
    control: &'a Control,
    on_event: &'a mut dyn FnMut(&AutoEvent),
    context: RunContext,
    expires: Option<Instant>,
    /// Départs récents, par limite (étape, ou `""` pour celle par défaut).
    sent: HashMap<String, VecDeque<Instant>>,
    /// Départ au plus tôt de l'étape suivante.
    next_at: Option<Instant>,
    rng: Rng,
    results: Vec<StepResult>,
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

    let started_at = unix_ms();
    let start = Instant::now();
    let mut runner = Runner {
        automation,
        executor,
        control,
        on_event,
        context,
        expires: automation
            .max_duration_ms
            .map(|ms| start + Duration::from_millis(ms)),
        sent: HashMap::new(),
        next_at: None,
        rng: Rng::new(started_at.to_bits()),
        results: Vec::new(),
    };
    let halted = runner.steps(&automation.steps[first..]);
    let outcome = match halted {
        Err(Halt::Stopped) => Outcome::Stopped,
        Err(Halt::Expired) => Outcome::Expired,
        Ok(()) if runner.results.iter().any(|r| r.state.failed()) => Outcome::Failed,
        Ok(()) => Outcome::Passed,
    };
    let report = AutomationReport {
        run_id: launch.run_id,
        automation_id: automation.id.clone(),
        name: automation.name.clone(),
        started_at,
        duration_ms: start.elapsed().as_secs_f64() * 1000.0,
        outcome,
        steps: std::mem::take(&mut runner.results),
    };
    (runner.on_event)(&AutoEvent::Finished {
        report: report.clone(),
    });
    Ok((report, runner.context))
}

impl Runner<'_> {
    fn emit(&mut self, event: AutoEvent) {
        (self.on_event)(&event);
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

    fn steps(&mut self, steps: &[Step]) -> Result<(), Halt> {
        for step in steps {
            self.halted()?;
            match self.condition(step) {
                Ok(true) => {}
                Ok(false) => {
                    let result = self.result(step, StepState::Skipped, false);
                    self.done(result);
                    continue;
                }
                Err(error) => {
                    let mut result = self.result(step, StepState::Failed, false);
                    result.error = Some(error);
                    self.done(result);
                    if self.on_error(step) == OnError::Stop {
                        return Ok(());
                    }
                    continue;
                }
            }
            let single = matches!(self.gate(step)?, Gate::Single);
            let extra = Duration::from_millis(step.delay_before_ms.unwrap_or(0));
            let base = self.next_at.take().unwrap_or_else(Instant::now);
            self.wait(step, base + extra, WaitReason::Delay)?;
            if !single {
                // Une pause demandée pendant l'attente vaut avant cette étape.
                self.gate(step)?;
            }
            let failed = self.step(step, false)?;
            if failed && self.on_error(step) == OnError::Stop {
                return Ok(());
            }
        }
        Ok(())
    }

    fn on_error(&self, step: &Step) -> OnError {
        let default = self.automation.defaults.as_ref();
        step.on_error
            .or(default.and_then(|d| d.on_error))
            .unwrap_or(OnError::Stop)
    }

    fn condition(&self, step: &Step) -> Result<bool, CoreError> {
        match &step.condition {
            Some(condition) => Ok(Expr::parse(condition)?.test(&self.context)),
            None => Ok(true),
        }
    }

    fn gate(&mut self, step: &Step) -> Result<Gate, Halt> {
        let on_event = &mut *self.on_event;
        let paused = AutoEvent::Paused {
            step: step.id.clone(),
        };
        match self.control.gate(&mut || on_event(&paused)) {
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
        let sent = self.sent.entry(key.to_owned()).or_default();
        let ready = sent
            .len()
            .checked_sub(limit.requests as usize)
            .and_then(|index| sent.get(index))
            .map(|&oldest| oldest + window);
        if let Some(at) = ready {
            self.wait(step, at, WaitReason::RateLimit)?;
        }
        let sent = self.sent.entry(key.to_owned()).or_default();
        while sent.len() >= limit.requests as usize {
            sent.pop_front();
        }
        sent.push_back(Instant::now());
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
                let login = self.automation.steps.iter().find(|s| s.id == rule.rerun);
                if let Some(login) = login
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
            let refused = status.filter(|&status| {
                retry.is_some() || step.reauth.as_ref().is_some_and(|r| rejected(r, status))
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
            }
            if !rerun {
                self.schedule(step, asked);
            }
            let failed = result.state.failed();
            self.done(result);
            return Ok(failed);
        }
    }

    /// Prévoit le départ de l'étape suivante d'après la fin de celle-ci.
    fn schedule(&mut self, step: &Step, asked: Option<Duration>) {
        let default = self.automation.defaults.as_ref();
        let delay = step.delay_ms.or(default.and_then(|d| d.delay_ms));
        let delay = Duration::from_millis(match delay {
            None => 0,
            Some(Delay::Fixed(ms)) => ms,
            Some(Delay::Range { min, max }) => {
                min + self.rng.next_u64() % (max - min).saturating_add(1)
            }
        });
        let ended = self.next_at.take().unwrap_or_else(Instant::now);
        self.next_at = Some(ended + delay.max(asked.unwrap_or_default()));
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
            self.next_at = Some(received.at);
        } else {
            self.next_at = None;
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
        self.context.set_step(
            &step.id,
            StepOutput {
                response: received.response,
                extracts,
            },
        );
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
