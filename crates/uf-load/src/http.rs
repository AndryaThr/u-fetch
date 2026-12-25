//! Utilisateurs virtuels HTTP : un `Multi` libcurl par thread. Une poignée garde
//! ses réglages d'un envoi à l'autre tant que la requête ne change pas.

use std::sync::Arc;
use std::time::Duration;

use curl::MultiError;
use curl::easy::{Easy2, Handler, ReadError, WriteError};
use curl::multi::{Easy2Handle, Multi};
use uf_exec::http::{Attached, attach, error_of};
use uf_exec::{Header, RequestBody, ResolvedRequest, ResponseMeta, Timings};
use uf_model::CoreError;

use crate::campaign::{Campaign, Turn, Worker};
use crate::report::{LoadBatch, LoadReport};

/// Attente maximale sans rien à faire : borne le retard d'un départ ou d'un arrêt.
const IDLE: Duration = Duration::from_millis(10);
/// La même en arrivée ouverte, où un départ peut être dû à tout moment.
const TICK: Duration = Duration::from_millis(1);
/// Body gardé en mémoire pour un test, au plus.
const MAX_CHECKED: usize = 16 * 1024 * 1024;

/// Examen d'une réponse complète : `Some(échec)` si un test ne passe pas.
pub type Check<'a> = Box<dyn FnOnce(&ResponseMeta, &[u8]) -> Option<String> + 'a>;

/// Une requête prête à partir.
pub struct Shot<'a> {
    /// Le même `Arc` d'un envoi à l'autre évite de régler la poignée à nouveau.
    pub request: Arc<ResolvedRequest>,
    /// Tests de la réponse ; sans eux, un statut 400 ou plus est un échec.
    pub check: Option<Check<'a>>,
}

impl std::fmt::Debug for Shot<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shot")
            .field("request", &self.request)
            .field("checked", &self.check.is_some())
            .finish()
    }
}

/// Requêtes d'un passage du scénario, appelées depuis les threads d'envoi.
pub trait Scenario: Sync {
    /// Requête `step` du passage `iteration` (compté depuis 0) de l'utilisateur
    /// virtuel `vu` ; `None` : un script demande de ne pas l'envoyer.
    fn shot(&self, step: usize, vu: u32, iteration: u64) -> Result<Option<Shot<'_>>, CoreError>;
}

/// Requêtes fixes, envoyées telles quelles.
impl Scenario for Vec<Arc<ResolvedRequest>> {
    fn shot(&self, step: usize, _vu: u32, _iteration: u64) -> Result<Option<Shot<'_>>, CoreError> {
        Ok(self.get(step).map(|request| Shot {
            request: request.clone(),
            check: None,
        }))
    }
}

/// Réponse en cours. Le body n'est gardé que pour un test.
#[derive(Default)]
struct Receiver {
    bytes: u64,
    keep: bool,
    body: Vec<u8>,
    /// Dernière ligne de statut et en-têtes, redirections oubliées.
    status_line: String,
    headers: Vec<Header>,
    attached: Attached,
}

impl Receiver {
    fn clear(&mut self, keep: bool) {
        self.bytes = 0;
        self.keep = keep;
        self.body.clear();
        self.status_line.clear();
        self.headers.clear();
    }
}

impl Handler for Receiver {
    fn write(&mut self, data: &[u8]) -> Result<usize, WriteError> {
        self.bytes += data.len() as u64;
        if self.keep && self.body.len() <= MAX_CHECKED {
            self.body.extend_from_slice(data);
        }
        Ok(data.len())
    }

    fn read(&mut self, data: &mut [u8]) -> Result<usize, ReadError> {
        self.attached.read(data)
    }

    fn header(&mut self, data: &[u8]) -> bool {
        if self.keep {
            let line = String::from_utf8_lossy(data);
            let line = line.trim_end();
            if line.starts_with("HTTP/") {
                self.headers.clear();
                self.status_line = line.to_owned();
            } else if let Some((name, value)) = line.split_once(':') {
                self.headers.push(Header::new(name, value.trim()));
            }
        }
        true
    }
}

/// Utilisateur virtuel, au repos ou en train d'attendre une réponse.
struct Vu<'a> {
    number: u32,
    iteration: u64,
    step: usize,
    /// Poignée au repos.
    easy: Option<Easy2<Receiver>>,
    /// Requête pour laquelle la poignée est réglée.
    configured: Option<Arc<ResolvedRequest>>,
    flying: Option<Easy2Handle<Receiver>>,
    check: Option<Check<'a>>,
}

fn multi_error(error: MultiError) -> CoreError {
    CoreError::new("http-failed").arg("message", error.to_string())
}

/// Règle la poignée pour `request`, si elle ne l'est pas déjà.
fn configure(
    easy: &mut Easy2<Receiver>,
    configured: &mut Option<Arc<ResolvedRequest>>,
    request: Arc<ResolvedRequest>,
) -> Result<(), CoreError> {
    if configured
        .as_ref()
        .is_some_and(|known| Arc::ptr_eq(known, &request))
    {
        return Ok(());
    }
    *configured = None;
    easy.reset();
    easy.get_mut().attached = Attached::default();
    let attached = attach(easy, &request)?;
    easy.get_mut().attached = attached;
    // Un fichier se relit depuis le début : la poignée est à régler à chaque fois.
    if !matches!(request.body, RequestBody::File(_)) {
        *configured = Some(request);
    }
    Ok(())
}

impl<'a> Vu<'a> {
    fn new(number: u32) -> Self {
        Self {
            number,
            iteration: 0,
            step: 0,
            easy: Some(Easy2::new(Receiver::default())),
            configured: None,
            flying: None,
            check: None,
        }
    }

    /// Fait partir la première requête à envoyer depuis `self.step`. Une requête
    /// impossible à préparer compte comme un échec. Faux : le passage est fini.
    fn launch(
        &mut self,
        token: usize,
        steps: usize,
        scenario: &'a dyn Scenario,
        multi: &Multi,
        worker: &mut Worker<'_>,
    ) -> Result<bool, CoreError> {
        while self.step < steps {
            let Some(mut easy) = self.easy.take() else {
                return Ok(true);
            };
            let ready = scenario
                .shot(self.step, self.number, self.iteration)
                .and_then(|shot| match shot {
                    Some(shot) => {
                        configure(&mut easy, &mut self.configured, shot.request)?;
                        Ok(Some(shot.check))
                    }
                    None => Ok(None),
                });
            match ready {
                Ok(Some(check)) => {
                    easy.get_mut().clear(check.is_some());
                    self.check = check;
                    let mut handle = multi.add2(easy).map_err(multi_error)?;
                    handle.set_token(token).map_err(|e| error_of(&e))?;
                    self.flying = Some(handle);
                    return Ok(true);
                }
                Ok(None) => {}
                Err(error) => worker.record(self.step, None, None, 0, Some(error.code)),
            }
            self.easy = Some(easy);
            self.step += 1;
        }
        Ok(false)
    }

    /// Mesure la requête finie et rend la poignée au repos.
    fn land(
        &mut self,
        result: Result<(), curl::Error>,
        multi: &Multi,
        worker: &mut Worker<'_>,
    ) -> Result<(), CoreError> {
        let Some(handle) = self.flying.take() else {
            return Ok(());
        };
        let mut easy = multi.remove2(handle).map_err(multi_error)?;
        let bytes = easy.get_ref().bytes;
        let check = self.check.take();
        match result {
            Ok(()) => {
                // Le chronomètre de libcurl : sans l'attente de notre boucle.
                let latency = easy.total_time().map_err(|e| error_of(&e))?;
                let status = easy.response_code().map_err(|e| error_of(&e))? as u16;
                let failure = match check {
                    Some(check) => examine(&mut easy, status, latency, check),
                    None => (status >= 400).then(|| status.to_string()),
                };
                worker.record(self.step, Some(status), Some(latency), bytes, failure);
            }
            Err(error) => {
                worker.record(self.step, None, None, bytes, Some(error_of(&error).code));
            }
        }
        self.easy = Some(easy);
        Ok(())
    }
}

/// Passe les tests de la requête sur la réponse complète.
fn examine(
    easy: &mut Easy2<Receiver>,
    status: u16,
    latency: Duration,
    check: Check<'_>,
) -> Option<String> {
    let url = easy.effective_url().ok().flatten().unwrap_or_default();
    let url = url.to_owned();
    let redirects = easy.redirect_count().unwrap_or_default();
    let total = latency.as_secs_f64() * 1_000.0;
    let receiver = easy.get_mut();
    if receiver.body.len() > MAX_CHECKED {
        return Some("load-response-too-large".into());
    }
    let mut line = receiver.status_line.splitn(3, ' ');
    let version = line.next().unwrap_or_default().to_owned();
    let reason = line.nth(1).unwrap_or_default().to_owned();
    let headers = std::mem::take(&mut receiver.headers);
    let set_cookies = headers
        .iter()
        .filter(|header| header.name.eq_ignore_ascii_case("set-cookie"))
        .cloned()
        .collect();
    let meta = ResponseMeta {
        status,
        reason,
        version,
        headers,
        size: receiver.body.len() as f64,
        timings: Timings {
            total,
            ..Timings::default()
        },
        remote_ip: None,
        url,
        redirects,
        on_disk: false,
        compressed_size: None,
        set_cookies,
        tls_unverified: false,
        llm: None,
    };
    check(&meta, &receiver.body)
}

/// Boucle d'un thread : `index` parmi `threads`, un utilisateur virtuel sur
/// `threads` lui revient.
fn fly(
    index: usize,
    threads: usize,
    campaign: &Campaign<'_>,
    scenario: &dyn Scenario,
    worker: &mut Worker<'_>,
) -> Result<(), CoreError> {
    let steps = campaign.names.len();
    let mut multi = Multi::new();
    let mut vus: Vec<Vu<'_>> = (0..campaign.plan.peak())
        .skip(index)
        .step_by(threads)
        .map(Vu::new)
        .collect();
    multi
        .set_max_connects(vus.len().max(1))
        .map_err(multi_error)?;
    // Pile des utilisateurs au repos ; les premiers en haut, repris d'abord.
    let mut idle: Vec<usize> = (0..vus.len()).rev().collect();
    let mut flying = 0;
    let mut landed: Vec<(usize, Result<(), curl::Error>)> = Vec::new();
    let mut resting: Vec<usize> = Vec::new();
    let mut over = false;
    loop {
        if worker.stopped() {
            // Les requêtes coupées par un arrêt demandé ne comptent pas.
            return Ok(());
        }
        while !over && let Some(slot) = idle.pop() {
            if !worker.wanted(vus[slot].number) {
                resting.push(slot);
                continue;
            }
            match worker.begin() {
                Turn::Go(iteration) => {
                    let vu = &mut vus[slot];
                    (vu.iteration, vu.step) = (iteration, 0);
                    if vu.launch(slot, steps, scenario, &multi, worker)? {
                        flying += 1;
                    } else {
                        // Rien n'est parti : ce passage est déjà fini.
                        worker.end(true);
                        resting.push(slot);
                    }
                }
                Turn::Wait => {
                    idle.push(slot);
                    break;
                }
                Turn::Over => {
                    idle.push(slot);
                    over = true;
                }
            }
        }
        idle.extend(resting.drain(..).rev());
        if idle.is_empty() {
            worker.drop_late();
        }
        if over && flying == 0 {
            return Ok(());
        }
        if worker.expired() {
            for vu in &mut vus {
                if vu.flying.take().is_some() {
                    worker.record(vu.step, None, None, 0, Some("load-aborted".into()));
                    worker.end(false);
                }
            }
            return Ok(());
        }
        multi.perform().map_err(multi_error)?;
        multi.messages(|message| {
            if let (Ok(token), Some(result)) = (message.token(), message.result()) {
                landed.push((token, result));
            }
        });
        let quiet = landed.is_empty();
        for (slot, result) in landed.drain(..) {
            let vu = &mut vus[slot];
            vu.land(result, &multi, worker)?;
            vu.step += 1;
            let finished = vu.step >= steps;
            if !finished && !worker.over() && vu.launch(slot, steps, scenario, &multi, worker)? {
                continue;
            }
            flying -= 1;
            worker.end(vu.step >= steps);
            idle.push(slot);
        }
        worker.flush();
        if quiet {
            let wait = if campaign.plan.is_open() { TICK } else { IDLE };
            if flying == 0 {
                std::thread::sleep(wait);
            } else {
                multi.poll(&mut [], wait).map_err(multi_error)?;
            }
        }
    }
}

/// Mène une campagne HTTP.
pub fn run(
    campaign: &Campaign<'_>,
    scenario: &dyn Scenario,
    on_batch: &mut dyn FnMut(&LoadBatch),
) -> Result<LoadReport, CoreError> {
    let threads = campaign.plan.threads();
    campaign.run(
        threads,
        |index, worker| fly(index, threads, campaign, scenario, worker),
        on_batch,
    )
}
