//! Sessions temps réel sans interface : étapes d'automatisation, Collection
//! Runner et ligne de commande (plan 41).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use uf_exec::realtime::{Event, SessionState};
use uf_model::CoreError;
use uf_model::automation::{RealtimeAction, RealtimeExpect};
use uf_store::file::Item;

use crate::history::HistoryPolicy;
use crate::realtime::{
    Draft, Live, LiveUpdate, exchange, is_message, json_path, name_matches, open, outcome,
};
use crate::request::render_text;
use crate::runner::{Checks, Pipeline, SendContext, validations};
use crate::scripts::ScriptReport;
use crate::send::Exchange;
use crate::variables::LoadedVariables;

const OPENING: Duration = Duration::from_secs(60);
const EXPECT: Duration = Duration::from_secs(5);
const WAIT: Duration = Duration::from_secs(30);
/// Silence après lequel une session sans condition de fin est terminée.
const QUIET: Duration = Duration::from_secs(1);

/// Fin d'une session lancée seule.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Until {
    pub duration: Option<Duration>,
    /// Nombre de messages reçus.
    pub messages: Option<usize>,
}

/// Session terminée, vue comme une réponse.
#[derive(Debug)]
pub struct Played {
    pub exchange: Exchange,
    pub duration_ms: f64,
    pub error: Option<CoreError>,
    /// Valeurs à masquer ; aucune si l'historique garde les secrets.
    pub secrets: Vec<String>,
}

/// Connexion tenue par une exécution, et ce qu'elle en a déjà lu.
pub(crate) struct Conversation {
    live: Arc<Live>,
    path: String,
    /// Dernier message lu par une action.
    cursor: u32,
    /// Premier message de l'étape en cours.
    start: u32,
    reports: Arc<Mutex<Vec<ScriptReport>>>,
    /// Comment la session se termine d'elle-même.
    ending: Ending,
}

/// Fin attendue d'une session sans condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// Personne ne la ferme : un silence suffit.
    Quiet,
    /// Le serveur la ferme : elle est lue jusque-là, dans la limite commune.
    Stream,
    /// Une seule réponse, attendue comme celle d'une requête HTTP.
    Reply,
    /// Appels enregistrés d'un serveur MCP, joués l'un après l'autre.
    Calls,
}

impl Ending {
    fn of(item: &Item, protocol: Option<&str>) -> Self {
        match (item, protocol) {
            (Item::Sse(_), _) | (Item::Grpc(_), Some("server")) => Ending::Stream,
            (Item::Grpc(_), Some("unary")) => Ending::Reply,
            // Sans messages enregistrés, l'envoi reste ouvert.
            (Item::Grpc(r), _) if r.messages.is_empty() => Ending::Quiet,
            (Item::Grpc(_), Some("client")) => Ending::Reply,
            (Item::Grpc(_), _) => Ending::Stream,
            (Item::Mcp(_), _) => Ending::Calls,
            _ => Ending::Quiet,
        }
    }
}

impl Conversation {
    pub(crate) fn open(
        pipeline: &Pipeline<'_>,
        path: &str,
        item: &Item,
        context: &SendContext<'_>,
        policy: HistoryPolicy,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, CoreError> {
        let reports: Arc<Mutex<Vec<ScriptReport>>> = Arc::default();
        let sink = reports.clone();
        let live = open(
            pipeline,
            path,
            item,
            context,
            policy,
            Arc::new(move |update| {
                if let LiveUpdate::Script { report } = update {
                    let mut reports = sink.lock().unwrap_or_else(PoisonError::into_inner);
                    reports.push(report);
                }
            }),
        )?;
        if let Err(error) = live.session().wait_open(OPENING, cancelled) {
            live.finish();
            return Err(error);
        }
        let protocol = live.session().handshake().and_then(|h| h.protocol);
        Ok(Self {
            ending: Ending::of(item, protocol.as_deref()),
            live,
            path: path.to_owned(),
            cursor: 0,
            start: 0,
            reports,
        })
    }

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn secrets(&self) -> &[String] {
        self.live.secrets()
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.live.session().state().is_over()
    }

    /// Erreur qui a coupé la session, s'il y en a une.
    pub(crate) fn lost(&self) -> Option<CoreError> {
        let session = self.live.session();
        (session.state() == SessionState::Failed)
            .then(|| session.error())
            .flatten()
    }

    pub(crate) fn finish(&self) {
        self.live.finish();
    }

    /// Bilans de scripts arrivés depuis le dernier appel.
    pub(crate) fn reports(&self) -> Vec<ScriptReport> {
        std::mem::take(&mut *self.reports.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Messages de l'étape, comme une réponse dont le corps est un tableau JSON.
    pub(crate) fn exchange(&self) -> Exchange {
        let events = self.live.session().events_after(self.start);
        exchange(
            self.live.session(),
            match self.ending {
                Ending::Calls => replies(&events),
                _ => outcome(self.live.session(), &events),
            }
            .to_string()
            .into_bytes(),
        )
    }

    /// Exécute les actions d'une étape. Les messages arrivés entre deux étapes
    /// comptent pour la suivante.
    pub(crate) fn act(
        &mut self,
        pipeline: &Pipeline<'_>,
        context: &SendContext<'_>,
        actions: &[RealtimeAction],
        deadline: Option<Instant>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), CoreError> {
        self.start = self.cursor;
        let loaded = pipeline.variables(&self.path, context)?;
        let session = self.live.session().clone();
        let bounded = |wanted: Duration| {
            deadline.map_or(wanted, |at| {
                wanted.min(at.saturating_duration_since(Instant::now()))
            })
        };
        let mut sent = 0;
        for action in actions {
            if cancelled() {
                return Err(CoreError::new("request-cancelled"));
            }
            if let Some(name) = &action.message {
                let draft = self.live.named(&render_text(&loaded, name)?)?;
                sent = self.live.send_with(&loaded, &draft)?;
            } else if let Some(message) = &action.send {
                sent = self
                    .live
                    .send_with(&loaded, &Draft::Message(message.clone()))?;
            } else if let Some(emit) = &action.emit {
                sent = self.live.send_with(&loaded, &Draft::Emit(emit.clone()))?;
            } else if let Some(publish) = &action.publish {
                sent = self
                    .live
                    .send_with(&loaded, &Draft::Publish(publish.clone()))?;
            } else if let Some(call) = &action.call {
                sent = self.live.send_with(&loaded, &Draft::Call(call.clone()))?;
                // L'étape rend la réponse : elle est toujours attendue.
                let answer = self.live.wait_reply(sent, bounded(WAIT), cancelled)?;
                self.cursor = self.cursor.max(answer.seq);
            } else if let Some(expect) = &action.expect {
                let limit = bounded(expect.timeout_ms.map_or(EXPECT, Duration::from_millis));
                let wanted = Wanted::new(&loaded, expect)?;
                let found = if expect.reply {
                    let event = self.live.wait_reply(sent, limit, cancelled)?;
                    if !wanted.accepts(&event) {
                        return Err(CoreError::new("realtime-reply-unexpected"));
                    }
                    event
                } else {
                    session.wait_for(self.cursor, limit, cancelled, |event| {
                        (is_message(event) || event.kind == "status") && wanted.accepts(event)
                    })?
                };
                self.cursor = self.cursor.max(found.seq);
            } else if let Some(wait) = &action.wait {
                if let Some(ms) = wait.ms {
                    let end = Instant::now() + bounded(Duration::from_millis(ms));
                    while Instant::now() < end && !cancelled() {
                        let left = end.saturating_duration_since(Instant::now());
                        std::thread::sleep(left.min(Duration::from_millis(20)));
                    }
                }
                let end =
                    Instant::now() + bounded(wait.timeout_ms.map_or(WAIT, Duration::from_millis));
                for _ in 0..wait.messages.unwrap_or(0) {
                    let left = end.saturating_duration_since(Instant::now());
                    let event = session.wait_for(self.cursor, left, cancelled, is_message)?;
                    self.cursor = event.seq;
                }
            } else if action.end == Some(true) {
                sent = self.live.send_with(&loaded, &Draft::End)?;
            } else if let Some(close) = &action.close {
                let reason = render_text(&loaded, close.reason.as_deref().unwrap_or_default())?;
                session.close(close.code.unwrap_or(1000), &reason);
                self.finish();
            }
        }
        Ok(())
    }
}

impl Conversation {
    /// Laisse vivre la session jusqu'à `until`. Sans condition : un flux est lu
    /// jusqu'à sa fin, une autre session jusqu'à une seconde de silence ; trente
    /// secondes au plus, sauf pour une réponse unique.
    pub(crate) fn settle(&self, until: &Until, cancelled: &dyn Fn() -> bool) {
        if self.ending == Ending::Calls {
            let deadline = until.duration.map(|limit| Instant::now() + limit);
            return self.live.play_calls(deadline, cancelled);
        }
        let session = self.live.session();
        let cap = until.duration.unwrap_or(match self.ending {
            Ending::Reply => Duration::MAX,
            _ => WAIT,
        });
        let quiet = until.duration.is_none() && self.ending == Ending::Quiet;
        let opened = Instant::now();
        let (mut last, mut changed) = (0, Instant::now());
        while !session.state().is_over() && !cancelled() && opened.elapsed() < cap {
            let seq = session.last_seq();
            if seq != last {
                (last, changed) = (seq, Instant::now());
            }
            if let Some(count) = until.messages {
                let events = session.events_after(self.start);
                if events.iter().filter(|event| is_message(event)).count() >= count {
                    break;
                }
            } else if quiet && !self.live.is_busy() && changed.elapsed() >= QUIET {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Résultats des appels d'un serveur MCP : celui de l'appel s'il est seul, sinon leur
/// liste. Une erreur JSON-RPC reste sous sa clé `error`.
fn replies(events: &[Event]) -> Value {
    let mut all: Vec<Value> = events
        .iter()
        .filter(|event| {
            event.reply_to.is_some()
                && matches!(
                    event.name.as_deref(),
                    Some("tools/call" | "resources/read" | "prompts/get")
                )
        })
        .map(|event| match serde_json::from_str::<Value>(&event.text) {
            Ok(mut answer) if answer.get("result").is_some() => answer["result"].take(),
            Ok(answer) => json!({ "error": answer["error"] }),
            Err(_) => json!({ "error": { "message": event.text } }),
        })
        .collect();
    if all.len() == 1 {
        all.remove(0)
    } else {
        Value::Array(all)
    }
}

/// Conditions d'un `expect`, variables rendues.
struct Wanted {
    event: Option<String>,
    path: Option<String>,
    equals: Option<String>,
    contains: Option<String>,
    pattern: Option<regex::Regex>,
}

impl Wanted {
    fn new(loaded: &LoadedVariables, expect: &RealtimeExpect) -> Result<Self, CoreError> {
        let text = |value: &Option<String>| {
            value
                .as_ref()
                .map(|text| render_text(loaded, text))
                .transpose()
        };
        Ok(Self {
            event: text(&expect.event)?,
            path: expect.path.clone(),
            equals: text(&expect.equals)?,
            contains: text(&expect.contains)?,
            pattern: text(&expect.pattern)?
                .map(|pattern| {
                    regex::Regex::new(&pattern).map_err(|_| {
                        CoreError::new("automation-regex-invalid").arg("pattern", pattern.as_str())
                    })
                })
                .transpose()?,
        })
    }

    fn accepts(&self, event: &Event) -> bool {
        if self.event.as_ref().is_some_and(|wanted| {
            !event
                .name
                .as_deref()
                .is_some_and(|name| name_matches(wanted, name))
        }) {
            return false;
        }
        let value = match &self.path {
            None => event.text.clone(),
            Some(path) => match json_path(path, &event.text) {
                // Un texte JSON se compare sans ses guillemets.
                Some(found) => serde_json::from_str::<String>(&found).unwrap_or(found),
                None => return false,
            },
        };
        self.equals.as_ref().is_none_or(|wanted| *wanted == value)
            && self
                .contains
                .as_ref()
                .is_none_or(|part| value.contains(part))
            && self.pattern.as_ref().is_none_or(|p| p.is_match(&value))
    }
}

/// Ouvre une session, joue ses messages d'ouverture et ses scripts, puis la ferme
/// selon `until` ([`Conversation::settle`]).
#[expect(
    clippy::too_many_arguments,
    reason = "un appel, même liste que l'envoi HTTP"
)]
pub fn play(
    pipeline: &Pipeline<'_>,
    path: &str,
    item: &Item,
    context: &SendContext<'_>,
    policy: HistoryPolicy,
    until: &Until,
    cancelled: &dyn Fn() -> bool,
    report: &mut dyn FnMut(ScriptReport),
) -> Result<Played, CoreError> {
    let begun = Instant::now();
    let talk = Conversation::open(pipeline, path, item, context, policy, cancelled)?;
    talk.settle(until, cancelled);
    let lost = talk.lost();
    talk.finish();
    let exchange = talk.exchange();
    for bilan in talk.reports() {
        report(bilan);
    }
    let checks = Checks {
        snapshot_path: Some(path.to_owned()),
        update_snapshots: pipeline.overrides.update_snapshots,
        ..Checks::default()
    };
    let tests = validations(
        pipeline.tree.root(),
        &checks,
        &exchange.meta,
        &exchange.body,
    );
    if !tests.is_empty() {
        report(ScriptReport {
            tests,
            ..ScriptReport::default()
        });
    }
    Ok(Played {
        exchange,
        duration_ms: begun.elapsed().as_secs_f64() * 1000.0,
        error: lost,
        secrets: talk.secrets().to_vec(),
    })
}
