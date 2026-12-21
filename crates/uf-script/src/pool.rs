//! Pool de threads : un runtime QuickJS par thread (un runtime n'est pas `Send`).

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::sandbox::Sandbox;
use crate::{ScriptHost, ScriptJob, ScriptResult};

struct Work {
    job: ScriptJob,
    host: Arc<dyn ScriptHost>,
    reply: Sender<ScriptResult>,
}

/// Pool d'exécution des scripts. Les runtimes se créent au premier job.
#[derive(Debug)]
pub struct ScriptPool {
    sender: Mutex<Sender<Work>>,
    threads: usize,
}

impl ScriptPool {
    /// `threads` workers (au moins 1) ; par défaut le nombre de cœurs, au plus 4.
    pub fn new(threads: Option<usize>) -> Self {
        let threads = threads
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(1)
                    .min(4)
            })
            .max(1);
        let (sender, receiver) = mpsc::channel::<Work>();
        let receiver = Arc::new(Mutex::new(receiver));
        for index in 0..threads {
            let receiver = receiver.clone();
            let _ = std::thread::Builder::new()
                .name(format!("uf-script-{index}"))
                .stack_size(crate::STACK_SIZE)
                .spawn(move || worker(&receiver));
        }
        Self {
            sender: Mutex::new(sender),
            threads,
        }
    }

    /// Nombre de workers.
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// Exécute `job` sur un worker et attend son résultat.
    pub fn run(&self, job: ScriptJob, host: Arc<dyn ScriptHost>) -> ScriptResult {
        let (reply, answer) = mpsc::channel();
        let sent = self
            .sender
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(Work { job, host, reply });
        match sent.ok().and_then(|()| answer.recv().ok()) {
            Some(result) => result,
            None => {
                let mut result = ScriptResult::default();
                result.errors.push(crate::ScriptFailure {
                    code: "script-error".into(),
                    message: "script worker unavailable".into(),
                    origin: String::new(),
                    source: None,
                    line: None,
                });
                result
            }
        }
    }
}

fn worker(receiver: &Mutex<Receiver<Work>>) {
    let mut sandbox = Sandbox::new();
    loop {
        let work = {
            let guard = receiver.lock().unwrap_or_else(|e| e.into_inner());
            guard.recv()
        };
        let Ok(work) = work else { return };
        let result = sandbox.run(&work.job, &work.host);
        let _ = work.reply.send(result);
    }
}
