//! Mode watch (plan 40) : rejoue une requête, un dossier ou une automatisation
//! à chaque changement d'un fichier surveillé ou à intervalle fixe.
//!
//! Le runner (plan 30) et les automatisations (plan 31) exécutent ; ici on ne
//! fait que déclencher, fusionner les rafales et annuler proprement. Une seule
//! exécution tourne à la fois : un déclenchement reçu pendant celle-ci devient
//! une seule relance à la fin.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uf_db::{LocalDb, MAX_WATCH_RUNS};
use uf_model::CoreError;
use uf_runner::{RunReport, RunSummary};
use uf_store::index::EntryKind;

use crate::automation::{self, Control, Launch};
use crate::runner::{self, Pipeline, RunRequest};
use crate::tree::{Tree, relevant};
use crate::watch::{self, Watcher};

/// Silence par défaut avant de relancer après une modification.
pub const DEFAULT_DEBOUNCE_MS: u64 = 300;

/// Période de vérification de l'arrêt pendant l'attente d'un déclenchement.
const STOP_POLL: Duration = Duration::from_millis(50);

/// Cible du mode watch : un fichier de requête, un dossier ou une automatisation.
/// Les chemins sont des chemins de la collection, avec `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum WatchTarget {
    Request {
        path: String,
    },
    /// Dossier de requêtes ; `collection` désigne toute la collection.
    Folder {
        path: String,
    },
    Automation {
        path: String,
    },
}

impl WatchTarget {
    pub fn path(&self) -> &str {
        match self {
            WatchTarget::Request { path }
            | WatchTarget::Folder { path }
            | WatchTarget::Automation { path } => path,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            WatchTarget::Request { .. } => "request",
            WatchTarget::Folder { .. } => "folder",
            WatchTarget::Automation { .. } => "automation",
        }
    }

    /// Clé de l'historique : le type et le chemin normalisé de la cible.
    pub fn key(&self) -> String {
        format!("{}:{}", self.kind(), self.path())
    }
}

/// Déclencheurs du mode watch. Sans aucun des trois, rien ne relancerait.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WatchTriggers {
    /// Surveiller toute la collection (fichiers de requêtes et automatisations).
    #[serde(default)]
    pub collection: bool,
    /// Dossiers ou fichiers externes (code source de l'API).
    #[serde(default)]
    #[cfg_attr(feature = "specta", specta(type = Vec<String>))]
    pub paths: Vec<PathBuf>,
    /// Intervalle de relance ; `None` : aucun minuteur.
    #[serde(default, with = "opt_millis")]
    #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
    pub interval: Option<Duration>,
}

/// Configuration d'une session de watch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WatchRun {
    pub target: WatchTarget,
    #[serde(default)]
    pub triggers: WatchTriggers,
    /// Silence avant de relancer après une modification (300 ms par défaut).
    #[serde(default = "default_debounce", with = "millis")]
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub debounce: Duration,
    /// Environnement imposé (identificateur ou nom) ; sinon l'actif.
    #[serde(default)]
    pub environment: Option<String>,
}

impl WatchRun {
    /// Watch minimal d'une cible : la collection surveillée, 300 ms de silence.
    pub fn new(target: WatchTarget) -> Self {
        Self {
            target,
            triggers: WatchTriggers {
                collection: true,
                ..WatchTriggers::default()
            },
            debounce: default_debounce(),
            environment: None,
        }
    }
}

/// État d'un test à la fin d'une exécution, pour la tendance et les régressions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WatchTest {
    /// Nom lisible : `Requête › nom du test` (ou `Étape › nom du test`).
    pub name: String,
    pub passed: bool,
    #[serde(default)]
    pub skipped: bool,
    pub error: Option<String>,
}

/// Résultat d'une exécution du mode watch, conservé dans l'historique local.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WatchRecord {
    pub run_id: String,
    /// Millisecondes Unix du début de l'exécution.
    pub started_at: f64,
    pub duration_ms: f64,
    pub summary: RunSummary,
    pub tests: Vec<WatchTest>,
    /// Tests passés de vert à rouge depuis l'exécution précédente.
    #[serde(default)]
    pub regressions: Vec<String>,
    /// Erreur qui a empêché l'exécution (cible disparue…) ; pas un échec de test.
    pub error: Option<CoreError>,
}

/// Événements en flux d'une session de watch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum WatchEvent {
    RunStarted {
        run_id: String,
        started_at: f64,
        /// Rang de l'exécution dans la session, à partir de 1.
        runs: u32,
    },
    RunFinished {
        record: WatchRecord,
    },
    /// Émis juste après `RunFinished` quand un test était vert et devient rouge.
    Regression {
        run_id: String,
        tests: Vec<String>,
    },
    /// Une erreur empêche de continuer la surveillance (les watchers sont fermés).
    Failed {
        error: CoreError,
    },
    Stopped {
        runs: u32,
    },
}

/// Bilan d'une session arrêtée.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WatchSummary {
    /// Exécutions terminées (les exécutions annulées ne comptent pas).
    pub runs: u32,
    pub stopped: bool,
    pub last: Option<WatchRecord>,
}

mod millis {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(u64::try_from(value.as_millis()).unwrap_or(u64::MAX))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
        let ms = u64::deserialize(deserializer)?;
        Ok(Duration::from_millis(ms))
    }
}

mod opt_millis {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        value: &Option<Duration>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => {
                serializer.serialize_some(&u64::try_from(value.as_millis()).unwrap_or(u64::MAX))
            }
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Duration>, D::Error> {
        Ok(Option::<u64>::deserialize(deserializer)?.map(Duration::from_millis))
    }
}

fn default_debounce() -> Duration {
    Duration::from_millis(DEFAULT_DEBOUNCE_MS)
}

fn unix_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

fn is_sendable(kind: EntryKind) -> bool {
    matches!(
        kind,
        EntryKind::Request | EntryKind::Soap | EntryKind::Graphql
    )
}

/// Dossier d'un chemin de dossier : `collection/a/_folder.yaml` → `collection/a`.
fn folder_dir(path: &str) -> String {
    let path = path.replace('\\', "/");
    let trimmed = path.trim_end_matches('/');
    let dir = trimmed
        .strip_suffix("_folder.yaml")
        .map_or(trimmed, |dir| dir.trim_end_matches('/'));
    if dir.is_empty() {
        "collection".to_owned()
    } else {
        dir.to_owned()
    }
}

fn request_kinds(target: &WatchTarget) -> &'static str {
    match target {
        WatchTarget::Request { .. } => "request",
        WatchTarget::Folder { .. } => "folder",
        WatchTarget::Automation { .. } => "automation",
    }
}

fn unknown(path: &str) -> CoreError {
    CoreError::new("watch-target-unknown").arg("target", path.to_owned())
}

/// Cible ramenée à son chemin canonique (identifiant ou chemin plus court
/// acceptés). Ne vérifie pas son existence : [`validate_target`] le fait.
fn canonical_target(tree: &Tree, target: &WatchTarget) -> WatchTarget {
    let entries = tree.snapshot().entries;
    match target {
        WatchTarget::Request { path } => {
            let found = entries
                .iter()
                .find(|entry| entry.id == *path || entry.path == *path);
            match found {
                Some(entry) if is_sendable(entry.kind) => WatchTarget::Request {
                    path: entry.path.clone(),
                },
                _ => WatchTarget::Request {
                    path: path.trim().replace('\\', "/"),
                },
            }
        }
        WatchTarget::Folder { path } => {
            let mut wanted = path.trim().replace('\\', "/");
            if let Some(entry) = entries
                .iter()
                .find(|entry| entry.id == *path || entry.path == *path)
                && entry.kind == EntryKind::Folder
            {
                wanted = entry.path.clone();
            }
            WatchTarget::Folder {
                path: folder_dir(&wanted),
            }
        }
        WatchTarget::Automation { path } => {
            let found = entries.iter().find(|entry| {
                (entry.id == *path || entry.path == *path) && entry.kind == EntryKind::Automation
            });
            match found {
                Some(entry) => WatchTarget::Automation {
                    path: entry.path.clone(),
                },
                None => WatchTarget::Automation {
                    path: path.trim().replace('\\', "/"),
                },
            }
        }
    }
}

/// Vérifie que la cible existe et a le bon type. Le disque doit être à jour.
fn validate_target(tree: &Tree, target: &WatchTarget) -> Result<(), CoreError> {
    let entries = tree.snapshot().entries;
    match target {
        WatchTarget::Request { path } => {
            let entry = entries
                .iter()
                .find(|entry| entry.path == *path)
                .ok_or_else(|| unknown(path))?;
            if !is_sendable(entry.kind) {
                return Err(CoreError::new("watch-target-kind")
                    .arg("target", path.as_str())
                    .arg("kind", request_kinds(target)));
            }
        }
        WatchTarget::Automation { path } => {
            let entry = entries
                .iter()
                .find(|entry| entry.path == *path)
                .ok_or_else(|| unknown(path))?;
            if entry.kind != EntryKind::Automation {
                return Err(CoreError::new("watch-target-kind")
                    .arg("target", path.as_str())
                    .arg("kind", request_kinds(target)));
            }
        }
        WatchTarget::Folder { path } => {
            let exists = *path == "collection"
                || entries.iter().any(|entry| {
                    entry.kind == EntryKind::Folder && folder_dir(&entry.path) == *path
                });
            if !exists {
                return Err(unknown(path));
            }
        }
    }
    Ok(())
}

/// Requêtes d'un dossier dans l'ordre de l'arbre ; la collection entière pour
/// `collection`.
fn folder_items(tree: &Tree, folder: &str) -> Result<Vec<String>, CoreError> {
    tree.reconcile()?;
    let prefix = format!("{folder}/");
    let items: Vec<String> = tree
        .snapshot()
        .entries
        .into_iter()
        .filter(|entry| is_sendable(entry.kind) && entry.path.starts_with(&prefix))
        .map(|entry| entry.path)
        .collect();
    if items.is_empty() {
        return Err(CoreError::new("run-plan-empty"));
    }
    Ok(items)
}

/// Valide une configuration avant de démarrer une session : déclencheurs,
/// chemins surveillés et cible. Utile aux hôtes (IPC) pour échouer tôt.
pub fn check(pipeline: &Pipeline<'_>, spec: &WatchRun) -> Result<(), CoreError> {
    check_triggers(spec)?;
    pipeline.tree.reconcile()?;
    let target = canonical_target(pipeline.tree, &spec.target);
    validate_target(pipeline.tree, &target)?;
    for path in &spec.triggers.paths {
        check_watch_path(path)?;
    }
    Ok(())
}

fn check_watch_path(path: &Path) -> Result<(), CoreError> {
    std::fs::metadata(path).map_err(|_| {
        CoreError::new("watch-path-missing").arg("path", path.display().to_string())
    })?;
    std::fs::canonicalize(path).map_err(|_| {
        CoreError::new("watch-path-missing").arg("path", path.display().to_string())
    })?;
    Ok(())
}

fn check_triggers(spec: &WatchRun) -> Result<(), CoreError> {
    if !spec.triggers.collection
        && spec.triggers.paths.is_empty()
        && spec.triggers.interval.is_none()
    {
        return Err(CoreError::new("watch-no-triggers"));
    }
    if spec.triggers.interval == Some(Duration::ZERO) {
        return Err(CoreError::new("watch-interval-zero"));
    }
    Ok(())
}

/// Prépare la surveillance d'un chemin externe : le dossier est surveillé
/// récursivement, un fichier via son dossier parent.
fn external_watch(
    path: &Path,
    debounce: Duration,
    notify: impl Fn() + Send + 'static,
) -> Result<Watcher, CoreError> {
    let meta = std::fs::metadata(path).map_err(|_| {
        CoreError::new("watch-path-missing").arg("path", path.display().to_string())
    })?;
    let canonical = std::fs::canonicalize(path).map_err(|_| {
        CoreError::new("watch-path-missing").arg("path", path.display().to_string())
    })?;
    let failed =
        |error: notify::Error| CoreError::new("watch-failed").arg("reason", error.to_string());
    if meta.is_dir() {
        let root = canonical.clone();
        watch::watch_with(
            &canonical,
            true,
            debounce,
            move |changed| relevant(&root, changed),
            move |_| notify(),
        )
        .map_err(failed)
    } else {
        let name = canonical.file_name().map(std::ffi::OsStr::to_os_string);
        let parent = canonical
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        watch::watch_with(
            &parent,
            false,
            debounce,
            move |changed| changed.file_name() == name.as_deref(),
            move |_| notify(),
        )
        .map_err(failed)
    }
}

/// Tests d'une exécution, préfixés par leur requête ou étape pour rester
/// stables d'une exécution à l'autre.
fn tests_of(report: &RunReport) -> Vec<WatchTest> {
    let mut tests = Vec::new();
    for result in &report.results {
        for test in &result.tests {
            tests.push(WatchTest {
                name: format!("{} › {}", result.name, test.name),
                passed: test.passed,
                skipped: test.skipped,
                error: test.error.clone(),
            });
        }
    }
    tests
}

fn state_map(tests: &[WatchTest]) -> HashMap<String, bool> {
    tests
        .iter()
        .filter(|test| !test.skipped)
        .map(|test| (test.name.clone(), test.passed))
        .collect()
}

/// Un test vert à l'exécution précédente et rouge maintenant.
fn regressions(previous: &HashMap<String, bool>, tests: &[WatchTest]) -> Vec<String> {
    tests
        .iter()
        .filter(|test| !test.skipped && !test.passed && previous.get(&test.name) == Some(&true))
        .map(|test| test.name.clone())
        .collect()
}

fn empty_summary() -> RunSummary {
    RunSummary {
        iterations: 0,
        requests: 0,
        passed: 0,
        failed: 0,
        skipped: 0,
        tests: 0,
        failed_tests: 0,
        stopped: false,
    }
}

fn execute(
    pipeline: &Pipeline<'_>,
    target: &WatchTarget,
    run_id: &str,
    cancel: &Arc<AtomicBool>,
    environment: Option<&str>,
) -> Result<RunReport, CoreError> {
    match target {
        WatchTarget::Request { path } => run_requests(
            pipeline,
            vec![path.clone()],
            run_id,
            cancel.clone(),
            environment,
        ),
        WatchTarget::Folder { path } => {
            let items = folder_items(pipeline.tree, path)?;
            run_requests(pipeline, items, run_id, cancel.clone(), environment)
        }
        WatchTarget::Automation { path } => {
            let automation = pipeline.tree.read_automation(path)?;
            automation::check(&automation)?;
            let control = Arc::new(Control::new());
            let bridge = stop_bridge(control.clone(), cancel.clone());
            let launch = Launch {
                run_id: run_id.to_owned(),
                ..Launch::default()
            };
            let result = automation::execute(
                pipeline,
                &automation,
                launch,
                environment.map(str::to_owned),
                &control,
                &mut |_| {},
            );
            drop(bridge);
            Ok(result?.0.to_run_report())
        }
    }
}

fn run_requests(
    pipeline: &Pipeline<'_>,
    items: Vec<String>,
    run_id: &str,
    cancel: Arc<AtomicBool>,
    environment: Option<&str>,
) -> Result<RunReport, CoreError> {
    let plan = runner::build_plan(
        pipeline.tree,
        &RunRequest {
            items,
            iterations: 1,
            data: None,
            delay_ms: 0,
            persist_variables: false,
            bail: false,
            environment: environment.map(str::to_owned),
        },
    )?;
    Ok(runner::run(
        pipeline,
        &plan,
        run_id,
        cancel,
        Arc::default(),
        |_| {},
    ))
}

/// Reporte l'arrêt demandé sur le [`Control`] d'une automatisation.
struct StopBridge {
    done: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for StopBridge {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn stop_bridge(control: Arc<Control>, cancel: Arc<AtomicBool>) -> StopBridge {
    let done = Arc::new(AtomicBool::new(false));
    let flag = done.clone();
    let handle = std::thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            if cancel.load(Ordering::SeqCst) {
                control.stop();
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    StopBridge {
        done,
        handle: Some(handle),
    }
}

/// Résultats d'une cible, du plus récent au plus ancien.
pub fn history(
    tree: &Tree,
    target: &WatchTarget,
    limit: usize,
) -> Result<Vec<WatchRecord>, CoreError> {
    tree.reconcile()?;
    let target = canonical_target(tree, target);
    let db = LocalDb::open(&tree.root().join(".ufetch").join("local.db"))?;
    Ok(db
        .watch_runs(&target.key(), limit)?
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect())
}

/// Lance une session de watch et la mène jusqu'à l'arrêt demandé par `cancel`.
///
/// L'envoi du `Pipeline` doit lui aussi respecter ce drapeau (le CLI et l'app
/// le construisent ainsi) pour interrompre une requête en vol. Rend la main
/// après avoir annulé l'exécution en cours et fermé les watchers.
pub fn run(
    pipeline: &Pipeline<'_>,
    spec: &WatchRun,
    cancel: Arc<AtomicBool>,
    mut on_event: impl FnMut(WatchEvent),
) -> Result<WatchSummary, CoreError> {
    check_triggers(spec)?;
    pipeline.tree.reconcile()?;
    let target = canonical_target(pipeline.tree, &spec.target);
    validate_target(pipeline.tree, &target)?;
    let key = target.key();
    let debounce = spec.debounce;

    let (tx, rx) = mpsc::channel::<()>();
    let mut watchers: Vec<Watcher> = Vec::new();
    // Les watchers sont posés avant la première exécution : un changement
    // pendant celle-ci ne doit pas être perdu.
    if spec.triggers.collection {
        let root = pipeline.tree.root().to_path_buf();
        let watcher = watch::watch_with(
            &root,
            true,
            debounce,
            {
                let root = root.clone();
                move |changed| relevant(&root, changed)
            },
            poke_batch(&tx),
        )
        .map_err(|error| CoreError::new("watch-failed").arg("reason", error.to_string()))?;
        watchers.push(watcher);
    }
    for path in &spec.triggers.paths {
        watchers.push(external_watch(path, debounce, poke(&tx))?);
    }

    let db = LocalDb::open(&pipeline.tree.root().join(".ufetch").join("local.db")).ok();
    // Dernier résultat terminé : une erreur d'exécution ne remet pas à zéro la
    // comparaison des tests (sinon une panne ferait oublier les tests verts).
    let mut previous: HashMap<String, bool> = db
        .as_ref()
        .and_then(|db| db.watch_runs(&key, MAX_WATCH_RUNS).ok())
        .and_then(|records| {
            records
                .iter()
                .filter_map(|text| serde_json::from_str::<WatchRecord>(text).ok())
                .find(|record| record.error.is_none())
        })
        .map_or_else(HashMap::new, |record| state_map(&record.tests));

    let interval = spec.triggers.interval;
    let mut tick = interval.map(|every| Instant::now() + every);
    let mut pending: Option<Instant> = None;
    let mut launch_now = true;
    let mut runs = 0u32;
    let mut last = None;

    loop {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let now = Instant::now();
        if launch_now || pending.is_some_and(|due| due <= now) {
            launch_now = false;
            pending = None;
            if tick.is_some_and(|at| at <= now) {
                tick = interval.map(|every| now + every);
            }
            let started_at = unix_ms();
            let run_id = crate::collections::new_id();
            on_event(WatchEvent::RunStarted {
                run_id: run_id.clone(),
                started_at,
                runs: runs + 1,
            });
            let started = Instant::now();
            let result = execute(
                pipeline,
                &target,
                &run_id,
                &cancel,
                spec.environment.as_deref(),
            );
            if cancel.load(Ordering::SeqCst) {
                // Exécution annulée par l'arrêt : ni historique, ni régression.
                break;
            }
            let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
            let (summary, tests, error) = match result {
                Ok(report) => (report.summary.clone(), tests_of(&report), None),
                Err(error) => (empty_summary(), Vec::new(), Some(error)),
            };
            let ran = error.is_none();
            let regressed = regressions(&previous, &tests);
            let record = WatchRecord {
                run_id,
                started_at,
                duration_ms,
                summary,
                tests,
                regressions: regressed.clone(),
                error,
            };
            if let Some(db) = &db
                && let Ok(text) = serde_json::to_string(&record)
            {
                let _ = db.watch_run_insert(&key, record.started_at, &text);
            }
            if ran {
                previous = state_map(&record.tests);
            }
            on_event(WatchEvent::RunFinished {
                record: record.clone(),
            });
            if !regressed.is_empty() {
                on_event(WatchEvent::Regression {
                    run_id: record.run_id.clone(),
                    tests: regressed,
                });
            }
            runs += 1;
            last = Some(record);
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            // Un ou plusieurs intervalles ont échu pendant l'exécution : une
            // seule relance immédiate, le prochain tic repart de maintenant.
            if tick.is_some_and(|at| at <= Instant::now()) {
                pending = Some(Instant::now());
                tick = interval.map(|every| Instant::now() + every);
            }
            continue;
        }

        let mut timeout = STOP_POLL;
        if let Some(due) = pending {
            timeout = timeout.min(due.saturating_duration_since(now));
        }
        if let Some(at) = tick {
            timeout = timeout.min(at.saturating_duration_since(now));
        }
        match rx.recv_timeout(timeout) {
            Ok(()) => {
                // Tous les signaux en attente comptent pour la même rafale.
                while rx.try_recv().is_ok() {}
                pending = Some(Instant::now() + debounce);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(STOP_POLL),
        }
        if tick.is_some_and(|at| at <= Instant::now()) {
            pending = Some(Instant::now());
            tick = interval.map(|every| Instant::now() + every);
        }
    }
    drop(watchers);
    on_event(WatchEvent::Stopped { runs });
    Ok(WatchSummary {
        runs,
        stopped: cancel.load(Ordering::SeqCst),
        last,
    })
}

fn poke(tx: &Sender<()>) -> impl Fn() + Send + 'static {
    let tx = tx.clone();
    move || {
        let _ = tx.send(());
    }
}

fn poke_batch(tx: &Sender<()>) -> impl Fn(Vec<PathBuf>) + Send + 'static {
    let poke = poke(tx);
    move |_| poke()
}
