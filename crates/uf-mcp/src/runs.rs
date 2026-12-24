//! Exécutions lancées par des agents : elles durent plus qu'un appel.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use uf_core::CoreError;

use crate::lock;
use crate::tools::send::Finished;

/// Exécutions gardées pour être relues.
const KEPT: usize = 50;

#[derive(Debug, Default)]
struct State {
    done: u32,
    total: Option<u32>,
    last: String,
    end: Option<Result<Finished, String>>,
}

pub(crate) struct Run {
    pub id: String,
    kind: &'static str,
    name: String,
    state: Mutex<State>,
    moved: Condvar,
    stop: Box<dyn Fn() + Send + Sync>,
}

/// État d'une exécution, tel que l'agent le lit.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunView {
    run_id: String,
    /// `automation` or `collection`
    kind: String,
    name: String,
    /// `running`, `passed`, `failed` or `stopped`
    state: String,
    /// Requests or steps already finished
    done: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    failures: Vec<Value>,
    /// Files written by the automation
    #[serde(skip_serializing_if = "Vec::is_empty")]
    files: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    /// Resource with the full report; subscribe to it to know when the run ends
    report: String,
}

impl Run {
    pub fn new(kind: &'static str, name: &str, stop: Box<dyn Fn() + Send + Sync>) -> Arc<Self> {
        Arc::new(Self {
            id: uf_core::collections::new_id(),
            kind,
            name: name.to_owned(),
            state: Mutex::default(),
            moved: Condvar::new(),
            stop,
        })
    }

    pub fn uri(&self) -> String {
        format!("ufetch://runs/{}/report", self.id)
    }

    pub fn step(&self, name: &str, total: Option<u32>) {
        let mut state = lock(&self.state);
        state.done += 1;
        state.total = total;
        name.clone_into(&mut state.last);
        self.moved.notify_all();
    }

    pub fn finish(&self, end: Result<Finished, String>) {
        lock(&self.state).end = Some(end);
        self.moved.notify_all();
    }

    pub fn cancel(&self) {
        (self.stop)();
    }

    /// Attend la fin, `limit` millisecondes au plus, en disant l'avancement.
    pub fn wait(
        &self,
        limit: u32,
        cancelled: &dyn Fn() -> bool,
        progress: &dyn Fn(u32, u32, &str),
    ) {
        let deadline = Instant::now() + Duration::from_millis(u64::from(limit));
        let mut state = lock(&self.state);
        let mut told = state.done;
        while state.end.is_none() && Instant::now() < deadline && !cancelled() {
            let pause = Duration::from_millis(100);
            state = self
                .moved
                .wait_timeout(state, pause)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            if state.done != told {
                told = state.done;
                progress(state.done, state.total.unwrap_or(0), &state.last);
            }
        }
    }

    pub fn view(&self) -> RunView {
        let state = lock(&self.state);
        let (end, error) = match &state.end {
            Some(Ok(end)) => (Some(end), None),
            Some(Err(error)) => (None, Some(error.clone())),
            None => (None, None),
        };
        let name = match (end, &error) {
            (Some(end), _) if end.stopped => "stopped",
            (Some(end), _) if end.passed => "passed",
            (None, None) => "running",
            _ => "failed",
        };
        RunView {
            run_id: self.id.clone(),
            kind: self.kind.to_owned(),
            name: self.name.clone(),
            state: name.to_owned(),
            done: state.done,
            total: state.total,
            summary: end.map(|end| end.summary.clone()),
            failures: end.map(|end| end.failures.clone()).unwrap_or_default(),
            files: end.map(|end| end.files.clone()).unwrap_or_default(),
            error,
            report: self.uri(),
        }
    }

    /// Rapport complet ; `None` tant que l'exécution dure.
    pub fn report(&self) -> Option<Value> {
        match &lock(&self.state).end {
            Some(Ok(end)) => Some(end.report.clone()),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(crate) struct Runs(Mutex<VecDeque<Arc<Run>>>);

impl Runs {
    pub fn add(&self, run: Arc<Run>) {
        let mut runs = lock(&self.0);
        runs.push_back(run);
        if runs.len() > KEPT {
            // Une exécution en cours reste joignable.
            let ended = runs.iter().position(|run| lock(&run.state).end.is_some());
            ended.map(|at| runs.remove(at));
        }
    }

    pub fn get(&self, id: &str) -> Result<Arc<Run>, CoreError> {
        lock(&self.0)
            .iter()
            .find(|run| run.id == id)
            .cloned()
            .ok_or_else(|| CoreError::new("mcp-run-unknown").arg("id", id))
    }

    pub fn ids(&self) -> Vec<(String, String)> {
        lock(&self.0)
            .iter()
            .map(|run| (run.uri(), run.name.clone()))
            .collect()
    }

    pub fn cancel_all(&self) {
        lock(&self.0).iter().for_each(|run| run.cancel());
    }
}
