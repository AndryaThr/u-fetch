//! Charge temps réel (plan 41) : N connexions tenues en même temps, chacune par
//! son thread. En WebSocket, un échange est un message et son accusé ; en SSE,
//! c'est l'ouverture du flux jusqu'à son premier événement.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use uf_exec::realtime::{Direction, Event, OutMessage, Session, SessionState};
use uf_model::CoreError;

use crate::campaign::{Campaign, Turn, Worker};
use crate::report::{LoadBatch, LoadReport, RealtimeReport};

/// Marque de `realtime.message` remplacée par un identifiant unique.
pub const LOAD_ID: &str = "{{loadId}}";
/// Attente de l'ouverture d'une connexion.
const OPENING: Duration = Duration::from_secs(10);
/// Pause après une connexion refusée.
const RETRY: Duration = Duration::from_millis(500);
/// Attente maximale sans rien à faire.
const IDLE: Duration = Duration::from_millis(5);
/// Lecture d'un flux : les événements arrivent par paquets.
const LISTEN: Duration = Duration::from_millis(50);

/// Ce que fait chaque connexion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exchange {
    /// Lire les événements d'un flux.
    Listen,
    /// Envoyer un message et attendre son accusé.
    Ask { ack_timeout: Duration },
}

/// Connexion ouverte par le scénario.
#[derive(Debug)]
pub struct Connection {
    pub session: Arc<Session>,
    /// Message à envoyer, variables rendues ; [`LOAD_ID`] y est encore.
    pub message: String,
}

/// Ouvre la connexion d'un utilisateur virtuel, sans attendre qu'elle soit établie.
pub type Open<'a> = &'a (dyn Fn(u32) -> Result<Connection, CoreError> + Sync);

/// Compteurs des connexions, tous threads confondus.
#[derive(Debug, Default)]
struct Counters {
    connections: AtomicU64,
    refused: AtomicU64,
    disconnections: AtomicU64,
    sent: AtomicU64,
    received: AtomicU64,
}

fn add(counter: &AtomicU64, count: u64) {
    counter.fetch_add(count, Ordering::Relaxed);
}

fn is_message(event: &Event) -> bool {
    event.direction == Direction::Received
        && matches!(event.kind.as_str(), "text" | "binary" | "event")
}

/// Connexion d'un utilisateur virtuel ; se ferme avec lui.
struct Link<'a> {
    connection: Connection,
    counters: &'a Counters,
    /// Dernier événement compté.
    cursor: u32,
    opened: Instant,
}

impl Drop for Link<'_> {
    fn drop(&mut self) {
        self.connection.session.close(1000, "");
    }
}

impl Link<'_> {
    /// Compte les messages arrivés depuis la dernière fois ; rend leur nombre.
    fn count(&mut self) -> (u64, u64) {
        let events = self.connection.session.events_after(self.cursor);
        if let Some(last) = events.last() {
            self.cursor = last.seq;
        }
        let messages = events.iter().filter(|event| is_message(event));
        let (count, bytes) = messages.fold((0, 0), |(count, bytes), event| {
            (count + 1, bytes + u64::from(event.size))
        });
        add(&self.counters.received, count);
        (count, bytes)
    }
}

/// Un utilisateur virtuel, du début à la fin de la campagne.
fn converse(
    vu: u32,
    open: Open<'_>,
    exchange: &Exchange,
    counters: &Counters,
    worker: &mut Worker<'_>,
) -> Result<(), CoreError> {
    let mut link: Option<Link<'_>> = None;
    loop {
        worker.flush();
        if worker.stopped() || worker.over() {
            return Ok(());
        }
        if !worker.wanted(vu) {
            link = None;
            std::thread::sleep(IDLE);
            continue;
        }
        if let Some(lost) = &link
            && lost.connection.session.state().is_over()
        {
            // Un flux que le serveur termine de lui-même n'est pas une coupure.
            let clean = *exchange == Exchange::Listen
                && lost.connection.session.state() == SessionState::Closed;
            if !clean {
                add(&counters.disconnections, 1);
                worker.record(0, None, None, 0, Some("load-disconnected".into()));
            }
            link = None;
        }
        // Une connexion de flux est un passage ; ailleurs, chaque message en est un.
        if link.is_some() && *exchange == Exchange::Listen {
            if let Some(link) = &mut link {
                listen(link, worker);
            }
            continue;
        }
        if link.is_none() {
            let turn = match exchange {
                Exchange::Listen => worker.begin(),
                Exchange::Ask { .. } => Turn::Go(0),
            };
            match turn {
                Turn::Over => return Ok(()),
                Turn::Wait => {
                    std::thread::sleep(IDLE);
                    continue;
                }
                Turn::Go(_) => {}
            }
            link = connect(vu, open, exchange, counters, worker)?;
            if *exchange == Exchange::Listen {
                worker.end(link.is_some());
            }
            if link.is_none() && !worker.stopped() {
                std::thread::sleep(RETRY.min(worker.left()));
            }
            continue;
        }
        let Exchange::Ask { ack_timeout } = exchange else {
            continue;
        };
        match worker.begin() {
            Turn::Over => return Ok(()),
            Turn::Wait => std::thread::sleep(IDLE),
            Turn::Go(number) => {
                if let Some(link) = &mut link {
                    let done = ask(link, number, *ack_timeout, worker);
                    worker.end(done);
                }
            }
        }
    }
}

/// Établit la connexion ; `None` : refusée, et comptée comme telle.
fn connect<'a>(
    vu: u32,
    open: Open<'_>,
    exchange: &Exchange,
    counters: &'a Counters,
    worker: &mut Worker<'_>,
) -> Result<Option<Link<'a>>, CoreError> {
    let opened = Instant::now();
    let mut link = Link {
        connection: open(vu)?,
        counters,
        cursor: 0,
        opened,
    };
    let limit = OPENING.min(worker.left());
    let session = link.connection.session.clone();
    let ready = session.wait_open(limit, &|| worker.stopped());
    let ready = match (ready, exchange) {
        (Ok(()), Exchange::Listen) => session
            .wait_for(0, limit, &|| worker.stopped(), is_message)
            .map(|_| Some(link.opened.elapsed())),
        (ready, _) => ready.map(|()| None),
    };
    match ready {
        Ok(first) => {
            add(&counters.connections, 1);
            if first.is_some() {
                let (_, bytes) = link.count();
                worker.record(0, None, first, bytes, None);
            }
            Ok(Some(link))
        }
        // Coupée par la fin de la campagne : ni refus, ni échec.
        Err(_) if worker.stopped() || worker.over() => Ok(None),
        Err(error) => {
            add(&counters.refused, 1);
            worker.record(0, None, None, 0, Some(error.code));
            Ok(None)
        }
    }
}

/// Lit le flux pendant un court instant.
fn listen(link: &mut Link<'_>, worker: &Worker<'_>) {
    let session = link.connection.session.clone();
    let limit = LISTEN.min(worker.left());
    let _ = session.wait_for(link.cursor, limit, &|| worker.stopped(), |_| true);
    link.count();
    if limit == LISTEN {
        // Laisse un paquet se former plutôt que de se réveiller à chaque événement.
        std::thread::sleep(IDLE);
    }
}

/// Un message et son accusé. Faux : la campagne s'est arrêtée avant la réponse.
fn ask(link: &mut Link<'_>, number: u64, ack_timeout: Duration, worker: &mut Worker<'_>) -> bool {
    let session = link.connection.session.clone();
    let tagged = link.connection.message.contains(LOAD_ID);
    let id = format!("uf-{number}");
    let text = link.connection.message.replace(LOAD_ID, &id);
    let after = session.last_seq();
    let sent = Instant::now();
    let answer = session.send(OutMessage::Text(text)).and_then(|_| {
        add(&link.counters.sent, 1);
        session.wait_for(after, ack_timeout, &|| worker.stopped(), |event| {
            is_message(event) && (!tagged || holds(&event.text, &id))
        })
    });
    let latency = sent.elapsed();
    let (_, bytes) = link.count();
    match answer {
        Ok(_) => worker.record(0, None, Some(latency), bytes, None),
        Err(_) if worker.stopped() => return false,
        // La coupure est comptée une seule fois, au tour suivant.
        Err(_) if session.state().is_over() => {}
        Err(error) => worker.record(0, None, None, bytes, Some(error.code)),
    }
    true
}

/// Vrai si `text` contient l'identifiant entier : `uf-1` n'est pas dans `uf-12`.
fn holds(text: &str, id: &str) -> bool {
    text.match_indices(id)
        .any(|(at, _)| !text[at + id.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// Mène une campagne temps réel : un thread par connexion.
pub fn run(
    campaign: &Campaign<'_>,
    exchange: &Exchange,
    open: Open<'_>,
    on_batch: &mut dyn FnMut(&LoadBatch),
) -> Result<LoadReport, CoreError> {
    let counters = Counters::default();
    let report = campaign.run(
        campaign.plan.peak() as usize,
        |index, worker| converse(index as u32, open, exchange, &counters, worker),
        on_batch,
    )?;
    let count = |counter: &AtomicU64| counter.load(Ordering::Relaxed) as f64;
    let connections = count(&counters.connections);
    let disconnections = count(&counters.disconnections);
    let received = count(&counters.received);
    let seconds = (report.duration / 1_000.0).max(1e-6);
    Ok(report.with_realtime(RealtimeReport {
        connections,
        refused: count(&counters.refused),
        disconnections,
        disconnection_rate: if connections > 0.0 {
            disconnections / connections
        } else {
            0.0
        },
        sent: count(&counters.sent),
        received,
        message_rate: received / seconds,
    }))
}

#[cfg(test)]
mod tests {
    use super::holds;

    #[test]
    fn an_identifier_is_matched_whole() {
        assert!(holds("{\"id\":\"uf-1\"}", "uf-1"));
        assert!(holds("uf-12 uf-1", "uf-1"));
        assert!(!holds("{\"id\":\"uf-12\"}", "uf-1"));
    }
}
