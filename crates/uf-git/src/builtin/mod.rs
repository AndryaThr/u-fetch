//! Moteur git intégré (libgit2), pour le navigateur : aucun programme `git` à lancer.
//!
//! Il comprend les arguments de la CLI que la crate utilise, et eux seuls, et répond
//! comme elle : même sortie, mêmes codes, mêmes fichiers d'état dans `.git` (un dossier
//! partagé peut donc passer d'un moteur à l'autre au milieu d'un merge ou d'un rebase).

mod diff;
mod history;
mod net;
mod sequence;
mod work;

use std::path::{Path, PathBuf};
use std::sync::Once;

use git2::{Commit, ErrorCode, Object, Oid, Repository, RepositoryOpenFlags, Signature, Tree};
use uf_model::CoreError;

use crate::Output;

pub(crate) use net::clone;
pub use net::{HttpAnswer, HttpAsk, Web, set_web};

/// Commande refusée : code de sortie et texte, comme sur la sortie d'erreur de git.
#[derive(Debug)]
struct Fail {
    code: i32,
    text: String,
}

type Done<T = String> = Result<T, Fail>;

impl From<git2::Error> for Fail {
    fn from(error: git2::Error) -> Self {
        fatal(error.message())
    }
}

impl From<std::io::Error> for Fail {
    fn from(error: std::io::Error) -> Self {
        fatal(error.to_string())
    }
}

fn fatal(text: impl AsRef<str>) -> Fail {
    Fail {
        code: 128,
        text: format!("fatal: {}", text.as_ref()),
    }
}

fn error(text: impl AsRef<str>) -> Fail {
    Fail {
        code: 1,
        text: format!("error: {}", text.as_ref()),
    }
}

/// Échec sans message (`--quiet`).
fn silent() -> Fail {
    Fail {
        code: 1,
        text: String::new(),
    }
}

/// Un dépôt, vu depuis un de ses dossiers.
struct Ctx {
    repo: Repository,
    dir: PathBuf,
    name: Option<String>,
    email: Option<String>,
}

pub(crate) fn output(dir: &Path, args: &[&str], input: &[u8]) -> Result<Output, CoreError> {
    prepare();
    let mut rest = args;
    let (mut name, mut email) = (None, None);
    while let ["-c", setting, tail @ ..] = rest {
        match setting.split_once('=') {
            Some(("user.name", value)) => name = Some(value.to_owned()),
            Some(("user.email", value)) => email = Some(value.to_owned()),
            _ => {}
        }
        rest = tail;
    }
    let done = if let ["init", options @ ..] = rest {
        init(dir, options).map(|()| Vec::new())
    } else {
        open(dir).and_then(|repo| {
            let ctx = Ctx {
                repo,
                dir: dir.to_owned(),
                name,
                email,
            };
            ctx.run(rest, input)
        })
    };
    Ok(match done {
        Ok(stdout) => Output {
            stdout,
            ..Output::default()
        },
        Err(fail) => Output {
            code: fail.code,
            stderr: fail.text,
            ..Output::default()
        },
    })
}

/// Rebase d'un plan : tout est dans `state`, que [`sequence`] relit.
pub(crate) fn rebase(dir: &Path, args: &[&str], _state: &Path) -> Result<Output, CoreError> {
    output(dir, args, &[])
}

/// Réglages du processus, une fois.
fn prepare() {
    static ONCE: Once = Once::new();
    ONCE.call_once(net::prepare);
}

fn open(dir: &Path) -> Done<Repository> {
    Repository::open_ext(
        dir,
        RepositoryOpenFlags::empty(),
        std::iter::empty::<&Path>(),
    )
    .map_err(|problem| {
        if problem.code() == ErrorCode::NotFound {
            fatal("not a git repository (or any of the parent directories): .git")
        } else {
            problem.into()
        }
    })
}

fn init(dir: &Path, args: &[&str]) -> Done<()> {
    let mut options = git2::RepositoryInitOptions::new();
    let asked = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--initial-branch="));
    // Nom de GitHub et GitLab ; celui de la configuration passe avant.
    let head = asked.map(str::to_owned).unwrap_or_else(|| {
        git2::Config::open_default()
            .and_then(|config| config.get_string("init.defaultBranch"))
            .unwrap_or_else(|_| "main".to_owned())
    });
    options.initial_head(&head).external_template(false);
    Repository::init_opts(dir, &options)?;
    Ok(())
}

/// Chemin comparable à un autre ; WASI ne sait pas suivre les liens et n'en a pas.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

fn text(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.strip_suffix('/').unwrap_or(&text);
    text.to_owned()
}

impl Ctx {
    fn run(mut self, args: &[&str], input: &[u8]) -> Done<Vec<u8>> {
        let Some((command, args)) = args.split_first() else {
            return Err(error("no command"));
        };
        match *command {
            "rev-parse" => self.rev_parse(args),
            "symbolic-ref" => self.current_branch(),
            "hash-object" => Ok(self.empty_tree()?.id().to_string()),
            "log" => self.log(args),
            "reflog" => self.reflog(args),
            "rev-list" => self.rev_list(args),
            "for-each-ref" => self.for_each_ref(args),
            "branch" => self.branch(args),
            "tag" => self.tag(args),
            "cat-file" => return self.cat_file(input),
            "grep" => self.grep(args),
            "ls-files" => self.ls_files(args),
            "status" => self.status(args),
            "diff" => return self.diff(args),
            "apply" => self.apply(input),
            "config" => self.config(args),
            "add" => self.add(args),
            "rm" => self.remove(args),
            "reset" => self.reset(args),
            "restore" => self.restore(args),
            "commit" => self.commit(args),
            "switch" => self.switch(args),
            "merge" => self.merge(args),
            "stash" => return self.stash(args),
            "cherry-pick" | "revert" => self.pick(command, args),
            "rebase" => self.rebase(args),
            "remote" => self.remote(args),
            "fetch" => self.fetch(args),
            "pull" => self.pull(args),
            "push" => self.push(args),
            _ => Err(unknown(command, args)),
        }
        .map(String::into_bytes)
    }

    /// Racine de la copie de travail.
    fn top(&self) -> Done<&Path> {
        self.repo
            .workdir()
            .ok_or_else(|| fatal("this operation must be run in a work tree"))
    }

    /// Fichier du dossier git (`MERGE_MSG`…).
    fn state(&self, name: &str) -> PathBuf {
        self.repo.path().join(name)
    }

    /// Auteur des nouveaux commits.
    fn me(&self) -> Done<Signature<'static>> {
        let or = |value: &Option<String>, key: &str| {
            let found = value.clone().or_else(|| self.setting(key));
            found.ok_or_else(|| fatal("unable to auto-detect email address"))
        };
        let name = or(&self.name, "user.name")?;
        Ok(Signature::now(&name, &or(&self.email, "user.email")?)?)
    }

    fn find(&self, spec: &str) -> Done<Object<'_>> {
        self.repo
            .revparse_single(spec)
            .map_err(|_| fatal(format!("bad revision '{spec}'")))
    }

    fn commit_of(&self, spec: &str) -> Done<Commit<'_>> {
        self.find(spec)?
            .peel_to_commit()
            .map_err(|_| fatal(format!("bad revision '{spec}'")))
    }

    fn tree_of(&self, spec: &str) -> Done<Tree<'_>> {
        self.find(spec)?
            .peel_to_tree()
            .map_err(|_| fatal(format!("bad revision '{spec}'")))
    }

    fn empty_tree(&self) -> Done<Tree<'_>> {
        let id = self.repo.treebuilder(None)?.write()?;
        Ok(self.repo.find_tree(id)?)
    }

    /// Commit de HEAD ; `None` dans un dépôt sans commit.
    fn head(&self) -> Done<Option<Commit<'_>>> {
        match self.repo.head() {
            Ok(head) => Ok(Some(head.peel_to_commit()?)),
            Err(problem)
                if matches!(
                    problem.code(),
                    ErrorCode::UnbornBranch | ErrorCode::NotFound
                ) =>
            {
                Ok(None)
            }
            Err(problem) => Err(problem.into()),
        }
    }

    fn head_tree(&self) -> Done<Tree<'_>> {
        match self.head()? {
            Some(commit) => Ok(commit.tree()?),
            None => self.empty_tree(),
        }
    }

    /// Branche courante, sans commit ou non ; code 1 si HEAD est détachée.
    fn current_branch(&self) -> Done {
        let head = self.repo.find_reference("HEAD")?;
        head.symbolic_target()
            .ok()
            .flatten()
            .and_then(|name| name.strip_prefix("refs/heads/"))
            .map(str::to_owned)
            .ok_or_else(silent)
    }

    fn short(&self, id: Oid) -> Done {
        let short = self.repo.find_object(id, None)?.short_id()?;
        Ok(String::from_utf8_lossy(&short).into_owned())
    }

    /// Déplace la branche courante (ou HEAD détachée), avec sa ligne de reflog.
    fn move_head(&self, id: Oid, log: &str) -> Done<()> {
        match self.current_branch() {
            Ok(branch) => {
                let name = format!("refs/heads/{branch}");
                self.repo.reference(&name, id, true, log)?;
            }
            Err(_) => {
                self.repo.reference("HEAD", id, true, log)?;
            }
        }
        Ok(())
    }

    /// Paramètre donné à `git config`, tel quel ; les autres réglages viennent d'ici aussi.
    fn setting(&self, key: &str) -> Option<String> {
        self.repo.config().ok()?.get_string(key).ok()
    }

    fn config(&self, args: &[&str]) -> Done {
        let local = || -> Done<git2::Config> {
            Ok(self.repo.config()?.open_level(git2::ConfigLevel::Local)?)
        };
        match args {
            ["--local", "--get", key] => local()?.get_string(key).map_err(|_| silent()),
            ["--local", key, value] => {
                local()?.set_str(key, value)?;
                Ok(String::new())
            }
            [key] => self.setting(key).ok_or_else(silent),
            _ => Err(unknown("config", args)),
        }
    }
}

/// La crate n'utilise pas cette forme : un appel nouveau doit être écrit ici aussi.
fn unknown(command: &str, args: &[&str]) -> Fail {
    error(format!(
        "unsupported by the built-in git: {command} {}",
        args.join(" ")
    ))
}

/// Première ligne non vide d'un message.
fn subject(message: &str) -> &str {
    message
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
}
