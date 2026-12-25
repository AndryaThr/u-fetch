//! Déroulement commun à toutes les campagnes : horloge, départs, mesures par
//! thread fusionnées par le fil appelant, lots en direct et rapport final.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hdrhistogram::Histogram;
use uf_model::CoreError;
use uf_model::load::LoadTest;

use crate::plan::Plan;
use crate::report::{
    FORMAT, Latency, LoadBatch, LoadReport, LoadSample, RealtimeReport, RequestReport,
};

/// Rythme des lots, et de l'envoi des mesures de chaque thread.
const BATCH: Duration = Duration::from_millis(250);
/// Points de la chronologie d'une campagne de durée connue.
const SAMPLES: f64 = 600.0;
/// Temps laissé aux requêtes en cours une fois la durée écoulée.
const GRACE: Duration = Duration::from_secs(5);
/// Retard au-delà duquel un départ est abandonné faute d'utilisateur libre.
const LATE: Duration = Duration::from_millis(100);
/// Échecs distincts gardés : un nom de test peut contenir une valeur.
const MAX_FAILURES: usize = 100;

/// Mesures d'une requête du scénario.
#[derive(Debug)]
struct Stats {
    /// Latences en microsecondes, à 0,1 % près.
    latency: Histogram<u64>,
    requests: u64,
    errors: u64,
    bytes: u64,
    statuses: BTreeMap<u16, u64>,
    failures: BTreeMap<String, u64>,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            latency: Histogram::new(3).expect("précision valide"),
            requests: 0,
            errors: 0,
            bytes: 0,
            statuses: BTreeMap::new(),
            failures: BTreeMap::new(),
        }
    }
}

fn count_failure(failures: &mut BTreeMap<String, u64>, kind: String, count: u64) {
    if let Some(known) = failures.get_mut(&kind) {
        *known += count;
    } else if failures.len() < MAX_FAILURES {
        failures.insert(kind, count);
    } else {
        *failures.entry("load-other".into()).or_default() += count;
    }
}

impl Stats {
    fn merge(&mut self, other: &Stats) {
        // N'échoue que sans redimensionnement automatique.
        let _ = self.latency.add(&other.latency);
        self.requests += other.requests;
        self.errors += other.errors;
        self.bytes += other.bytes;
        for (status, count) in &other.statuses {
            *self.statuses.entry(*status).or_default() += count;
        }
        for (kind, count) in &other.failures {
            count_failure(&mut self.failures, kind.clone(), *count);
        }
    }

    fn report(&self, name: &str, elapsed: Duration) -> RequestReport {
        RequestReport {
            name: name.to_owned(),
            requests: self.requests as f64,
            errors: self.errors as f64,
            rps: per_second(self.requests, elapsed),
            bytes: self.bytes as f64,
            latency: Latency::of(&self.latency),
        }
    }
}

fn per_second(count: u64, elapsed: Duration) -> f64 {
    count as f64 / elapsed.as_secs_f64().max(1e-6)
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

/// Mesures par requête du scénario ; une requête jamais envoyée n'y est pas.
type Measures = BTreeMap<usize, Stats>;

/// Campagne à mener.
#[derive(Debug)]
pub struct Campaign<'a> {
    pub test: &'a LoadTest,
    pub plan: Plan,
    /// Identifiant du rapport.
    pub id: String,
    pub label: Option<String>,
    /// Noms des requêtes du scénario, dans l'ordre.
    pub names: Vec<String>,
    /// Arrêt demandé par l'utilisateur.
    pub cancel: &'a AtomicBool,
}

/// État partagé par les threads. Ils n'y touchent qu'au départ et à la fin d'un
/// passage : les mesures restent dans chaque thread.
#[derive(Debug)]
struct Shared<'a> {
    plan: &'a Plan,
    steps: usize,
    cancel: &'a AtomicBool,
    start: Instant,
    /// Un thread a échoué : les autres s'arrêtent.
    broken: AtomicBool,
    claimed: AtomicU64,
    iterations: AtomicU64,
    dropped: AtomicU64,
    active: AtomicU32,
}

/// Réponse à une demande de départ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Le passage de ce numéro peut partir.
    Go(u64),
    /// Rien à faire partir pour l'instant.
    Wait,
    /// Plus aucun départ.
    Over,
}

/// Un thread de la campagne : ses mesures, et le rythme commun.
#[derive(Debug)]
pub struct Worker<'a> {
    shared: &'a Shared<'a>,
    sender: mpsc::Sender<Measures>,
    measures: Measures,
    flushed: Instant,
}

impl Worker<'_> {
    /// Arrêt immédiat : demande de l'utilisateur, ou échec d'un autre thread.
    pub fn stopped(&self) -> bool {
        self.shared.cancel.load(Ordering::Relaxed) || self.shared.broken.load(Ordering::Relaxed)
    }

    fn elapsed(&self) -> Duration {
        self.shared.start.elapsed()
    }

    /// Vrai une fois la durée écoulée : aucune requête ne part plus.
    pub fn over(&self) -> bool {
        let limit = self.shared.plan.duration();
        limit.is_some_and(|limit| self.elapsed() >= limit)
    }

    /// Vrai quand les requêtes encore en cours ne sont plus attendues.
    pub fn expired(&self) -> bool {
        let limit = self.shared.plan.duration();
        limit.is_some_and(|limit| self.elapsed() >= limit + GRACE)
    }

    /// Temps restant avant la fin des départs.
    pub fn left(&self) -> Duration {
        let limit = self.shared.plan.duration().unwrap_or(Duration::MAX);
        limit.saturating_sub(self.elapsed())
    }

    /// Vrai si l'utilisateur virtuel `vu` doit travailler maintenant.
    pub fn wanted(&self, vu: u32) -> bool {
        vu < self.shared.plan.vus_at(self.elapsed())
    }

    /// Demande un passage du scénario pour un utilisateur virtuel libre.
    pub fn begin(&self) -> Turn {
        if self.over() || self.stopped() {
            return Turn::Over;
        }
        let shared = self.shared;
        let limit = shared.plan.iterations().unwrap_or(u64::MAX);
        let due = if shared.plan.is_open() {
            shared.plan.arrivals(self.elapsed(), shared.steps)
        } else {
            u64::MAX
        };
        let next = |claimed: u64| (claimed < limit.min(due)).then_some(claimed + 1);
        match shared
            .claimed
            .try_update(Ordering::Relaxed, Ordering::Relaxed, next)
        {
            Ok(number) => {
                shared.active.fetch_add(1, Ordering::Relaxed);
                Turn::Go(number)
            }
            Err(claimed) if claimed >= limit => Turn::Over,
            Err(_) => Turn::Wait,
        }
    }

    /// Fin d'un passage commencé par [`Worker::begin`].
    pub fn end(&self, complete: bool) {
        self.shared.active.fetch_sub(1, Ordering::Relaxed);
        if complete {
            self.shared.iterations.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Abandonne les départs trop en retard, tous les utilisateurs étant pris.
    pub fn drop_late(&self) {
        let shared = self.shared;
        if !shared.plan.is_open()
            || shared.active.load(Ordering::Relaxed) < shared.plan.peak()
            || self.over()
        {
            return;
        }
        let Some(at) = self.elapsed().checked_sub(LATE) else {
            return;
        };
        let due = shared
            .plan
            .arrivals(at, shared.steps)
            .min(shared.plan.iterations().unwrap_or(u64::MAX));
        let late = |claimed: u64| (claimed < due).then_some(due);
        if let Ok(claimed) = shared
            .claimed
            .try_update(Ordering::Relaxed, Ordering::Relaxed, late)
        {
            shared.dropped.fetch_add(due - claimed, Ordering::Relaxed);
        }
    }

    /// Enregistre une requête finie. `latency` : absente sans réponse.
    pub fn record(
        &mut self,
        step: usize,
        status: Option<u16>,
        latency: Option<Duration>,
        bytes: u64,
        failure: Option<String>,
    ) {
        let stats = self.measures.entry(step).or_default();
        stats.requests += 1;
        stats.bytes += bytes;
        if let Some(latency) = latency {
            // L'histogramme s'agrandit de lui-même.
            let _ = stats.latency.record(latency.as_micros().max(1) as u64);
        }
        if let Some(status) = status {
            *stats.statuses.entry(status).or_default() += 1;
        }
        if let Some(kind) = failure {
            stats.errors += 1;
            count_failure(&mut stats.failures, kind, 1);
        }
    }

    /// Transmet les mesures si le moment est venu.
    pub fn flush(&mut self) {
        if self.flushed.elapsed() >= BATCH {
            self.send();
        }
    }

    fn send(&mut self) {
        self.flushed = Instant::now();
        if !self.measures.is_empty() {
            // L'appelant écoute jusqu'à la fin du dernier thread.
            let _ = self.sender.send(std::mem::take(&mut self.measures));
        }
    }
}

/// Arrête les autres threads si celui-ci échoue ou panique.
struct Alarm<'a>(&'a AtomicBool, bool);

impl Drop for Alarm<'_> {
    fn drop(&mut self) {
        if self.1 {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

impl Campaign<'_> {
    /// Mène la campagne sur `threads` threads, dont `body` est le corps (numéro du
    /// thread, mesures). Les lots arrivent sur le fil appelant.
    pub fn run(
        &self,
        threads: usize,
        body: impl Fn(usize, &mut Worker<'_>) -> Result<(), CoreError> + Sync,
        on_batch: &mut dyn FnMut(&LoadBatch),
    ) -> Result<LoadReport, CoreError> {
        let started_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, millis);
        let shared = Shared {
            plan: &self.plan,
            steps: self.names.len(),
            cancel: self.cancel,
            start: Instant::now(),
            broken: AtomicBool::new(false),
            claimed: AtomicU64::new(0),
            iterations: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            active: AtomicU32::new(0),
        };
        let (sender, receiver) = mpsc::channel::<Measures>();
        let mut progress = Progress::new(&shared);
        let outcome = std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(threads);
            for index in 0..threads {
                let sender = sender.clone();
                let (shared, body) = (&shared, &body);
                let thread = std::thread::Builder::new().name("uf-load".into());
                let spawned = thread.spawn_scoped(scope, move || {
                    let mut alarm = Alarm(&shared.broken, true);
                    let mut worker = Worker {
                        shared,
                        sender,
                        measures: Measures::new(),
                        flushed: Instant::now(),
                    };
                    let result = body(index, &mut worker);
                    worker.send();
                    alarm.1 = result.is_err();
                    result
                });
                match spawned {
                    Ok(handle) => handles.push(handle),
                    Err(error) => {
                        shared.broken.store(true, Ordering::Relaxed);
                        return Err(CoreError::new("load-threads")
                            .arg("count", threads.to_string())
                            .arg("message", error.to_string()));
                    }
                }
            }
            drop(sender);
            loop {
                match receiver.recv_timeout(progress.next_batch()) {
                    Ok(measures) => progress.add(&measures),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                progress.emit(on_batch);
            }
            for handle in handles {
                // Une panique d'un thread reste une panique.
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            }
            Ok(())
        });
        outcome?;
        let elapsed = shared.start.elapsed();
        progress.finish(elapsed, on_batch);
        let total = &progress.total;
        let counts = |(key, count): (&String, &u64)| (key.clone(), *count as f64);
        let mut report = LoadReport {
            format: FORMAT,
            id: self.id.clone(),
            name: self.test.name.clone(),
            scenario: self.test.scenario.clone(),
            label: self.label.clone(),
            started_at,
            duration: millis(elapsed),
            vus: self.plan.peak(),
            rate: self.test.rate,
            iterations: shared.iterations.load(Ordering::Relaxed) as f64,
            dropped: shared.dropped.load(Ordering::Relaxed) as f64,
            total: total.report("", elapsed),
            requests: self
                .names
                .iter()
                .enumerate()
                .map(|(step, name)| match progress.steps.get(&step) {
                    Some(stats) => stats.report(name, elapsed),
                    None => Stats::default().report(name, elapsed),
                })
                .collect(),
            statuses: total
                .statuses
                .iter()
                .map(|(status, count)| (status.to_string(), *count as f64))
                .collect(),
            failures: total.failures.iter().map(counts).collect(),
            timeline: std::mem::take(&mut progress.timeline),
            realtime: None,
            breaches: Vec::new(),
            stopped: self.cancel.load(Ordering::Relaxed),
        };
        report.breaches = report.breaches(self.test.thresholds.as_ref());
        Ok(report)
    }
}

impl LoadReport {
    /// Ajoute les mesures propres aux connexions temps réel.
    #[must_use]
    pub(crate) fn with_realtime(mut self, realtime: RealtimeReport) -> Self {
        self.realtime = Some(realtime);
        self
    }
}

/// Fusion des mesures, lots et chronologie, sur le fil appelant.
struct Progress<'a> {
    shared: &'a Shared<'a>,
    total: Stats,
    steps: Measures,
    /// Mesures depuis le dernier point de la chronologie.
    window: Stats,
    timeline: Vec<LoadSample>,
    interval: Duration,
    sampled: Duration,
    emitted: Duration,
}

impl<'a> Progress<'a> {
    fn new(shared: &'a Shared<'a>) -> Self {
        let interval = shared
            .plan
            .duration()
            .map_or(BATCH, |duration| duration.div_f64(SAMPLES).max(BATCH));
        Self {
            shared,
            total: Stats::default(),
            steps: Measures::new(),
            window: Stats::default(),
            timeline: Vec::new(),
            interval,
            sampled: Duration::ZERO,
            emitted: Duration::ZERO,
        }
    }

    fn next_batch(&self) -> Duration {
        (self.emitted + BATCH).saturating_sub(self.shared.start.elapsed())
    }

    fn add(&mut self, measures: &Measures) {
        for (step, stats) in measures {
            self.total.merge(stats);
            self.window.merge(stats);
            self.steps.entry(*step).or_default().merge(stats);
        }
    }

    fn emit(&mut self, on_batch: &mut dyn FnMut(&LoadBatch)) {
        let elapsed = self.shared.start.elapsed();
        if elapsed >= self.emitted + BATCH {
            let sample = (elapsed >= self.sampled + self.interval).then(|| self.sample(elapsed));
            self.batch(elapsed, sample, on_batch);
        }
    }

    /// Dernier lot : tout ce qui restait à compter.
    fn finish(&mut self, elapsed: Duration, on_batch: &mut dyn FnMut(&LoadBatch)) {
        let sample = (self.window.requests > 0).then(|| self.sample(elapsed));
        self.batch(elapsed, sample, on_batch);
    }

    fn sample(&mut self, elapsed: Duration) -> LoadSample {
        let window = std::mem::take(&mut self.window);
        let latency = Latency::of(&window.latency);
        let sample = LoadSample {
            at: millis(elapsed),
            active: self.shared.active.load(Ordering::Relaxed),
            rps: per_second(window.requests, elapsed.saturating_sub(self.sampled)),
            errors: window.errors as f64,
            p50: latency.p50,
            p99: latency.p99,
        };
        self.sampled = elapsed;
        self.timeline.push(sample);
        sample
    }

    fn batch(
        &mut self,
        elapsed: Duration,
        sample: Option<LoadSample>,
        on_batch: &mut dyn FnMut(&LoadBatch),
    ) {
        self.emitted = elapsed;
        on_batch(&LoadBatch {
            elapsed: millis(elapsed),
            active: self.shared.active.load(Ordering::Relaxed),
            total: self.total.report("", elapsed),
            failures: self
                .total
                .failures
                .iter()
                .map(|(kind, count)| (kind.clone(), *count as f64))
                .collect(),
            sample,
        });
    }
}
