//! Git minimal par la CLI `git` (credential helpers et agent SSH gérés par git).
//!
//! Crate de **plateforme** : non compilée pour le web. Le plan 21 y ajoute le reste.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use uf_model::CoreError;

/// Identité utilisée seulement si git n'en a aucune de configurée.
const FALLBACK_NAME: &str = "u-fetch";
const FALLBACK_EMAIL: &str = "u-fetch@localhost";

/// Commande `git` en locale `C`, sans invite de terminal ni fenêtre de console.
fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn failed(args: &[&str], message: impl Into<String>) -> CoreError {
    CoreError::new("git-failed")
        .arg("command", format!("git {}", args.join(" ")))
        .arg("message", message.into())
}

fn spawn_error(args: &[&str], err: std::io::Error) -> CoreError {
    if err.kind() == std::io::ErrorKind::NotFound {
        CoreError::new("git-not-found")
    } else {
        failed(args, err.to_string())
    }
}

fn output(dir: &Path, args: &[&str]) -> Result<Output, CoreError> {
    git(dir)
        .args(args)
        .output()
        .map_err(|e| spawn_error(args, e))
}

/// Lance `git args` dans `dir` et renvoie stdout, sans le saut de ligne final.
fn run(dir: &Path, args: &[&str]) -> Result<String, CoreError> {
    let out = output(dir, args)?;
    if !out.status.success() {
        return Err(failed(
            args,
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}

/// `git init` (crée `dir` au besoin).
pub fn init(dir: &Path) -> Result<(), CoreError> {
    std::fs::create_dir_all(dir).map_err(|e| failed(&["init"], e.to_string()))?;
    run(dir, &["init", "--quiet"]).map(drop)
}

/// Indexe tout et crée un commit. Sans identité git configurée, commit au nom d'u-fetch.
pub fn commit_all(dir: &Path, message: &str) -> Result<(), CoreError> {
    run(dir, &["add", "--all"])?;
    let configured = output(dir, &["config", "user.email"])?.status.success();
    let mut args = Vec::new();
    let name = format!("user.name={FALLBACK_NAME}");
    let email = format!("user.email={FALLBACK_EMAIL}");
    if !configured {
        args.extend(["-c", &name, "-c", &email]);
    }
    args.extend(["commit", "--quiet", "--no-verify", "-m", message]);
    run(dir, &args).map(drop)
}

/// Racine du dépôt qui contient `dir`, ou `None` hors dépôt.
pub fn toplevel(dir: &Path) -> Option<PathBuf> {
    run(dir, &["rev-parse", "--show-toplevel"])
        .ok()
        .map(PathBuf::from)
}

/// Branche courante (y compris d'un dépôt sans commit), `None` si HEAD est détachée.
pub fn branch(dir: &Path) -> Option<String> {
    run(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok()
}

/// URL du dépôt distant `origin`.
pub fn remote_url(dir: &Path) -> Option<String> {
    run(dir, &["remote", "get-url", "origin"])
        .ok()
        .filter(|url| !url.is_empty())
}

/// Vrai si supprimer le dossier perdrait du travail : modifications non
/// commitées ou commits absents de tout dépôt distant.
pub fn has_unpushed(dir: &Path) -> Result<bool, CoreError> {
    if !run(dir, &["status", "--porcelain"])?.is_empty() {
        return Ok(true);
    }
    let has_head = output(dir, &["rev-parse", "--verify", "--quiet", "HEAD"])?
        .status
        .success();
    Ok(has_head
        && !run(
            dir,
            &["log", "--branches", "--not", "--remotes", "--oneline"],
        )?
        .is_empty())
}

/// Étape d'un clone, d'après la sortie `--progress` de git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// Phase telle que git la nomme (`Receiving objects`, `Resolving deltas`…).
    pub phase: String,
    pub percent: u8,
}

/// Lit une ligne de progression : `Receiving objects:  45% (45/100)`.
pub fn parse_progress(line: &str) -> Option<Progress> {
    let line = line.strip_prefix("remote: ").unwrap_or(line);
    let (phase, rest) = line.split_once(':')?;
    let percent = rest.trim_start().split_once('%')?.0.trim().parse().ok()?;
    Some(Progress {
        phase: phase.trim().to_owned(),
        percent,
    })
}

/// `git clone --progress url dir`. `cancel` est surveillé : à `true`, git est
/// arrêté et le dossier partiel supprimé (`git-cancelled`).
pub fn clone(
    url: &str,
    dir: &Path,
    mut progress: impl FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), CoreError> {
    let parent = dir.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| failed(&["clone"], e.to_string()))?;
    let target = dir.to_string_lossy().into_owned();
    let args = ["clone", "--progress", "--", url, &target];
    let mut child = git(parent)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(&args, e))?;
    let mut stderr = child.stderr.take().expect("stderr capturé");
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut pending = Vec::new();
        let mut all = String::new();
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    let line = String::from_utf8_lossy(&pending).into_owned();
                    pending.clear();
                    if !line.is_empty() {
                        all.push_str(&line);
                        all.push('\n');
                        let _ = tx.send(line);
                    }
                } else {
                    pending.push(b);
                }
            }
        }
        all.push_str(&String::from_utf8_lossy(&pending));
        all
    });
    let status = loop {
        while let Ok(line) = rx.try_recv() {
            if let Some(p) = parse_progress(&line) {
                progress(p);
            }
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            let _ = std::fs::remove_dir_all(dir);
            return Err(CoreError::new("git-cancelled"));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(failed(&args, e.to_string())),
        }
    };
    let log = reader.join().unwrap_or_default();
    while let Ok(line) = rx.try_recv() {
        if let Some(p) = parse_progress(&line) {
            progress(p);
        }
    }
    if status.success() {
        Ok(())
    } else {
        let message = log
            .lines()
            .filter(|l| parse_progress(l).is_none())
            .collect::<Vec<_>>()
            .join("\n");
        Err(failed(&args[..2], message.trim().to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("uf-git-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn repo_with_commit(dir: &Path) {
        init(dir).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        commit_all(dir, "chore: first").unwrap();
    }

    #[test]
    fn parses_progress_lines() {
        assert_eq!(
            parse_progress("Receiving objects:  45% (45/100), 1.2 MiB | 3 MiB/s"),
            Some(Progress {
                phase: "Receiving objects".into(),
                percent: 45
            })
        );
        assert_eq!(
            parse_progress("remote: Counting objects: 100% (3/3), done.")
                .unwrap()
                .phase,
            "Counting objects"
        );
        assert_eq!(parse_progress("Cloning into 'x'..."), None);
    }

    #[test]
    fn init_commit_branch_and_status() {
        let dir = temp("init");
        init(&dir).unwrap();
        assert!(branch(&dir).is_some(), "branche d'un dépôt vide");
        assert!(!has_unpushed(&dir).unwrap());
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        assert!(has_unpushed(&dir).unwrap(), "fichier non commité");
        commit_all(&dir, "chore: first").unwrap();
        assert!(has_unpushed(&dir).unwrap(), "commit sans distant");
        assert_eq!(run(&dir, &["log", "--format=%s"]).unwrap(), "chore: first");
        assert_eq!(run(&dir, &["status", "--porcelain"]).unwrap(), "");
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(
            std::fs::canonicalize(toplevel(&sub).unwrap()).unwrap(),
            std::fs::canonicalize(&dir).unwrap()
        );
        assert_eq!(remote_url(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clones_a_local_bare_repository() {
        let root = temp("clone");
        let source = root.join("source");
        repo_with_commit(&source);
        let bare = root.join("bare.git");
        run(&root, &["clone", "--quiet", "--bare", "source", "bare.git"]).unwrap();
        let target = root.join("deep/copy");
        let mut steps = Vec::new();
        clone(
            &bare.to_string_lossy(),
            &target,
            |p| steps.push(p),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(target.join("a.txt").is_file());
        assert!(remote_url(&target).is_some());
        assert!(!has_unpushed(&target).unwrap());

        let missing = clone(
            &root.join("nope.git").to_string_lossy(),
            &root.join("x"),
            |_| {},
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert_eq!(missing.code, "git-failed");

        let cancelled = clone(
            &bare.to_string_lossy(),
            &root.join("cancelled"),
            |_| {},
            &AtomicBool::new(true),
        )
        .unwrap_err();
        assert_eq!(cancelled.code, "git-cancelled");
        assert!(!root.join("cancelled").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
