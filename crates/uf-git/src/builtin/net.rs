//! Dépôts distants : `remote`, `fetch`, `pull`, `push`, `clone`.
//!
//! Dans le navigateur, le réseau est celui de la page : l'application donne un
//! [`Web`], et le protocole HTTP « smart » de git passe par lui.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use git2::build::RepoBuilder;
use git2::transport::{Service, SmartSubtransport, SmartSubtransportStream, Transport};
use git2::{
    AutotagOption, FetchOptions, FetchPrune, Oid, PushOptions, RemoteCallbacks, Repository,
};
use uf_model::CoreError;

use super::history::short_name;
use super::{Ctx, Done, Fail, error, fatal, unknown};
use crate::{Progress, failed};

/// Requête HTTP que git demande.
#[derive(Debug)]
pub struct HttpAsk {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    /// `None` : un GET.
    pub body: Option<Vec<u8>>,
}

#[derive(Debug)]
pub struct HttpAnswer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Réseau et jetons d'accès, fournis par l'application.
pub trait Web: Send + Sync {
    /// Envoie une requête et attend sa réponse entière. L'erreur est un texte à montrer.
    fn send(&self, ask: HttpAsk) -> Result<HttpAnswer, String>;

    /// Valeur de l'en-tête `Authorization` pour ce dépôt. `refused` : la précédente
    /// n'a pas suffi, il faut en demander une autre. `None` : l'utilisateur renonce.
    fn authorization(&self, url: &str, refused: bool) -> Option<String>;
}

static WEB: OnceLock<Arc<dyn Web>> = OnceLock::new();

/// Donne le réseau de la page à git ; seul le premier appel compte.
pub fn set_web(web: Arc<dyn Web>) {
    let _ = WEB.set(web);
}

/// Remplace le transport HTTP de libgit2, qui ouvrirait ses propres connexions.
#[allow(unsafe_code)]
pub(super) fn prepare() {
    for scheme in ["http", "https"] {
        // SAFETY: appelé une seule fois (`Once`), avant tout autre usage de libgit2 :
        // aucun transport n'est créé pendant l'enregistrement.
        let done = unsafe {
            git2::transport::register(scheme, |remote| {
                Transport::smart(remote, true, WebTransport)
            })
        };
        debug_assert!(done.is_ok(), "{done:?}");
    }
    // SAFETY: même garantie ; réglage global lu à l'ouverture d'un dépôt. Un navigateur
    // n'a qu'un utilisateur, et ses fichiers n'ont pas de propriétaire.
    #[cfg(target_os = "wasi")]
    let _ = unsafe { git2::opts::set_verify_owner_validation(false) };
}

struct WebTransport;

impl SmartSubtransport for WebTransport {
    fn action(
        &self,
        url: &str,
        service: Service,
    ) -> Result<Box<dyn SmartSubtransportStream>, git2::Error> {
        let url = url.trim_end_matches('/');
        let (path, name) = match service {
            Service::UploadPackLs => ("info/refs?service=git-upload-pack", None),
            Service::ReceivePackLs => ("info/refs?service=git-receive-pack", None),
            Service::UploadPack => ("git-upload-pack", Some("git-upload-pack")),
            Service::ReceivePack => ("git-receive-pack", Some("git-receive-pack")),
        };
        Ok(Box::new(Exchange {
            remote: url.to_owned(),
            url: format!("{url}/{path}"),
            service: name,
            request: Vec::new(),
            answer: None,
        }))
    }

    fn close(&self) -> Result<(), git2::Error> {
        Ok(())
    }
}

/// Une requête et sa réponse : git écrit tout, puis lit tout.
struct Exchange {
    remote: String,
    url: String,
    /// `None` : la liste des références, un GET.
    service: Option<&'static str>,
    request: Vec<u8>,
    answer: Option<std::io::Cursor<Vec<u8>>>,
}

impl Exchange {
    fn send(&self) -> Result<Vec<u8>, String> {
        let web = WEB.get().ok_or("no network")?;
        let mut refused = false;
        let mut given = web.authorization(&self.remote, false);
        loop {
            let mut headers = Vec::new();
            if let Some(name) = self.service {
                headers = vec![
                    ("Content-Type", format!("application/x-{name}-request")),
                    ("Accept", format!("application/x-{name}-result")),
                ];
            }
            if let Some(value) = &given {
                headers.push(("Authorization", value.clone()));
            }
            let answer = web.send(HttpAsk {
                url: self.url.clone(),
                headers,
                body: self.service.map(|_| self.request.clone()),
            })?;
            match answer.status {
                200 => return Ok(answer.body),
                401 | 403 if !refused || answer.status == 401 => {
                    refused = true;
                    given = web.authorization(&self.remote, true);
                    if given.is_none() {
                        return Err(format!("Authentication failed for '{}'", self.remote));
                    }
                }
                404 => return Err(format!("repository '{}' not found", self.remote)),
                status => return Err(format!("unexpected HTTP status {status}")),
            }
        }
    }
}

impl Read for Exchange {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.answer.is_none() {
            let body = self.send().map_err(std::io::Error::other)?;
            self.answer = Some(std::io::Cursor::new(body));
        }
        self.answer.as_mut().map_or(Ok(0), |body| body.read(buffer))
    }
}

impl Write for Exchange {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.request.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn remote_error(problem: git2::Error) -> Fail {
    if problem.message().contains("unsupported URL protocol") {
        fatal("ssh is not available in the browser: use an https URL, or the local agent")
    } else {
        problem.into()
    }
}

impl Ctx {
    pub(super) fn remote(&self, args: &[&str]) -> Done {
        let known = |name: &str| {
            self.repo.find_remote(name).map_err(|_| Fail {
                code: 2,
                text: format!("error: No such remote '{name}'"),
            })
        };
        match args {
            [] => {
                let names = self.repo.remotes()?;
                return Ok(names
                    .iter()
                    .flatten()
                    .flatten()
                    .map(|name| format!("{name}\n"))
                    .collect());
            }
            ["get-url", name] => return Ok(known(name)?.url()?.to_owned()),
            ["get-url", "--push", name] => {
                let remote = known(name)?;
                let push = remote.pushurl()?.map(str::to_owned);
                return match push {
                    Some(push) => Ok(push),
                    None => Ok(remote.url()?.to_owned()),
                };
            }
            ["add", name, url] => {
                if self.repo.find_remote(name).is_ok() {
                    return Err(Fail {
                        code: 3,
                        text: format!("error: remote {name} already exists."),
                    });
                }
                self.repo.remote(name, url)?;
            }
            ["set-url", "--push", name, url] => {
                known(name)?;
                self.repo.remote_set_pushurl(name, Some(url))?;
            }
            ["set-url", name, url] => {
                known(name)?;
                self.repo.remote_set_url(name, url)?;
            }
            ["remove", name] => {
                known(name)?;
                self.repo.remote_delete(name)?;
            }
            _ => return Err(unknown("remote", args)),
        }
        Ok(String::new())
    }

    /// Dépôt distant par défaut : celui de la branche courante, sinon le seul, sinon `origin`.
    fn default_remote(&self) -> Done {
        if let Ok(branch) = self.current_branch()
            && let Some(name) = self.setting(&format!("branch.{branch}.remote"))
        {
            return Ok(name);
        }
        let names = self.repo.remotes()?;
        let mut names = names.iter().flatten().flatten();
        Ok(match (names.next(), names.next()) {
            (Some(only), None) => only.to_owned(),
            _ => "origin".to_owned(),
        })
    }

    pub(super) fn fetch(&self, args: &[&str]) -> Done {
        let (mut all, mut prune, mut remote) = (false, false, None);
        for arg in args {
            match *arg {
                "--all" => all = true,
                "--prune" => prune = true,
                name if !name.starts_with('-') => remote = Some(name.to_owned()),
                _ => return Err(unknown("fetch", args)),
            }
        }
        if all {
            for name in self.repo.remotes()?.iter().flatten().flatten() {
                self.fetch_from(name, prune)?;
            }
            return Ok(String::new());
        }
        let remote = match remote {
            Some(remote) => remote,
            None => self.default_remote()?,
        };
        self.fetch_from(&remote, prune)?;
        Ok(String::new())
    }

    fn fetch_from(&self, name: &str, prune: bool) -> Done<()> {
        let mut remote = self
            .repo
            .find_remote(name)
            .map_err(|_| fatal(format!("'{name}' does not appear to be a git repository")))?;
        let mut options = FetchOptions::new();
        options.download_tags(AutotagOption::Auto);
        if prune {
            options.prune(FetchPrune::On);
        }
        let none: [&str; 0] = [];
        remote
            .fetch(&none, Some(&mut options), Some("fetch"))
            .map_err(remote_error)
    }

    pub(super) fn pull(&self, args: &[&str]) -> Done {
        let (mut rebase, mut ff_only, mut remote) = (None, false, None);
        for arg in args {
            match *arg {
                "--rebase" => rebase = Some(true),
                "--ff-only" => ff_only = true,
                name if !name.starts_with('-') => remote = Some(name.to_owned()),
                _ => return Err(unknown("pull", args)),
            }
        }
        let branch = self
            .current_branch()
            .map_err(|_| fatal("You are not currently on a branch."))?;
        let remote = match remote {
            Some(remote) => remote,
            None => self.default_remote()?,
        };
        self.fetch_from(&remote, false)?;
        let upstream = self
            .upstream(&branch)
            .map_err(|_| error("There is no tracking information for the current branch."))?;
        let other = self.commit_of(&upstream)?;
        if rebase.is_none() && !ff_only {
            rebase = self
                .setting("pull.rebase")
                .and_then(|value| value.parse().ok());
        }
        if let Some(head) = self.head()? {
            let (ahead, behind) = self.repo.graph_ahead_behind(head.id(), other.id())?;
            let diverged = ahead > 0 && behind > 0;
            if diverged && ff_only {
                return Err(fatal("Not possible to fast-forward, aborting."));
            }
            if diverged && rebase.is_none() {
                return Err(fatal(
                    "Need to specify how to reconcile divergent branches.",
                ));
            }
            if diverged && rebase == Some(true) {
                self.rebase_onto(&other)?;
                return Ok(String::new());
            }
        }
        let url = self.remote(&["get-url", &remote])?;
        let what = format!("branch '{}' of {url}", remote_branch(&upstream));
        self.merge_commit(&other, false, &what, "pull")
    }

    pub(super) fn push(&self, args: &[&str]) -> Done {
        let head = |ctx: &Self| -> Done {
            let branch = ctx
                .current_branch()
                .map_err(|_| fatal("You are not currently on a branch."))?;
            Ok(format!("refs/heads/{branch}:refs/heads/{branch}"))
        };
        match args {
            ["-u", remote, "HEAD"] => {
                self.push_to(remote, &head(self)?, false)?;
                let branch = self.current_branch()?;
                self.repo
                    .find_branch(&branch, git2::BranchType::Local)?
                    .set_upstream(Some(&format!("{remote}/{branch}")))?;
            }
            ["--delete", remote, name] => {
                self.push_to(remote, &format!(":{}", self.on_remote(remote, name)), false)?;
            }
            ["--force-with-lease", remote, "HEAD"] => self.push_to(remote, &head(self)?, true)?,
            ["--force-with-lease"] => self.push_upstream(true)?,
            [] => self.push_upstream(false)?,
            [remote] if !remote.starts_with('-') => self.push_to(remote, &head(self)?, false)?,
            [remote, spec] if !remote.starts_with('-') => {
                let spec = if spec.contains(':') {
                    (*spec).to_owned()
                } else {
                    format!("{spec}:{spec}")
                };
                self.push_to(remote, &spec, false)?;
            }
            _ => return Err(unknown("push", args)),
        }
        Ok(String::new())
    }

    /// Nom complet d'une branche ou d'un tag à supprimer du dépôt distant.
    fn on_remote(&self, remote: &str, name: &str) -> String {
        let branch = format!("refs/remotes/{remote}/{name}");
        let tag = format!("refs/tags/{name}");
        if self.repo.find_reference(&branch).is_err() && self.repo.find_reference(&tag).is_ok() {
            tag
        } else {
            format!("refs/heads/{name}")
        }
    }

    /// `push.default=simple` : la branche suivie, si elle porte le même nom.
    fn push_upstream(&self, lease: bool) -> Done<()> {
        let branch = self
            .current_branch()
            .map_err(|_| fatal("You are not currently on a branch."))?;
        let upstream = self.upstream(&branch).map_err(|_| {
            fatal(format!(
                "The current branch {branch} has no upstream branch."
            ))
        })?;
        let name = remote_branch(&upstream);
        if name != branch {
            return Err(fatal(
                "The upstream branch of your current branch does not match \
                 the name of your current branch.",
            ));
        }
        let spec = format!("refs/heads/{branch}:refs/heads/{branch}");
        self.push_to(&self.default_remote()?, &spec, lease)
    }

    fn push_to(&self, remote: &str, spec: &str, lease: bool) -> Done<()> {
        let mut target = self
            .repo
            .find_remote(remote)
            .map_err(|_| fatal(format!("'{remote}' does not appear to be a git repository")))?;
        let rejected = RefCell::new(None);
        let mut callbacks = RemoteCallbacks::new();
        callbacks.push_update_reference(|name, status| {
            if let Some(status) = status {
                *rejected.borrow_mut() = Some(format!("{} ({status})", short_name(name)));
            }
            Ok(())
        });
        callbacks.push_negotiation(|updates| {
            for update in updates {
                let Ok(name) = update.dst_refname() else {
                    continue;
                };
                // Ce que nous connaissons du distant doit encore y être.
                let known = name
                    .strip_prefix("refs/heads/")
                    .and_then(|branch| {
                        self.repo
                            .refname_to_id(&format!("refs/remotes/{remote}/{branch}"))
                            .ok()
                    })
                    .unwrap_or(Oid::ZERO_SHA1);
                if lease && update.src() != known {
                    return Err(git2::Error::from_str("stale info"));
                }
            }
            Ok(())
        });
        let mut options = PushOptions::new();
        options.remote_callbacks(callbacks);
        let spec = if lease {
            format!("+{spec}")
        } else {
            spec.to_owned()
        };
        let done = target.push(&[&spec], Some(&mut options));
        drop(options);
        done.map_err(|problem| match problem.code() {
            git2::ErrorCode::NotFastForward => {
                error(format!("failed to push some refs: {}", problem.message()))
            }
            _ if problem.message() == "stale info" => {
                error("failed to push some refs: [rejected] (stale info)")
            }
            _ => remote_error(problem),
        })?;
        match rejected.into_inner() {
            Some(reason) => Err(error(format!(
                "failed to push some refs: [rejected] {reason}"
            ))),
            None => Ok(()),
        }
    }
}

/// `main` pour `refs/remotes/origin/main`.
fn remote_branch(upstream: &str) -> &str {
    upstream.splitn(4, '/').nth(3).unwrap_or(upstream)
}

pub(crate) fn clone(
    url: &str,
    dir: &Path,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), CoreError> {
    super::prepare();
    let args = ["clone", "--progress"];
    let done = if cancel.load(Ordering::Relaxed) {
        Err(fatal("cancelled"))
    } else {
        fetch_all(url, dir, progress, cancel)
    };
    done.map(drop).map_err(|fail| {
        let _ = std::fs::remove_dir_all(dir);
        if cancel.load(Ordering::Relaxed) {
            CoreError::new("git-cancelled")
        } else {
            failed(&args, fail.text)
        }
    })
}

fn fetch_all(
    url: &str,
    dir: &Path,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Done<Repository> {
    if dir
        .read_dir()
        .is_ok_and(|mut entries| entries.next().is_some())
    {
        return Err(fatal("destination path already exists and is not empty"));
    }
    let mut last = (String::new(), 0);
    let mut callbacks = RemoteCallbacks::new();
    callbacks.transfer_progress(|stats| {
        let received = stats.received_objects() < stats.total_objects();
        let (phase, done, total) = if received {
            (
                "Receiving objects",
                stats.received_objects(),
                stats.total_objects(),
            )
        } else {
            (
                "Resolving deltas",
                stats.indexed_deltas(),
                stats.total_deltas(),
            )
        };
        let percent = (done * 100).checked_div(total).unwrap_or(100).min(100) as u8;
        if last != (phase.to_owned(), percent) {
            last = (phase.to_owned(), percent);
            progress(Progress {
                phase: phase.to_owned(),
                percent,
            });
        }
        !cancel.load(Ordering::Relaxed)
    });
    let mut options = FetchOptions::new();
    options.remote_callbacks(callbacks);
    RepoBuilder::new()
        .fetch_options(options)
        .clone(url, dir)
        .map_err(remote_error)
}
