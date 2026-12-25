//! Tests de charge d'une collection (plan 62) : ce que le moteur `uf-load` envoie
//! vient des requêtes et des automatisations, préparées comme pour un envoi.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use uf_exec::{ResolvedRequest, ResponseMeta};
use uf_load::http::{Check, Scenario, Shot};
use uf_load::k6::{Secret, Step as K6Step};
use uf_load::realtime::{Connection, Exchange, LOAD_ID};
use uf_load::report::TEST;
use uf_load::{Campaign, LoadBatch, LoadComparison, LoadReport, Plan};
use uf_model::CoreError;
use uf_model::automation::{Automation, Step};
use uf_model::load::LoadTest;
use uf_model::record::{FromNode, ToNode};
use uf_model::settings::HttpVersion;
use uf_runner::RunnerTest;
use uf_store::file::{Item, ItemFile, Kind};
use uf_store::storage::Storage;

use crate::automation::{self, AutoEvent, Control, Launch, StepState};
use crate::collections::new_id;
use crate::history::HistoryPolicy;
use crate::request::render_text;
use crate::runner::{Checks, Completion, Kept, Pipeline, SendContext, Tail, complete, runner_test};
use crate::scripts::ScriptReport;
use crate::settings::{JsonValue, from_json, to_json};
use crate::tree::Tree;
use crate::{EntryKind, IndexEntry};

pub use uf_load::{html, report};

/// Dossier des tests de charge d'une collection.
const DIR: &str = "loads";
const EXTENSION: &str = ".load.yaml";
/// Rapports gardés par collection, dans `.ufetch/loads`.
const KEPT_REPORTS: usize = 50;
/// Une requête fixe est préparée à nouveau à ce rythme : son jeton ou son heure
/// peuvent avoir changé.
const REFRESH: Duration = Duration::from_secs(1);
/// Accusé d'un message sans `ackTimeoutMs`.
const ACK_TIMEOUT: Duration = Duration::from_secs(5);

/// Avancement d'un test, pour l'interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum LoadEvent {
    Progress { batch: LoadBatch },
    Finished { report: Box<LoadReport> },
    Failed { error: CoreError },
}

/// Test de charge enregistré dans la collection.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SavedLoad {
    pub path: String,
    pub draft: JsonValue,
}

// --- Fichiers ---

/// Test d'après un brouillon JSON de l'UI, vérifié ; un nouveau reçoit son identifiant.
pub fn from_draft(draft: &Value) -> Result<LoadTest, CoreError> {
    let mut test = LoadTest::from_node(from_json(draft), "")?;
    if test.id.is_empty() {
        test.id = new_id();
    }
    Plan::new(&test)?;
    Ok(test)
}

/// Lit `loads/*.load.yaml`.
pub fn read(tree: &Tree, path: &str) -> Result<LoadTest, CoreError> {
    match uf_store::collection::read_file(tree.storage(), path)?.item {
        Item::Load(test) => Ok(test),
        _ => Err(CoreError::new("item-unknown").arg("path", path)),
    }
}

/// Tests de la collection, par chemin. Un fichier illisible n'y est pas.
pub fn saved(tree: &Tree) -> Vec<SavedLoad> {
    let mut paths = tree.storage().list(DIR).unwrap_or_default();
    paths.retain(|path| Kind::of(path) == Some(Kind::Load));
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let draft = JsonValue(to_json(&read(tree, &path).ok()?.to_node()));
            Some(SavedLoad { path, draft })
        })
        .collect()
}

/// Enregistre un brouillon, dans son fichier `path` ou dans un nouveau ; rend le chemin.
pub fn save(tree: &Tree, draft: &Value, path: Option<&str>) -> Result<String, CoreError> {
    let test = from_draft(draft)?;
    if let Some(path) = path {
        if Kind::of(path) != Some(Kind::Load) {
            return Err(CoreError::new("file-unsupported").arg("path", path));
        }
        tree.save_item(path, Item::Load(test))?;
        return Ok(path.to_owned());
    }
    let slug = uf_model::slug::slugify(&test.name);
    let path = (1..)
        .map(|n| match n {
            1 => format!("{DIR}/{slug}{EXTENSION}"),
            n => format!("{DIR}/{slug}-{n}{EXTENSION}"),
        })
        .find(|path| !tree.storage().exists(path))
        .unwrap_or_default();
    let text = uf_store::file::write(&ItemFile {
        header: String::new(),
        item: Item::Load(test),
        read_only: None,
    })?;
    write(tree.storage(), &path, text.as_bytes())?;
    Ok(path)
}

/// Supprime un test enregistré.
pub fn delete(tree: &Tree, path: &str) -> Result<(), CoreError> {
    if Kind::of(path) != Some(Kind::Load) {
        return Err(CoreError::new("file-unsupported").arg("path", path));
    }
    tree.storage().remove(path).map_err(|error| {
        CoreError::new("io")
            .arg("path", path)
            .arg("message", error.to_string())
    })
}

fn write(storage: &dyn Storage, path: &str, bytes: &[u8]) -> Result<(), CoreError> {
    storage.write(path, bytes).map_err(|error| {
        CoreError::new("io")
            .arg("path", path)
            .arg("message", error.to_string())
    })
}

// --- Rapports ---

fn reports_dir(tree: &Tree) -> PathBuf {
    tree.root().join(".ufetch").join(DIR)
}

/// Garde un rapport avec les autres de la collection ; les plus anciens s'en vont.
pub fn keep(tree: &Tree, report: &LoadReport) -> Result<(), CoreError> {
    let dir = reports_dir(tree);
    let failed = |error: std::io::Error| {
        CoreError::new("io")
            .arg("path", dir.display().to_string())
            .arg("message", error.to_string())
    };
    std::fs::create_dir_all(&dir).map_err(failed)?;
    let text = serde_json::to_string(report)
        .map_err(|e| CoreError::new("run-report-failed").arg("message", e.to_string()))?;
    // Le nom range les fichiers du plus ancien au plus récent.
    let name = format!("{:015.0}-{}.json", report.started_at, report.id);
    std::fs::write(dir.join(name), text).map_err(failed)?;
    let files = report_files(tree);
    for old in files.iter().skip(KEPT_REPORTS) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// Fichiers des rapports, du plus récent au plus ancien.
fn report_files(tree: &Tree) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(reports_dir(tree))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    files.reverse();
    files
}

/// Rapports gardés, du plus récent au plus ancien.
pub fn past(tree: &Tree) -> Vec<LoadReport> {
    report_files(tree)
        .iter()
        .filter_map(|path| LoadReport::parse(&std::fs::read_to_string(path).ok()?).ok())
        .collect()
}

fn find(tree: &Tree, id: &str) -> Result<LoadReport, CoreError> {
    past(tree)
        .into_iter()
        .find(|report| report.id == id)
        .ok_or_else(|| CoreError::new("load-report-unknown").arg("id", id))
}

/// Écarts entre deux rapports gardés.
pub fn compare(
    tree: &Tree,
    before: &str,
    after: &str,
    tolerance: f64,
) -> Result<LoadComparison, CoreError> {
    Ok(LoadComparison::between(
        &find(tree, before)?,
        &find(tree, after)?,
        tolerance,
    ))
}

/// Rapport gardé, en `json` ou en `html`.
pub fn export(
    tree: &Tree,
    id: &str,
    format: &str,
    words: &dyn uf_runner::report::Words,
) -> Result<String, CoreError> {
    render(&find(tree, id)?, format, words)
}

pub fn render(
    report: &LoadReport,
    format: &str,
    words: &dyn uf_runner::report::Words,
) -> Result<String, CoreError> {
    match format {
        "json" => serde_json::to_string_pretty(report)
            .map_err(|e| CoreError::new("run-report-failed").arg("message", e.to_string())),
        "html" => Ok(html::html(report, words)),
        other => Err(CoreError::new("run-report-format").arg("format", other)),
    }
}

// --- Scénarios ---

/// Ce que désigne `scenario`.
enum Target {
    Requests(Vec<IndexEntry>),
    /// Requête WebSocket ou SSE.
    Session(IndexEntry),
    Automation(String),
}

fn target(tree: &Tree, scenario: &str) -> Result<Target, CoreError> {
    let path = tree
        .path_of_id(scenario)
        .unwrap_or_else(|| scenario.to_owned());
    let folder = path
        .trim_end_matches("_folder.yaml")
        .trim_end_matches('/')
        .to_owned();
    let prefix = format!("{folder}/");
    let mut entries = tree.snapshot().entries;
    if let Some(entry) = entries
        .iter()
        .find(|entry| entry.kind == EntryKind::Automation && entry.path == path)
    {
        return Ok(Target::Automation(entry.path.clone()));
    }
    if let Some(at) = entries.iter().position(|entry| {
        entry.path == path
            && uf_store::file::request_kind(&entry.path).is_some()
            && !entry.kind.is_http()
    }) {
        let entry = entries.swap_remove(at);
        return match entry.kind {
            EntryKind::Ws | EntryKind::Sse => Ok(Target::Session(entry)),
            _ => Err(CoreError::new("load-protocol-unsupported").arg("name", entry.name)),
        };
    }
    entries.retain(|entry| {
        entry.kind.is_http() && (entry.path == path || entry.path.starts_with(&prefix))
    });
    if entries.is_empty() {
        return Err(CoreError::new("load-scenario-empty").arg("scenario", scenario));
    }
    Ok(Target::Requests(entries))
}

/// Mène le test ; `cancel` l'arrête. Rien n'est écrit dans l'historique ni dans
/// les variables. Les lots arrivent sur le fil appelant.
pub fn run(
    pipeline: &Pipeline<'_>,
    test: &LoadTest,
    label: Option<String>,
    cancel: &AtomicBool,
    on_batch: &mut dyn FnMut(&LoadBatch),
) -> Result<LoadReport, CoreError> {
    let campaign = |names: Vec<String>| -> Result<Campaign<'_>, CoreError> {
        Ok(Campaign {
            test,
            plan: Plan::new(test)?,
            id: new_id(),
            label: label.clone(),
            names,
            cancel,
        })
    };
    match target(pipeline.tree, &test.scenario)? {
        Target::Requests(entries) => {
            let campaign = campaign(entries.iter().map(|entry| entry.name.clone()).collect())?;
            let requests = Requests::new(pipeline, test, &entries, campaign.plan.peak())?;
            uf_load::http::run(&campaign, &requests, on_batch)
        }
        Target::Session(entry) => run_session(
            pipeline,
            test,
            &entry,
            &campaign(vec![entry.name.clone()])?,
            on_batch,
        ),
        Target::Automation(path) => {
            let automation = pipeline.tree.read_automation(&path)?;
            automation::check(&automation)?;
            let steps = steps(pipeline.tree, &automation);
            let campaign = campaign(steps.iter().map(|(_, name)| name.clone()).collect())?;
            run_automation(pipeline, test, &automation, &steps, &campaign, on_batch)
        }
    }
}

/// Requêtes HTTP d'un scénario.
struct Requests<'a> {
    pipeline: &'a Pipeline<'a>,
    environment: Option<String>,
    items: Vec<Prepared>,
    /// Variables posées par les scripts, une copie par utilisateur virtuel.
    kept: Vec<Arc<Kept>>,
    start: Instant,
}

/// Une requête du scénario.
struct Prepared {
    path: String,
    item: Item,
    /// Absent : la requête change à chaque envoi.
    fixed: Option<Fixed>,
}

/// Requête préparée une fois pour tous les envois.
struct Fixed {
    current: RwLock<Arc<ResolvedRequest>>,
    /// Tests sans script de la réponse.
    checks: Option<Checks>,
    /// Prochaine préparation, en millisecondes depuis le début.
    refresh: AtomicU64,
}

/// Même envoi : ce que les variables et l'auth peuvent changer.
fn same(a: &ResolvedRequest, b: &ResolvedRequest) -> bool {
    a.method == b.method && a.url == b.url && a.headers == b.headers && a.body == b.body
}

fn is_checked(checks: &Checks) -> bool {
    checks.expect.is_some()
        || checks.graphql.is_some()
        || checks.soap.is_some()
        || checks.contract.is_some()
}

/// Premier test en échec, au format des échecs d'un rapport.
fn failed_test(tests: &[RunnerTest]) -> Option<String> {
    let failed = tests.iter().find(|test| !test.passed && !test.skipped)?;
    Some(format!("{TEST}{}", failed.name))
}

/// Échec d'une réponse. Ses tests en décident seuls ; sans test, un statut 400 ou
/// plus est un échec.
fn verdict(tests: impl Iterator<Item = RunnerTest>, status: u16) -> Option<String> {
    let tests: Vec<RunnerTest> = tests.collect();
    failed_test(&tests).or_else(|| (tests.is_empty() && status >= 400).then(|| status.to_string()))
}

/// Body tel que les tests le lisent (enveloppe d'une réponse MTOM…).
fn decoded(request: &ResolvedRequest, meta: &ResponseMeta, body: &[u8]) -> Option<Vec<u8>> {
    let decode = request.decode?;
    let kind = meta
        .headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case("content-type"))
        .map_or("", |header| header.value.as_str());
    decode(kind, body)
}

impl<'a> Requests<'a> {
    fn new(
        pipeline: &'a Pipeline<'a>,
        test: &LoadTest,
        entries: &[IndexEntry],
        vus: u32,
    ) -> Result<Self, CoreError> {
        let mut requests = Self {
            pipeline,
            environment: test.environment.clone(),
            items: Vec::with_capacity(entries.len()),
            kept: (0..vus).map(|_| Arc::default()).collect(),
            start: Instant::now(),
        };
        for entry in entries {
            let item = pipeline.tree.read_request(&entry.path)?;
            let fixed = requests.fix(&entry.path, &item)?;
            requests.items.push(Prepared {
                path: entry.path.clone(),
                item,
                fixed,
            });
        }
        Ok(requests)
    }

    fn context(&self) -> SendContext<'_> {
        SendContext {
            environment: self.environment.clone(),
            persist_variables: false,
            ..SendContext::default()
        }
    }

    fn prepare(
        &self,
        path: &str,
        item: &Item,
        context: &SendContext<'_>,
    ) -> Result<(ResolvedRequest, Tail, bool), CoreError> {
        let mut failure = None;
        let mut prepared =
            self.pipeline
                .prepare(path, item, context, &mut |report: ScriptReport| {
                    failure = failure.take().or(report.failure());
                })?;
        if let Some(error) = failure {
            return Err(error);
        }
        let settings = &mut prepared.resolved.settings;
        if settings.http_version == Some(HttpVersion::V3) {
            return Err(CoreError::new("http3-unsupported").arg("feature", "load"));
        }
        // Un snapshot compare une réponse à une autre : hors sujet, et sur disque.
        prepared.tail.checks.snapshot_path = None;
        if is_checked(&prepared.tail.checks) || prepared.tail.post.is_some() {
            // Les tests lisent le body tel qu'il arrive.
            settings.decompress = Some(false);
        }
        Ok((prepared.resolved, prepared.tail, prepared.skip))
    }

    /// Prépare la requête une fois pour toutes, si rien ne la fait changer d'un
    /// envoi à l'autre : ni script, ni valeur générée, ni signature.
    fn fix(&self, path: &str, item: &Item) -> Result<Option<Fixed>, CoreError> {
        let scripts = crate::scripts::collect(self.pipeline.tree.storage(), path, item)?;
        if !scripts.is_empty() {
            if !self.pipeline.trusted() {
                return Err(CoreError::new("automation-scripts-blocked"));
            }
            return Ok(None);
        }
        let context = self.context();
        let (first, tail, _) = self.prepare(path, item, &context)?;
        let (second, _, _) = self.prepare(path, item, &context)?;
        if self.generates(path, item, &context)? || !same(&first, &second) {
            return Ok(None);
        }
        Ok(Some(Fixed {
            current: RwLock::new(Arc::new(first)),
            checks: is_checked(&tail.checks).then_some(tail.checks),
            refresh: AtomicU64::new(REFRESH.as_millis() as u64),
        }))
    }

    /// Vrai si la requête, ou une variable de la collection, contient une valeur
    /// générée (`{{$guid}}`, fonction d'un plugin…).
    fn generates(
        &self,
        path: &str,
        item: &Item,
        context: &SendContext<'_>,
    ) -> Result<bool, CoreError> {
        let effective = self
            .pipeline
            .tree
            .effective(path, item, self.pipeline.settings)?;
        let loaded = self.pipeline.variables(path, context)?;
        let mut values = loaded
            .resolver
            .scopes()
            .iter()
            .flat_map(|scope| &scope.vars);
        Ok(format!("{effective:?}").contains("{{$")
            || values.any(|(_, value)| value.text.contains("{{$")))
    }

    /// Requête fixe du moment. Un seul thread la prépare à nouveau, les autres
    /// gardent la précédente ; inchangée, elle reste la même.
    fn current(&self, prepared: &Prepared, fixed: &Fixed) -> Arc<ResolvedRequest> {
        let read = || {
            let current = fixed.current.read();
            current.unwrap_or_else(PoisonError::into_inner).clone()
        };
        let now = self.start.elapsed().as_millis() as u64;
        let due = fixed.refresh.load(Ordering::Relaxed);
        let next = now + REFRESH.as_millis() as u64;
        if now < due
            || fixed
                .refresh
                .compare_exchange(due, next, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            return read();
        }
        let known = read();
        // En cas d'échec, la requête précédente reste valable.
        match self.prepare(&prepared.path, &prepared.item, &self.context()) {
            Ok((request, _, _)) if !same(&request, &known) => {
                let request = Arc::new(request);
                let mut current = fixed
                    .current
                    .write()
                    .unwrap_or_else(PoisonError::into_inner);
                current.clone_from(&request);
                request
            }
            _ => known,
        }
    }
}

impl Scenario for Requests<'_> {
    fn shot(&self, step: usize, vu: u32, iteration: u64) -> Result<Option<Shot<'_>>, CoreError> {
        let Some(prepared) = self.items.get(step) else {
            return Ok(None);
        };
        let root = self.pipeline.tree.root();
        if let Some(fixed) = &prepared.fixed {
            let request = self.current(prepared, fixed);
            let sent = request.clone();
            let check = fixed.checks.as_ref().map(|checks| -> Check<'_> {
                Box::new(move |meta, body| {
                    let decoded = decoded(&sent, meta, body);
                    let body = decoded.as_deref().unwrap_or(body);
                    let tests = crate::runner::validations(root, checks, meta, body);
                    verdict(tests.into_iter().map(runner_test), meta.status)
                })
            });
            return Ok(Some(Shot { request, check }));
        }
        let context = SendContext {
            iteration: u32::try_from(iteration).unwrap_or(u32::MAX),
            iteration_count: u32::MAX,
            kept: self.kept.get(vu as usize).cloned(),
            ..self.context()
        };
        let (request, tail, skip) = self.prepare(&prepared.path, &prepared.item, &context)?;
        if skip {
            return Ok(None);
        }
        let request = Arc::new(request);
        let checked = is_checked(&tail.checks) || tail.post.is_some();
        let sent = request.clone();
        let check = checked.then(|| -> Check<'_> {
            Box::new(move |meta, body| self.examine(&sent, tail, meta, body))
        });
        Ok(Some(Shot { request, check }))
    }
}

impl Requests<'_> {
    /// Tests et scripts d'une réponse.
    fn examine(
        &self,
        request: &ResolvedRequest,
        tail: Tail,
        meta: &ResponseMeta,
        body: &[u8],
    ) -> Option<String> {
        let decoded = decoded(request, meta, body);
        let mut failure = None;
        let completed = complete(
            Completion {
                root: self.pipeline.tree.root(),
                db: None,
                collections: self.pipeline.collections,
                pool: self.pipeline.pool,
                policy: HistoryPolicy::default(),
                collection_id: &self.pipeline.collection_id,
                item_id: "",
                run_id: None,
                exec_id: 0,
                request,
                meta,
                body: decoded.as_deref().unwrap_or(body),
                tail: Tail {
                    ephemeral: true,
                    ..tail
                },
            },
            &mut |report: ScriptReport| {
                failure = failure.take().or(report.failure());
            },
        );
        let tests = completed.tests.into_iter().map(runner_test);
        failure
            .map(|error| error.code)
            .or_else(|| verdict(tests, meta.status))
    }
}

/// Connexions simultanées d'une requête WebSocket ou SSE.
fn run_session(
    pipeline: &Pipeline<'_>,
    test: &LoadTest,
    entry: &IndexEntry,
    campaign: &Campaign<'_>,
    on_batch: &mut dyn FnMut(&LoadBatch),
) -> Result<LoadReport, CoreError> {
    let item = pipeline.tree.read_request(&entry.path)?;
    let settings = test.realtime.as_ref();
    let (exchange, template) = match &item {
        Item::Ws(request) => {
            let given = settings.and_then(|s| s.message.clone());
            let first = || request.messages.iter().find_map(|m| m.content.clone());
            let ack_timeout = settings
                .and_then(|s| s.ack_timeout_ms)
                .map_or(ACK_TIMEOUT, |ms| Duration::from_millis(ms.into()));
            (
                Exchange::Ask { ack_timeout },
                given
                    .or_else(first)
                    .unwrap_or_else(|| format!("{{\"id\":\"{LOAD_ID}\"}}")),
            )
        }
        _ => (Exchange::Listen, String::new()),
    };
    // La marque n'est pas une variable de la collection : à l'abri du rendu.
    const HIDDEN: &str = "\u{1}loadId\u{1}";
    let template = template.replace(LOAD_ID, HIDDEN);
    let open = |_vu: u32| -> Result<Connection, CoreError> {
        let context = SendContext {
            environment: test.environment.clone(),
            persist_variables: false,
            kept: Some(Arc::default()),
            ..SendContext::default()
        };
        let (session, loaded) = crate::realtime::open_bare(pipeline, &entry.path, &item, &context)?;
        Ok(Connection {
            session,
            message: render_text(&loaded, &template)?.replace(HIDDEN, LOAD_ID),
        })
    };
    uf_load::realtime::run(campaign, &exchange, &open, on_batch)
}

/// Étapes d'une automatisation qui envoient quelque chose, groupes ouverts.
fn steps(tree: &Tree, automation: &Automation) -> Vec<(String, String)> {
    fn walk<'s>(steps: &'s [Step], out: &mut Vec<&'s Step>) {
        for step in steps {
            let before = out.len();
            for inner in uf_runner::validate::children(step) {
                walk(inner, out);
            }
            if out.len() == before {
                out.push(step);
            }
        }
    }
    let mut all = Vec::new();
    walk(&automation.steps, &mut all);
    all.into_iter()
        .map(|step| {
            let name = step.request.as_ref().and_then(|id| tree.name_of_id(id));
            (step.id.clone(), name.unwrap_or_else(|| step.id.clone()))
        })
        .collect()
}

/// Chaque utilisateur virtuel rejoue l'automatisation ; les requêtes de ses étapes
/// sont mesurées une à une.
fn run_automation(
    pipeline: &Pipeline<'_>,
    test: &LoadTest,
    automation: &Automation,
    steps: &[(String, String)],
    campaign: &Campaign<'_>,
    on_batch: &mut dyn FnMut(&LoadBatch),
) -> Result<LoadReport, CoreError> {
    use uf_load::campaign::Turn;
    let ranks: HashMap<&str, usize> = steps
        .iter()
        .enumerate()
        .map(|(rank, (id, _))| (id.as_str(), rank))
        .collect();
    let quiet = Pipeline {
        overrides: crate::runner::Overrides {
            ephemeral: true,
            ..pipeline.overrides.clone()
        },
        send: pipeline.send.clone(),
        realtime: pipeline.realtime.clone(),
        collection_id: pipeline.collection_id.clone(),
        ..*pipeline
    };
    // Un seul pilote : la fin du temps imparti arrête toutes les exécutions.
    let control = Control::new();
    let pause = Duration::from_millis(5);
    campaign.run(
        campaign.plan.peak() as usize,
        |index, worker| {
            loop {
                worker.flush();
                if worker.stopped() {
                    control.stop();
                    return Ok(());
                }
                if worker.over() {
                    return Ok(());
                }
                if !worker.wanted(index as u32) {
                    std::thread::sleep(pause);
                    continue;
                }
                match worker.begin() {
                    Turn::Over => return Ok(()),
                    Turn::Wait => {
                        worker.drop_late();
                        std::thread::sleep(pause);
                        continue;
                    }
                    Turn::Go(_) => {}
                }
                let launch = Launch {
                    run_id: new_id(),
                    ..Launch::default()
                };
                let outcome = automation::execute(
                    &quiet,
                    automation,
                    launch,
                    test.environment.clone(),
                    &control,
                    &mut |event| {
                        if worker.stopped() || worker.expired() {
                            control.stop();
                        }
                        let AutoEvent::StepDone { result } = event else {
                            return;
                        };
                        let idle =
                            matches!(result.state, StepState::Skipped | StepState::Cancelled);
                        let Some(rank) = ranks.get(result.step.as_str()) else {
                            return;
                        };
                        let failure = result
                            .error
                            .as_ref()
                            .map(|error| error.code.clone())
                            .or_else(|| failed_test(&result.tests));
                        // Une étape sans envoi n'est une mesure que si elle échoue.
                        if idle
                            || result.summary.is_some()
                            || (result.status.is_none() && failure.is_none())
                        {
                            return;
                        }
                        let latency = result.status.map(|_| {
                            Duration::from_secs_f64(result.duration_ms.max(0.0) / 1_000.0)
                        });
                        worker.record(*rank, result.status, latency, 0, failure);
                        worker.flush();
                    },
                );
                worker.end(outcome.is_ok());
                outcome?;
            }
        },
        on_batch,
    )
}

// --- Export k6 ---

/// Script k6 du test. Les secrets y sont remplacés par des variables
/// d'environnement ; scripts et valeurs générées n'y sont pas rejoués.
pub fn k6(pipeline: &Pipeline<'_>, test: &LoadTest) -> Result<String, CoreError> {
    let Target::Requests(entries) = target(pipeline.tree, &test.scenario)? else {
        return Err(CoreError::new("load-k6-unsupported").arg("feature", "scenario"));
    };
    let requests = Requests::new(pipeline, test, &entries, 1)?;
    let mut steps = Vec::new();
    let mut secrets: Vec<Secret> = Vec::new();
    let mut changing = false;
    for (prepared, entry) in requests.items.iter().zip(&entries) {
        let context = SendContext {
            kept: requests.kept.first().cloned(),
            ..requests.context()
        };
        let (request, tail, skip) = requests.prepare(&prepared.path, &prepared.item, &context)?;
        changing |= prepared.fixed.is_none();
        if skip {
            continue;
        }
        let loaded = pipeline.variables(&prepared.path, &context)?;
        let named = crate::variables::secret_entries(&loaded);
        for value in tail.secret_values {
            if value.is_empty() || secrets.iter().any(|secret| secret.value == value) {
                continue;
            }
            let name = named
                .iter()
                .find(|(_, known)| *known == value)
                .map_or("secret", |(name, _)| name);
            secrets.push(Secret {
                variable: variable(name, &secrets),
                value,
            });
        }
        steps.push(K6Step {
            name: entry.name.clone(),
            request,
        });
    }
    let notes: &[&str] = if changing {
        &["Scripts, tests and generated values ({{$guid}}...) are frozen: they are not replayed."]
    } else {
        &[]
    };
    uf_load::k6::k6(test, &steps, &secrets, notes)
}

/// Nom de variable d'environnement libre pour le secret `name`.
fn variable(name: &str, taken: &[Secret]) -> String {
    let base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let base = if base.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{base}")
    } else {
        base
    };
    (1..)
        .map(|n| match n {
            1 => base.clone(),
            n => format!("{base}_{n}"),
        })
        .find(|name| taken.iter().all(|secret| secret.variable != *name))
        .unwrap_or_default()
}
