//! Questions posées à l'utilisateur dans la fenêtre : accord demandé par un agent
//! (plan 52), passphrase ou compte demandés par git (plan 85).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use serde::Serialize;
use uf_app_macros::command;
use uf_core::git::askpass::{Answer, Asker, Question, interactive};

use crate::{App, Channel, State};

/// Temps entre deux vérifications que la réponse est toujours attendue.
const STEP: Duration = Duration::from_millis(100);

/// Questions en attente d'une réponse `A`, montrées aux fenêtres par des messages `E`.
pub(crate) struct Asks<E, A> {
    windows: Mutex<Vec<Channel<E>>>,
    waiting: Mutex<HashMap<String, mpsc::Sender<A>>>,
}

impl<E, A> Default for Asks<E, A> {
    fn default() -> Self {
        Self {
            windows: Mutex::default(),
            waiting: Mutex::default(),
        }
    }
}

impl<E: Clone + Serialize, A> Asks<E, A> {
    pub(crate) fn watch(&self, window: Channel<E>) {
        self.windows.lock().expect("verrou").push(window);
    }

    /// Prévient chaque fenêtre ; faux s'il n'y en a plus.
    fn tell(&self, event: &E) -> bool {
        let mut windows = self.windows.lock().expect("verrou");
        windows.retain(|window| window.send(event.clone()).is_ok());
        !windows.is_empty()
    }

    /// Montre `ask`, puis `done` quand la question n'attend plus. `None` : aucune
    /// fenêtre ; `Some(None)` : pas de réponse à temps, ou `wanted` devenu faux.
    pub(crate) fn ask(
        &self,
        ask: impl FnOnce(String) -> E,
        done: impl FnOnce(String) -> E,
        patience: Duration,
        wanted: &dyn Fn() -> bool,
    ) -> Option<Option<A>> {
        let id = uf_core::collections::new_id();
        let (answer, answered) = mpsc::channel();
        self.waiting
            .lock()
            .expect("verrou")
            .insert(id.clone(), answer);
        let shown = self.tell(&ask(id.clone()));
        let end = Instant::now() + patience;
        let answer = shown.then(|| {
            loop {
                match answered.recv_timeout(STEP) {
                    Ok(answer) => return Some(answer),
                    Err(mpsc::RecvTimeoutError::Timeout) if wanted() && Instant::now() < end => {}
                    Err(_) => return None,
                }
            }
        });
        self.waiting.lock().expect("verrou").remove(&id);
        self.tell(&done(id));
        answer
    }

    pub(crate) fn answer(&self, id: &str, answer: A) {
        if let Some(waiting) = self.waiting.lock().expect("verrou").remove(id) {
            // La question a pu expirer entre-temps.
            let _ = waiting.send(answer);
        }
    }
}

/// Message aux fenêtres.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum GitAsk {
    /// git ou SSH attend une réponse.
    Ask { id: String, question: Question },
    /// La question `id` a sa réponse, ou n'en attend plus.
    Done { id: String },
}

/// Temps laissé pour répondre à git ; ensuite, l'opération est annulée.
const PATIENCE: Duration = Duration::from_secs(300);

#[derive(Default)]
pub(crate) struct GitAsks(Arc<Asks<GitAsk, Option<Answer>>>);

/// Exécute `work` ; ce que git y demande est posé à l'utilisateur.
pub(crate) fn with_questions<T>(app: &App, work: impl FnOnce() -> T) -> T {
    let asks = app.state::<GitAsks>().0.clone();
    let ask: Asker = Arc::new(move |question, wanted| {
        let question = question.clone();
        asks.ask(
            |id| GitAsk::Ask { id, question },
            |id| GitAsk::Done { id },
            PATIENCE,
            wanted,
        )
        .flatten()
        .flatten()
    });
    interactive(ask, work)
}

/// Abonne la fenêtre aux questions de git et de SSH.
#[command]
pub(crate) fn git_ask_watch(asks: State<'_, GitAsks>, on_event: Channel<GitAsk>) {
    asks.0.watch(on_event);
}

/// Réponse à la question `id` ; `null` annule l'opération. `keep` charge la clé dans
/// l'agent SSH.
#[command]
pub(crate) fn git_ask_answer(
    asks: State<'_, GitAsks>,
    id: String,
    answer: Option<String>,
    keep: bool,
) {
    asks.0.answer(&id, answer.map(|text| Answer { text, keep }));
}
