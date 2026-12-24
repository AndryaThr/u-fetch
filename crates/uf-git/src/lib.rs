//! Git minimal par la CLI `git` (credential helpers et agent SSH gérés par git).
//!
//! Crate de **plateforme** : non compilée pour le web. Le plan 21 y ajoute le reste.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use uf_model::CoreError;

pub mod conventional;
pub mod forge;
pub mod graph;
pub mod patch;
pub mod rebase;
pub mod rules;
pub mod scan;

pub use forge::{
    Forge, branch_url as forge_branch_url, commit_url as forge_commit_url,
    compare_url as forge_compare_url, remote as forge_remote,
};
pub use graph::{Edge, LaneRow, Lanes, graph_lanes};
pub use patch::{DiffHunk, DiffLine, DiffLineKind, FilePatch};
pub use rebase::{
    RebasePreview, RebasePreviewItem, TodoAction, TodoItem, rebase_interactive, rebase_plan,
    rebase_preview,
};
pub use scan::{Finding, ScanFile, fingerprint, scan};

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
    run_committing(dir, &["commit", "--quiet", "--no-verify", "-m", message]).map(drop)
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

/// Fichier modifié vu par `git status`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileStatus {
    pub path: String,
    /// Lettre de l'index (`M`, `A`, `D`, `R`, `?`…).
    pub index: String,
    /// Lettre de l'arbre de travail.
    pub worktree: String,
    pub conflict: bool,
}

/// Ligne de l'historique.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CommitRow {
    pub id: String,
    pub short: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Date d'auteur en secondes Unix.
    pub date: f64,
    pub message: String,
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BranchRow {
    pub name: String,
    pub current: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitOverview {
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub dirty_count: u32,
    pub last_commit: Option<CommitRow>,
    /// `merge`, `rebase` ou `cherry-pick` pendant une opération.
    pub operation: Option<String>,
}

/// Statut porcelain v1 (`git status --porcelain=v1 -z`).
pub fn status(dir: &Path) -> Result<Vec<FileStatus>, CoreError> {
    let text = run(
        dir,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut out = Vec::new();
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        if entry.len() < 4 {
            continue;
        }
        let index = entry[..1].to_owned();
        if matches!(index.as_str(), "R" | "C") {
            // L'ancien chemin suit, dans une entrée à part.
            entries.next();
        }
        let worktree = entry[1..2].to_owned();
        let path = entry[3..].to_owned();
        let conflict = index == "U"
            || worktree == "U"
            || (index == "A" && worktree == "A")
            || (index == "D" && worktree == "D");
        out.push(FileStatus {
            path,
            index,
            worktree,
            conflict,
        });
    }
    Ok(out)
}

/// Derniers commits avec parents, auteur, date, message et décorations.
pub fn log(dir: &Path, limit: u32) -> Result<Vec<CommitRow>, CoreError> {
    log_page(dir, 0, limit.clamp(1, 10_000))
}

/// Derniers commits de `name` (branche, tag ou commit).
pub fn log_of(dir: &Path, name: &str, limit: u32) -> Result<Vec<CommitRow>, CoreError> {
    let commit = resolve(dir, name)?;
    let format = format!("--format={COMMIT_FORMAT}\u{1e}");
    let count = limit.max(1).to_string();
    let text = run(dir, &["log", &format, "-n", &count, &commit])?;
    Ok(commit_rows(&text))
}

fn commit_rows(text: &str) -> Vec<CommitRow> {
    text.split('\u{1e}')
        .filter_map(|record| commit_row(record.trim()))
        .collect()
}

/// Page de l'historique de HEAD en ordre topologique (enfants avant parents).
pub fn log_page(dir: &Path, skip: u32, limit: u32) -> Result<Vec<CommitRow>, CoreError> {
    let count = limit.max(1).to_string();
    let skip = skip.to_string();
    let format = format!("--format={COMMIT_FORMAT}\u{1e}");
    let text = match run(
        dir,
        &[
            "log",
            "--topo-order",
            &format,
            "--skip",
            &skip,
            "-n",
            &count,
        ],
    ) {
        Ok(text) => text,
        // Dépôt sans commit : historique vide.
        Err(_) if run(dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() => String::new(),
        Err(error) => return Err(error),
    };
    Ok(commit_rows(&text))
}

/// Champs d'une ligne d'historique. Séparateurs littéraux : `%x1f` n'est pas
/// interprété par toutes les versions de git.
const COMMIT_FORMAT: &str = "%H\u{1f}%h\u{1f}%P\u{1f}%an\u{1f}%at\u{1f}%s\u{1f}%D";

fn commit_row(record: &str) -> Option<CommitRow> {
    let fields: Vec<&str> = record.split('\u{1f}').collect();
    let [id, short, parents, author, date, message, refs] = fields[..] else {
        return None;
    };
    Some(CommitRow {
        id: id.to_owned(),
        short: short.to_owned(),
        parents: parents.split_whitespace().map(str::to_owned).collect(),
        author: author.to_owned(),
        date: date.parse().unwrap_or_default(),
        message: message.to_owned(),
        refs: refs
            .split(", ")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect(),
    })
}

/// Branches locales avec leur suivi ; `ahead`/`behind` lus depuis `%(upstream:track)`.
pub fn branches(dir: &Path) -> Result<Vec<BranchRow>, CoreError> {
    let format =
        "--format=%(HEAD)\u{1f}%(refname:short)\u{1f}%(upstream:short)\u{1f}%(upstream:track)"
            .to_owned();
    let text = run(dir, &["branch", &format])?;
    let mut rows = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\u{1f}').collect();
        if fields.len() < 4 {
            continue;
        }
        let track = fields[3];
        let number = |label: &str| -> u32 {
            track
                .split(',')
                .find_map(|part| part.trim().strip_prefix(label))
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or(0)
        };
        rows.push(BranchRow {
            name: fields[1].to_owned(),
            current: fields[0] == "*",
            upstream: (!fields[2].is_empty()).then(|| fields[2].to_owned()),
            ahead: number("ahead "),
            behind: number("behind "),
        });
    }
    Ok(rows)
}
/// Détecte une opération en cours à partir des fichiers du dossier git.
pub fn operation(dir: &Path) -> Option<String> {
    let git_dir = run(dir, &["rev-parse", "--git-dir"]).ok()?;
    let path = dir.join(git_dir.trim());
    if path.join("rebase-merge").exists() || path.join("rebase-apply").exists() {
        return Some("rebase".to_owned());
    }
    for (file, name) in [
        ("MERGE_HEAD", "merge"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
    ] {
        if path.join(file).exists() {
            return Some(name.to_owned());
        }
    }
    None
}

/// Page de l'historique avec son graphe.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphPage {
    pub commits: Vec<CommitRow>,
    pub lanes: Vec<LaneRow>,
}

/// Commits `skip..skip+limit` et leurs lanes. Le placement est recalculé depuis le
/// premier commit pour que les pages se raccordent sans état côté appelant.
pub fn graph_page(dir: &Path, skip: u32, limit: u32) -> Result<GraphPage, CoreError> {
    let rows = log_page(dir, 0, skip.saturating_add(limit))?;
    let mut lanes = Lanes::new();
    let all = graph_lanes(
        &mut lanes,
        rows.iter()
            .map(|row| (row.id.as_str(), row.parents.as_slice())),
    );
    let start = (skip as usize).min(rows.len());
    Ok(GraphPage {
        commits: rows[start..].to_vec(),
        lanes: all[start..].to_vec(),
    })
}

/// Fichier modifié par un commit, avec son patch texte.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileDiff {
    pub path: String,
    /// Ancien chemin d'un renommage ou d'une copie.
    pub old_path: Option<String>,
    /// Lettre de `--name-status` (`A`, `M`, `D`, `R`, `C`, `T`).
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
    /// Patch unifié (en-têtes compris) ; vide pour un binaire.
    pub patch: String,
}

/// Commit désigné par un nom de branche, un tag ou un identifiant.
pub fn resolve(dir: &Path, name: &str) -> Result<String, CoreError> {
    if name.starts_with('-') {
        return Err(failed(&["rev-parse", name], "invalid revision"));
    }
    run(
        dir,
        &["rev-parse", "--verify", &format!("{name}^{{commit}}")],
    )
}

/// Un commit et ce à quoi il se compare : son premier parent, sinon l'arbre vide.
pub fn commit_range(dir: &Path, id: &str) -> Result<(String, String), CoreError> {
    let commit = resolve(dir, id)?;
    let base = match run(
        dir,
        &["rev-parse", "--verify", "-q", &format!("{commit}^1")],
    ) {
        Ok(parent) => parent,
        Err(_) => run(dir, &["hash-object", "-t", "tree", "--stdin"])?,
    };
    Ok((base, commit))
}

/// Diff d'un commit avec son premier parent (avec l'arbre vide pour un commit racine).
pub fn commit_diff(dir: &Path, id: &str) -> Result<Vec<FileDiff>, CoreError> {
    let (base, commit) = commit_range(dir, id)?;
    diff(dir, &base, Some(&commit))
}

/// Diff de `base` à `target`, ou à la copie de travail. Ce sont des identifiants, pas
/// des noms : voir [`resolve`].
pub fn diff(dir: &Path, base: &str, target: Option<&str>) -> Result<Vec<FileDiff>, CoreError> {
    let common = [
        "-c",
        "core.quotepath=false",
        "diff",
        "-M",
        "--no-color",
        "--no-ext-diff",
    ];
    let mut args: Vec<&str> = common.to_vec();
    args.extend(["--name-status", "-z", base]);
    args.extend(target);
    args.push("--");
    let names = run(dir, &args)?;
    let mut files = Vec::new();
    let mut fields = names.split('\0').filter(|field| !field.is_empty());
    while let Some(status) = fields.next() {
        let letter = status[..1].to_owned();
        let (old_path, path) = if matches!(letter.as_str(), "R" | "C") {
            let old = fields.next().unwrap_or_default().to_owned();
            (Some(old), fields.next().unwrap_or_default().to_owned())
        } else {
            (None, fields.next().unwrap_or_default().to_owned())
        };
        files.push(FileDiff {
            path,
            old_path,
            status: letter,
            additions: 0,
            deletions: 0,
            binary: false,
            patch: String::new(),
        });
    }
    let mut args: Vec<&str> = common.to_vec();
    args.push(base);
    args.extend(target);
    args.push("--");
    let patch = run(dir, &args)?;
    // Les patchs sortent dans le même ordre que `--name-status`.
    let mut chunks: Vec<String> = Vec::new();
    for line in patch.lines() {
        if line.starts_with("diff --git ") || chunks.is_empty() {
            chunks.push(String::new());
        }
        let chunk = chunks.last_mut().expect("au moins un morceau");
        chunk.push_str(line);
        chunk.push('\n');
    }
    for (file, chunk) in files.iter_mut().zip(chunks) {
        let mut in_hunk = false;
        for line in chunk.lines() {
            if line.starts_with("@@") {
                in_hunk = true;
            } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
                file.binary = true;
            } else if in_hunk && line.starts_with('+') {
                file.additions += 1;
            } else if in_hunk && line.starts_with('-') {
                file.deletions += 1;
            }
        }
        if !file.binary {
            file.patch = chunk;
        }
    }
    Ok(files)
}

/// Aperçu local : branche, suivi, compteurs et dernier commit (aucun appel réseau).
pub fn overview(dir: &Path) -> Result<GitOverview, CoreError> {
    let branch = branch(dir);
    let upstream = run(
        dir,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .ok()
    .filter(|value| !value.is_empty());
    let (mut ahead, mut behind) = (0u32, 0u32);
    if upstream.is_some()
        && let Ok(counts) = run(dir, &["rev-list", "--left-right", "--count", "HEAD...@{u}"])
    {
        let mut parts = counts.split_whitespace();
        ahead = parts
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        behind = parts
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
    }
    let dirty_count = status(dir)?.len() as u32;
    let last_commit = log(dir, 1)?.into_iter().next();
    Ok(GitOverview {
        branch,
        upstream,
        ahead,
        behind,
        dirty_count,
        last_commit,
        operation: operation(dir),
    })
}
/// Racine du dépôt : `git status` donne des chemins relatifs à elle, même quand la
/// collection est dans un sous-dossier.
pub fn top(dir: &Path) -> PathBuf {
    toplevel(dir).unwrap_or_else(|| dir.to_owned())
}

/// Chemin de `dir` dans son dépôt : vide, ou terminé par `/`.
pub fn prefix(dir: &Path) -> Result<String, CoreError> {
    run(dir, &["rev-parse", "--show-prefix"])
}

/// Options d'identité, seulement si git n'en a aucune de configurée.
fn identity(dir: &Path) -> Result<Vec<String>, CoreError> {
    if output(dir, &["config", "user.email"])?.status.success() {
        return Ok(Vec::new());
    }
    Ok(vec![
        "-c".to_owned(),
        format!("user.name={FALLBACK_NAME}"),
        "-c".to_owned(),
        format!("user.email={FALLBACK_EMAIL}"),
    ])
}

/// Commande qui peut créer un commit, avec une identité et sans éditeur.
fn run_committing(dir: &Path, args: &[&str]) -> Result<String, CoreError> {
    let mut all = identity(dir)?;
    all.extend(["-c".to_owned(), "core.editor=true".to_owned()]);
    all.extend(args.iter().map(|arg| (*arg).to_owned()));
    run_owned(dir, &all)
}

fn run_owned(dir: &Path, args: &[String]) -> Result<String, CoreError> {
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    run(dir, &borrowed)
}

/// `git add -- paths`.
pub fn stage(dir: &Path, paths: &[String]) -> Result<(), CoreError> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args = vec!["add".to_owned(), "--".to_owned()];
    args.extend(paths.iter().cloned());
    run_owned(&top(dir), &args).map(drop)
}

/// Retire des chemins de l'index (`git reset -- paths`).
pub fn unstage(dir: &Path, paths: &[String]) -> Result<(), CoreError> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args = vec![
        "reset".to_owned(),
        "--quiet".to_owned(),
        "HEAD".to_owned(),
        "--".to_owned(),
    ];
    args.extend(paths.iter().cloned());
    run_owned(&top(dir), &args).map(drop)
}

/// Abandonne les modifications de la copie de travail (`git restore --worktree`).
pub fn discard(dir: &Path, paths: &[String]) -> Result<(), CoreError> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args = vec![
        "restore".to_owned(),
        "--worktree".to_owned(),
        "--".to_owned(),
    ];
    args.extend(paths.iter().cloned());
    run_owned(&top(dir), &args).map(drop)
}

/// Commit (éventuellement `--amend`) ; même repli d'identité que `commit_all`.
pub fn commit(dir: &Path, message: &str, amend: bool) -> Result<(), CoreError> {
    let mut args = identity(dir)?;
    args.extend([
        "commit".to_owned(),
        "--quiet".to_owned(),
        "--no-verify".to_owned(),
        "-m".to_owned(),
        message.to_owned(),
    ]);
    if amend {
        args.push("--amend".to_owned());
    }
    run_owned(dir, &args).map(drop)
}

/// Bascule de branche.
pub fn switch(dir: &Path, name: &str) -> Result<(), CoreError> {
    run(dir, &["switch", name]).map(drop)
}

/// Crée une branche et bascule dessus (`git switch -c`).
pub fn branch_create(dir: &Path, name: &str) -> Result<(), CoreError> {
    run(dir, &["switch", "-c", name]).map(drop)
}

/// Supprime une branche ; `force` utilise `-D` après confirmation de l'UI.
pub fn branch_delete(dir: &Path, name: &str, force: bool) -> Result<(), CoreError> {
    run(dir, &["branch", if force { "-D" } else { "-d" }, name]).map(drop)
}

/// Fusionne une branche.
pub fn merge(dir: &Path, name: &str, no_ff: bool) -> Result<(), CoreError> {
    if no_ff {
        run_committing(dir, &["merge", "--no-ff", name]).map(drop)
    } else {
        run_committing(dir, &["merge", name]).map(drop)
    }
}

/// `git fetch [remote]`.
pub fn fetch(dir: &Path, remote: Option<&str>) -> Result<String, CoreError> {
    match remote {
        Some(remote) => run(dir, &["fetch", remote]),
        None => run(dir, &["fetch"]),
    }
}

/// `git pull [--rebase] [remote]`.
pub fn pull(dir: &Path, rebase: bool, remote: Option<&str>) -> Result<String, CoreError> {
    let mut args: Vec<&str> = vec!["pull"];
    if rebase {
        args.push("--rebase");
    }
    if let Some(remote) = remote {
        args.push(remote);
    }
    run_committing(dir, &args)
}

/// `git push [-u] [remote]`.
pub fn push(dir: &Path, remote: Option<&str>, set_upstream: bool) -> Result<String, CoreError> {
    let mut args: Vec<&str> = vec!["push"];
    if set_upstream {
        args.push("-u");
        args.push(remote.unwrap_or("origin"));
        args.push("HEAD");
    } else if let Some(remote) = remote {
        args.push(remote);
    }
    run(dir, &args)
}

/// Fichier en conflit : blobs de la base, de la branche courante et de l'autre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmerged {
    /// Relatif à la racine du dépôt.
    pub path: String,
    pub stages: [Option<String>; 3],
}

/// Fichiers en conflit (`git ls-files --unmerged`).
pub fn unmerged(dir: &Path) -> Result<Vec<Unmerged>, CoreError> {
    let text = run(&top(dir), &["ls-files", "--unmerged", "-z"])?;
    let mut out: Vec<Unmerged> = Vec::new();
    for entry in text.split('\0') {
        let Some((info, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut info = info.split(' ').skip(1);
        let (Some(blob), Some(stage)) = (info.next(), info.next()) else {
            continue;
        };
        let Some(stage) = stage.parse::<usize>().ok().filter(|s| (1..=3).contains(s)) else {
            continue;
        };
        if out.last().is_none_or(|last| last.path != path) {
            out.push(Unmerged {
                path: path.to_owned(),
                stages: [None, None, None],
            });
        }
        if let Some(last) = out.last_mut() {
            last.stages[stage - 1] = Some(blob.to_owned());
        }
    }
    Ok(out)
}

/// Contenus lus par un seul `git cat-file --batch` : un identifiant de blob, ou
/// `<commit>:<chemin>`. `None` : absent.
pub fn blobs(dir: &Path, names: &[String]) -> Result<Vec<Option<Vec<u8>>>, CoreError> {
    use std::io::{BufRead, BufReader, Read, Write};
    const ARGS: &[&str] = &["cat-file", "--batch"];
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = git(&top(dir))
        .args(ARGS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| spawn_error(ARGS, e))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(failed(ARGS, "no pipe"));
    };
    // Un nom par ligne : un saut de ligne décalerait toutes les réponses.
    let input: String = names
        .iter()
        .map(|name| format!("{}\n", name.replace('\n', " ")))
        .collect();
    // Écrit à part : les deux tubes pourraient se remplir et se bloquer.
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut reader = BufReader::new(stdout);
    let mut read = || -> std::io::Result<Vec<Option<Vec<u8>>>> {
        let mut out = Vec::with_capacity(names.len());
        for _ in names {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let mut fields = line.trim_end().rsplit(' ');
            let Some(size) = fields.next().and_then(|size| size.parse::<usize>().ok()) else {
                out.push(None);
                continue;
            };
            let blob = fields.next() == Some("blob");
            let mut bytes = vec![0; size + 1];
            reader.read_exact(&mut bytes)?;
            bytes.pop();
            out.push(blob.then_some(bytes));
        }
        Ok(out)
    };
    let result = read().map_err(|e| failed(ARGS, e.to_string()));
    let _ = writer.join();
    let _ = child.wait();
    result
}

/// Poursuit le merge, le rebase ou le cherry-pick une fois les conflits résolus.
pub fn proceed(dir: &Path, operation: &str) -> Result<(), CoreError> {
    let result = match operation {
        "merge" => run_committing(
            dir,
            &["commit", "--quiet", "--no-verify", "--cleanup=strip"],
        ),
        // Le rebase interactif garde son éditeur de messages dans `<git-dir>/uf-rebase`.
        "rebase" => return crate::rebase::continue_rebase(dir),
        // Rien à committer : tout vient de la branche courante.
        "cherry-pick"
            if output(dir, &["diff", "--cached", "--quiet"])?
                .status
                .success() =>
        {
            run(dir, &["cherry-pick", "--skip"])
        }
        "cherry-pick" => run_committing(dir, &["cherry-pick", "--continue"]),
        "revert" => run_committing(dir, &["revert", "--continue"]),
        _ => return Err(failed(&[operation, "--continue"], "unknown operation")),
    };
    result.map(drop)
}

/// Abandonne l'opération en cours : retour à l'état d'avant.
pub fn abort(dir: &Path) -> Result<(), CoreError> {
    match operation(dir).as_deref() {
        Some("merge") => run(dir, &["merge", "--abort"]),
        Some("rebase") => {
            let result = run(dir, &["rebase", "--abort"]);
            if result.is_ok() {
                crate::rebase::cleanup(dir);
            }
            result
        }
        Some("cherry-pick") => run(dir, &["cherry-pick", "--abort"]),
        Some("revert") => run(dir, &["revert", "--abort"]),
        _ => return Ok(()),
    }
    .map(drop)
}

/// Supprime un fichier de la copie de travail et de l'index.
pub fn remove(dir: &Path, path: &str) -> Result<(), CoreError> {
    run(&top(dir), &["rm", "--quiet", "--force", "--", path]).map(drop)
}

/// Version d'un fichier : un commit qui l'a changé, et son chemin à ce moment.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileVersion {
    pub commit: CommitRow,
    /// Relatif à la racine du dépôt.
    pub path: String,
}

/// Commits qui ont changé `path` (relatif à la racine du dépôt), renommages suivis,
/// à partir de `from`.
pub fn file_log(
    dir: &Path,
    from: &str,
    path: &str,
    limit: u32,
) -> Result<Vec<FileVersion>, CoreError> {
    let format = format!("--format=\u{1e}{COMMIT_FORMAT}");
    let limit = limit.max(1).to_string();
    let text = run(
        &top(dir),
        &[
            "-c",
            "core.quotepath=false",
            "log",
            "--follow",
            "-M",
            "--name-status",
            &format,
            "-n",
            &limit,
            from,
            "--",
            path,
        ],
    )?;
    Ok(text
        .split('\u{1e}')
        .filter_map(|chunk| {
            let (record, names) = chunk.trim_start().split_once('\n')?;
            Some(FileVersion {
                commit: commit_row(record)?,
                path: names.trim().rsplit('\t').next()?.to_owned(),
            })
        })
        .collect())
}

/// Fichiers YAML de `commit` qui contiennent `text`.
pub fn files_with(dir: &Path, commit: &str, text: &str) -> Result<Vec<String>, CoreError> {
    let args = [
        "-c",
        "core.quotepath=false",
        "grep",
        "-l",
        "-F",
        "-e",
        text,
        commit,
        "--",
        "*.yaml",
    ];
    let out = output(&top(dir), &args)?;
    // Code 1 : rien trouvé.
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(failed(&args, String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|name| name.split_once(':'))
        .map(|(_, path)| path.to_owned())
        .collect())
}

/// Valeur de la configuration locale du dépôt.
pub fn config_get(dir: &Path, key: &str) -> Option<String> {
    run(dir, &["config", "--local", "--get", key]).ok()
}

pub fn config_set(dir: &Path, key: &str, value: &str) -> Result<(), CoreError> {
    run(dir, &["config", "--local", key, value]).map(drop)
}

/// Pile `git stash push`.
pub fn stash_push(dir: &Path, message: Option<&str>) -> Result<(), CoreError> {
    match message {
        Some(message) => run(dir, &["stash", "push", "-q", "-m", message]).map(drop),
        None => run(dir, &["stash", "push", "-q"]).map(drop),
    }
}

pub fn stash_apply(dir: &Path) -> Result<(), CoreError> {
    run(dir, &["stash", "apply", "-q"]).map(drop)
}

pub fn stash_pop(dir: &Path) -> Result<(), CoreError> {
    run(dir, &["stash", "pop", "-q"]).map(drop)
}

pub fn stash_drop(dir: &Path) -> Result<(), CoreError> {
    run(dir, &["stash", "drop", "-q"]).map(drop)
}
// ------------------------------------------------------------ changements (plan 37)

/// Vérifie qu'un nom (branche, tag, distant) ne peut pas être lu comme une option
/// ou casser la ligne de commande. La validité complète est laissée à git.
fn check_name(name: &str) -> Result<(), CoreError> {
    if name.is_empty()
        || name.starts_with('-')
        || name.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CoreError::new("git-invalid-name").arg("name", name));
    }
    Ok(())
}

fn check_url(url: &str) -> Result<(), CoreError> {
    if url.is_empty() || url.starts_with('-') || url.chars().any(char::is_control) {
        return Err(CoreError::new("git-invalid-url").arg("url", url));
    }
    Ok(())
}

/// Chemin relatif à la racine du dépôt, sans remontée ni .git.
fn relative_path(path: &str) -> Result<(), CoreError> {
    let invalid = path.is_empty()
        || path.starts_with('-')
        || Path::new(path).is_absolute()
        || path.contains('\0')
        || path.contains('\n')
        || path.contains('\r')
        || path
            .split(['/', '\\'])
            .any(|part| part == ".." || part == ".git");
    if invalid {
        return Err(CoreError::new("git-invalid-path").arg("path", path));
    }
    Ok(())
}

/// Diff brut (texte) d'un fichier : index → copie de travail, ou HEAD → index.
fn raw_diff(dir: &Path, path: &str, staged: bool) -> Result<String, CoreError> {
    let mut args: Vec<&str> = vec![
        "-c",
        "core.quotepath=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "-U3",
    ];
    if staged {
        args.push("--cached");
    }
    args.push("--");
    args.push(path);
    let out = output(dir, &args)?;
    if !out.status.success() {
        return Err(failed(
            &args,
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Vrai si le chemin correspond à un fichier non suivi de la copie de travail.
fn untracked(dir: &Path, path: &str) -> Result<bool, CoreError> {
    Ok(status(dir)?
        .iter()
        .any(|row| row.path == path && row.index == "?" && row.worktree == "?"))
}

/// Diff d'un fichier, découpé en blocs et lignes sélectionnables.
///
/// `staged = true` lit HEAD → index (pour désindexer), sinon index → copie de
/// travail. Un fichier non suivi reçoit un diff synthétique (que des ajouts).
pub fn file_patch(dir: &Path, path: &str, staged: bool) -> Result<patch::FilePatch, CoreError> {
    relative_path(path)?;
    let top_dir = top(dir);
    if !staged && untracked(&top_dir, path)? {
        let file = top_dir.join(path);
        let bytes = std::fs::read(&file).map_err(|e| failed(&["diff", path], e.to_string()))?;
        let binary = bytes.contains(&0);
        let Ok(text) = String::from_utf8(bytes) else {
            return Ok(patch::FilePatch {
                path: path.to_owned(),
                staged,
                binary: true,
                hunks: Vec::new(),
            });
        };
        if binary {
            return Ok(patch::FilePatch {
                path: path.to_owned(),
                staged,
                binary: true,
                hunks: Vec::new(),
            });
        }
        let diff = patch::new_file_diff(path, &text);
        return Ok(patch::to_file_patch(&diff, path, staged));
    }
    let text = raw_diff(&top_dir, path, staged)?;
    Ok(patch::to_file_patch(&text, path, staged))
}

/// Lance git avec un texte sur son entrée standard.
fn run_input(dir: &Path, args: &[&str], input: &str) -> Result<String, CoreError> {
    use std::io::Write;
    let mut child = git(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(args, e))?;
    let Some(mut stdin) = child.stdin.take() else {
        return Err(failed(args, "no stdin"));
    };
    let input = input.to_owned();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let out = child
        .wait_with_output()
        .map_err(|e| failed(args, e.to_string()))?;
    let _ = writer.join();
    if !out.status.success() {
        return Err(failed(
            args,
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}

/// Applique un patch partiel à l'index seulement (la copie de travail ne bouge pas).
fn apply_to_index(dir: &Path, patch_text: &str, reverse: bool) -> Result<(), CoreError> {
    let mut args = vec![
        "-c",
        "core.quotepath=false",
        "apply",
        "--cached",
        "--recount",
        "--whitespace=nowarn",
    ];
    if reverse {
        args.push("--reverse");
    }
    args.push("-");
    run_input(dir, &args, patch_text).map(drop)
}

/// Indexe exactement les lignes choisies (identifiants de [patch::DiffLine]) d'un
/// fichier. Le patch est construit dans le cœur puis appliqué par git apply --cached.
pub fn stage_lines(dir: &Path, path: &str, lines: &[u32]) -> Result<(), CoreError> {
    relative_path(path)?;
    if lines.is_empty() {
        return Err(CoreError::new("git-nothing-selected"));
    }
    let top_dir = top(dir);
    let diff = if untracked(&top_dir, path)? {
        let bytes = std::fs::read(top_dir.join(path))
            .map_err(|e| failed(&["apply", "--cached"], e.to_string()))?;
        if bytes.contains(&0) {
            return Err(CoreError::new("git-partial-unsupported"));
        }
        let text =
            String::from_utf8(bytes).map_err(|_| CoreError::new("git-partial-unsupported"))?;
        patch::new_file_diff(path, &text)
    } else {
        raw_diff(&top_dir, path, false)?
    };
    let Some(partial) = patch::partial_patch(&diff, lines)? else {
        return Err(CoreError::new("git-nothing-selected"));
    };
    apply_to_index(&top_dir, &partial, false)
}

/// Fichier de l'index, prêt pour le scan de secrets avant commit (plan 38).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFile {
    pub path: String,
    pub content: Vec<u8>,
}

/// Fichiers ajoutés ou modifiés dans l'index, avec leur contenu.
pub fn staged_files(dir: &Path) -> Result<Vec<StagedFile>, CoreError> {
    let top_dir = top(dir);
    let names = run(
        &top_dir,
        &[
            "-c",
            "core.quotepath=false",
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
        ],
    )?;
    let paths: Vec<String> = names
        .split('\0')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    let blob_names: Vec<String> = paths.iter().map(|path| format!(":{path}")).collect();
    let blobs = blobs(&top_dir, &blob_names)?;
    Ok(paths
        .into_iter()
        .zip(blobs)
        .filter_map(|(path, blob)| blob.map(|content| StagedFile { path, content }))
        .collect())
}

/// Commit avec option Signed-off-by (git commit -s).
pub fn commit_signed(
    dir: &Path,
    message: &str,
    amend: bool,
    signoff: bool,
) -> Result<(), CoreError> {
    let mut args = identity(dir)?;
    args.extend([
        "commit".to_owned(),
        "--quiet".to_owned(),
        "--no-verify".to_owned(),
        "-m".to_owned(),
        message.to_owned(),
    ]);
    if amend {
        args.push("--amend".to_owned());
    }
    if signoff {
        args.push("--signoff".to_owned());
    }
    run_owned(dir, &args).map(drop)
}

/// Point d'entrée du scan de secrets avant commit (plan 38) : le contrôle reçoit
/// les fichiers indexés et renvoie Err pour bloquer le commit.
pub fn commit_checked<F>(
    dir: &Path,
    message: &str,
    amend: bool,
    signoff: bool,
    check: F,
) -> Result<(), CoreError>
where
    F: FnOnce(&[StagedFile]) -> Result<(), CoreError>,
{
    let files = staged_files(dir)?;
    check(&files)?;
    commit_signed(dir, message, amend, signoff)
}

// ------------------------------------------------------------ historique (plan 37)

/// Bascule en HEAD détaché sur un commit.
pub fn checkout_detached(dir: &Path, commit: &str) -> Result<(), CoreError> {
    let commit = resolve(dir, commit)?;
    run(dir, &["switch", "--detach", &commit]).map(drop)
}

/// Crée une branche à partir d'un commit et s'y place.
pub fn branch_create_at(dir: &Path, name: &str, start: &str) -> Result<(), CoreError> {
    check_name(name)?;
    let start = resolve(dir, start)?;
    run(dir, &["switch", "-c", name, &start]).map(drop)
}

/// Renomme une branche (locale).
pub fn branch_rename(dir: &Path, old: &str, new: &str) -> Result<(), CoreError> {
    check_name(old)?;
    check_name(new)?;
    run(dir, &["branch", "-m", old, new]).map(drop)
}

/// Supprime une branche du dépôt distant (git push --delete, sans force).
pub fn branch_delete_remote(dir: &Path, remote: &str, name: &str) -> Result<String, CoreError> {
    check_name(remote)?;
    check_name(name)?;
    run(dir, &["push", "--delete", remote, name])
}

/// Définit ou retire le suivi d'une branche.
pub fn set_upstream(dir: &Path, branch: &str, upstream: Option<&str>) -> Result<(), CoreError> {
    check_name(branch)?;
    match upstream.map(str::trim).filter(|value| !value.is_empty()) {
        Some(upstream) => {
            check_name(upstream)?;
            run(
                dir,
                &["branch", &format!("--set-upstream-to={upstream}"), branch],
            )
            .map(drop)
        }
        None => run(dir, &["branch", "--unset-upstream", branch]).map(drop),
    }
}

/// Rebase la branche courante sur une autre référence.
pub fn rebase(dir: &Path, onto: &str) -> Result<(), CoreError> {
    let onto = resolve(dir, onto)?;
    run_committing(dir, &["rebase", &onto]).map(drop)
}

/// Nombre de commits d'une branche absents de HEAD (ce que perdrait sa suppression).
pub fn branch_unmerged(dir: &Path, name: &str) -> Result<u32, CoreError> {
    check_name(name)?;
    let text = run(dir, &["rev-list", "--count", name, "--not", "HEAD"])?;
    Ok(text.trim().parse().unwrap_or(0))
}

/// Branches distantes connues (sans origin/HEAD), pour proposer un upstream.
pub fn remote_branches(dir: &Path) -> Result<Vec<String>, CoreError> {
    let text = run(
        dir,
        &["for-each-ref", "--format=%(refname:short)", "refs/remotes"],
    )?;
    Ok(text
        .lines()
        .filter(|line| !line.is_empty() && !line.ends_with("/HEAD"))
        .map(str::to_owned)
        .collect())
}

/// Tag léger ou annoté (message non vide), sur HEAD par défaut.
pub fn tag_create(
    dir: &Path,
    name: &str,
    message: Option<&str>,
    commit: Option<&str>,
) -> Result<(), CoreError> {
    check_name(name)?;
    let message = message.map(str::trim).filter(|value| !value.is_empty());
    let target = commit.map(|commit| resolve(dir, commit)).transpose()?;
    let mut args: Vec<String> = vec!["tag".to_owned()];
    if message.is_some() {
        args.push("-a".to_owned());
    }
    args.push(name.to_owned());
    if let Some(message) = message {
        args.push("-m".to_owned());
        args.push(message.to_owned());
    }
    if let Some(target) = target {
        args.push(target);
    }
    if args.iter().any(|arg| arg == "-a") {
        let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
        run_committing(dir, &borrowed).map(drop)
    } else {
        run_owned(dir, &args).map(drop)
    }
}

/// Tag existant.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TagRow {
    pub name: String,
    /// Commit pointé (tag annoté déplié).
    pub commit: String,
    pub annotated: bool,
    pub message: String,
}

/// Tags locaux, avec le commit qu'ils désignent.
pub fn tags(dir: &Path) -> Result<Vec<TagRow>, CoreError> {
    let format = "--format=%(refname:short)\u{1f}%(objecttype)\u{1f}%(objectname)\u{1f}%(*objectname)\u{1f}%(contents:subject)";
    let text = run(dir, &["for-each-ref", format, "refs/tags"])?;
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\u{1f}').collect();
        if fields.len() < 5 {
            continue;
        }
        let annotated = fields[1] == "tag";
        let commit = if !fields[3].is_empty() {
            fields[3].to_owned()
        } else {
            fields[2].to_owned()
        };
        out.push(TagRow {
            name: fields[0].to_owned(),
            commit,
            annotated,
            message: if annotated {
                fields[4].to_owned()
            } else {
                String::new()
            },
        });
    }
    Ok(out)
}

/// Supprime un tag local.
pub fn tag_delete(dir: &Path, name: &str) -> Result<(), CoreError> {
    check_name(name)?;
    run(dir, &["tag", "-d", name]).map(drop)
}

/// Pousse un tag vers un distant (sans force : un tag divergent est refusé).
pub fn push_tag(dir: &Path, remote: Option<&str>, name: &str) -> Result<String, CoreError> {
    check_name(name)?;
    let remote = remote.unwrap_or("origin");
    check_name(remote)?;
    run(dir, &["push", remote, &format!("refs/tags/{name}")])
}

/// Supprime un tag du dépôt distant.
pub fn delete_remote_tag(dir: &Path, remote: &str, name: &str) -> Result<String, CoreError> {
    check_name(remote)?;
    check_name(name)?;
    run(dir, &["push", remote, &format!(":refs/tags/{name}")])
}

/// Cherry-pick d'un commit ; les conflits sont réglés par git_semantic::operate.
pub fn cherry_pick(dir: &Path, commit: &str) -> Result<(), CoreError> {
    let id = resolve(dir, commit)?;
    run_committing(dir, &["cherry-pick", &id]).map(drop)
}

/// Revert d'un commit (message généré, sans éditeur).
pub fn revert(dir: &Path, commit: &str) -> Result<(), CoreError> {
    let id = resolve(dir, commit)?;
    run_committing(dir, &["revert", "--no-edit", &id]).map(drop)
}

/// Mode d'un git reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

impl ResetMode {
    fn flag(self) -> &'static str {
        match self {
            ResetMode::Soft => "--soft",
            ResetMode::Mixed => "--mixed",
            ResetMode::Hard => "--hard",
        }
    }
}

/// git reset --soft, --mixed ou --hard vers un commit.
pub fn reset(dir: &Path, commit: &str, mode: ResetMode) -> Result<(), CoreError> {
    let id = resolve(dir, commit)?;
    run(dir, &["reset", "--quiet", mode.flag(), &id]).map(drop)
}

/// Un fichier changé par une restauration, avec ses lignes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileStat {
    pub path: String,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
}

/// Ce que ferait un reset ou une annulation : fichiers et lignes perdus ou ramenés.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RestorePreview {
    pub target: String,
    pub short: String,
    pub message: String,
    pub date: f64,
    pub files: Vec<FileStat>,
    pub additions: u32,
    pub deletions: u32,
    /// Commits de HEAD qui ne seraient plus sur la branche.
    pub commits_removed: u32,
    /// Commits du reflog ramenés sur la branche.
    pub commits_restored: u32,
    /// Opération reconnue dans le reflog (commit, merge, reset, rebase…), sinon vide.
    pub operation: String,
}

/// Diff numstat entre une référence et la copie de travail.
fn numstat(dir: &Path, from: &str) -> Result<Vec<FileStat>, CoreError> {
    let out = output(
        dir,
        &[
            "-c",
            "core.quotepath=false",
            "diff",
            "--numstat",
            "-z",
            from,
            "--",
        ],
    )?;
    if !out.status.success() {
        return Err(failed(
            &["diff", "--numstat", "-z", from],
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let fields: Vec<&str> = text.split('\0').collect();
    let mut index = 0usize;
    let mut stats = Vec::new();
    while index < fields.len() {
        let field = fields[index];
        index += 1;
        if field.is_empty() {
            continue;
        }
        let mut parts = field.splitn(3, '\t');
        let added = parts.next().unwrap_or("-");
        let deleted = parts.next().unwrap_or("-");
        let path_part = parts.next().unwrap_or("");
        let path = if path_part.is_empty() {
            // Renommage : ancien chemin puis nouveau, séparés par NUL.
            let _old = fields.get(index).copied().unwrap_or("");
            index += 1;
            let new = fields.get(index).copied().unwrap_or("");
            index += 1;
            new.to_owned()
        } else {
            path_part.to_owned()
        };
        let binary = added == "-" || deleted == "-";
        stats.push(FileStat {
            path,
            additions: added.parse().unwrap_or(0),
            deletions: deleted.parse().unwrap_or(0),
            binary,
        });
    }
    Ok(stats)
}

fn restore_preview_to(
    dir: &Path,
    target: &str,
    operation: &str,
) -> Result<RestorePreview, CoreError> {
    let id = resolve(dir, target)?;
    let info = run(dir, &["log", "-1", "--format=%s\u{1f}%at", &id])?;
    let (message, date) = info
        .split_once('\u{1f}')
        .map(|(message, date)| (message.to_owned(), date.parse().unwrap_or(0.0)))
        .unwrap_or_default();
    let files = numstat(dir, &id)?;
    let additions = files.iter().map(|file| file.additions).sum();
    let deletions = files.iter().map(|file| file.deletions).sum();
    let count = |range: &str| -> u32 {
        run(dir, &["rev-list", "--count", range])
            .ok()
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    };
    Ok(RestorePreview {
        short: id.chars().take(7).collect(),
        commits_removed: count(&format!("{id}..HEAD")),
        commits_restored: count(&format!("HEAD..{id}")),
        target: id,
        message,
        date,
        files,
        additions,
        deletions,
        operation: operation.to_owned(),
    })
}

/// Aperçu de ce que ferait un reset vers un commit (fichiers, lignes, commits).
pub fn reset_preview(dir: &Path, commit: &str) -> Result<RestorePreview, CoreError> {
    let id = resolve(dir, commit)?;
    restore_preview_to(dir, &id, "")
}

/// Entrée du reflog de HEAD.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReflogEntry {
    pub id: String,
    pub short: String,
    /// Sélecteur git (HEAD@{0}, HEAD@{1}…), le plus récent en premier.
    pub selector: String,
    pub message: String,
    /// Date de l'entrée (secondes Unix).
    pub date: f64,
}

/// Dernières entrées du reflog de HEAD, la plus récente en premier.
pub fn reflog(dir: &Path, limit: u32) -> Result<Vec<ReflogEntry>, CoreError> {
    if run(dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 500).to_string();
    let format = "--format=%H\u{1f}%h\u{1f}%gs\u{1f}%gD";
    let out = output(&top(dir), &["reflog", "--date=unix", format, "-n", &limit])?;
    if !out.status.success() {
        return Err(failed(
            &["reflog"],
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut entries = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split('\u{1f}').collect();
        if fields.len() < 4 {
            continue;
        }
        let date = fields[3]
            .rsplit_once("@{")
            .and_then(|(_, rest)| rest.trim_end_matches('}').parse::<f64>().ok())
            .unwrap_or(0.0);
        entries.push(ReflogEntry {
            id: fields[0].to_owned(),
            short: fields[1].to_owned(),
            selector: format!("HEAD@{{{index}}}"),
            message: fields[2].to_owned(),
            date,
        });
    }
    Ok(entries)
}

fn undo_operation(message: &str) -> Option<&'static str> {
    if message.starts_with("rebase") {
        Some("rebase")
    } else if message.starts_with("merge") {
        Some("merge")
    } else if message.starts_with("commit") {
        Some("commit")
    } else if message.starts_with("reset") {
        Some("reset")
    } else if message.starts_with("cherry-pick") {
        Some("cherry-pick")
    } else if message.starts_with("revert") {
        Some("revert")
    } else if message.starts_with("pull") {
        Some("pull")
    } else {
        None
    }
}

/// Rang de l'entrée du reflog à restaurer pour annuler la dernière opération.
fn undo_index(entries: &[ReflogEntry]) -> Option<(usize, &'static str)> {
    let first = entries.first()?;
    let operation = undo_operation(&first.message)?;
    if entries.len() < 2 {
        return None;
    }
    let index = if operation == "rebase" {
        entries
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, entry)| entry.message.starts_with("rebase (start)"))
            .map(|(index, _)| index + 1)
            .unwrap_or(1)
    } else {
        1
    };
    entries.get(index)?;
    Some((index, operation))
}

/// Aperçu de l'annulation de la dernière opération (via le reflog).
pub fn undo_preview(dir: &Path) -> Result<RestorePreview, CoreError> {
    let entries = reflog(dir, 100)?;
    let (index, operation) =
        undo_index(&entries).ok_or_else(|| CoreError::new("git-nothing-to-undo"))?;
    let target = entries[index].id.clone();
    restore_preview_to(dir, &target, operation)
}

fn reset_keep(dir: &Path, target: &str) -> Result<(), CoreError> {
    let target = resolve(dir, target)?;
    run(dir, &["reset", "--keep", &target]).map(drop)
}

/// Annule la dernière opération : git reset --keep sur l'état précédent du reflog.
pub fn undo(dir: &Path) -> Result<(), CoreError> {
    let entries = reflog(dir, 100)?;
    let (index, _) = undo_index(&entries).ok_or_else(|| CoreError::new("git-nothing-to-undo"))?;
    reset_keep(dir, &entries[index].id)
}

/// Aperçu de la restauration d'une entrée du reflog quelconque.
pub fn reflog_preview(dir: &Path, commit: &str) -> Result<RestorePreview, CoreError> {
    let id = resolve(dir, commit)?;
    restore_preview_to(dir, &id, "")
}

/// Ramène la copie de travail et la branche à une entrée du reflog sans perdre
/// les modifications locales (git reset --keep).
pub fn reflog_restore(dir: &Path, commit: &str) -> Result<(), CoreError> {
    reset_keep(dir, commit)
}

// ------------------------------------------------------------ remotes (plan 37)

/// Dépôt distant configuré.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RemoteRow {
    pub name: String,
    pub url: String,
    /// URL de push distincte, si elle a été configurée séparément.
    pub push_url: Option<String>,
}

/// Remotes configurés.
pub fn remotes(dir: &Path) -> Result<Vec<RemoteRow>, CoreError> {
    let names = run(dir, &["remote"])?;
    let mut out = Vec::new();
    for name in names.lines().filter(|line| !line.is_empty()) {
        let url = run(dir, &["remote", "get-url", name])?.trim().to_owned();
        let push = run(dir, &["remote", "get-url", "--push", name])
            .ok()
            .map(|value| value.trim().to_owned());
        out.push(RemoteRow {
            name: name.to_owned(),
            url: url.clone(),
            push_url: push.filter(|value| value != &url),
        });
    }
    Ok(out)
}

/// Ajoute un dépôt distant (HTTPS ou SSH).
pub fn remote_add(dir: &Path, name: &str, url: &str) -> Result<(), CoreError> {
    check_name(name)?;
    check_url(url)?;
    run(dir, &["remote", "add", name, url]).map(drop)
}

/// Modifie l'URL d'un dépôt distant existant.
pub fn remote_set_url(dir: &Path, name: &str, url: &str) -> Result<(), CoreError> {
    check_name(name)?;
    check_url(url)?;
    let previous = run(dir, &["remote", "get-url", name])?;
    let previous_push = run(dir, &["remote", "get-url", "--push", name]).ok();
    run(dir, &["remote", "set-url", name, url])?;
    if previous_push.is_some_and(|push| push != previous) {
        run(dir, &["remote", "set-url", "--push", name, url])?;
    }
    Ok(())
}

/// Supprime un dépôt distant.
pub fn remote_remove(dir: &Path, name: &str) -> Result<(), CoreError> {
    check_name(name)?;
    run(dir, &["remote", "remove", name]).map(drop)
}

/// git fetch, d'un distant ou de tous, avec prune optionnel.
pub fn fetch_prune(dir: &Path, remote: Option<&str>, prune: bool) -> Result<String, CoreError> {
    let mut args: Vec<&str> = vec!["fetch"];
    if remote.is_none() {
        args.push("--all");
    }
    if prune {
        args.push("--prune");
    }
    if let Some(remote) = remote {
        check_name(remote)?;
        args.push(remote);
    }
    run(dir, &args)
}

/// git pull --ff-only : jamais de merge ni de rebase implicite.
pub fn pull_ff_only(dir: &Path, remote: Option<&str>) -> Result<String, CoreError> {
    let mut args: Vec<&str> = vec!["pull", "--ff-only"];
    if let Some(remote) = remote {
        check_name(remote)?;
        args.push(remote);
    }
    run_committing(dir, &args)
}

/// Le seul push forcé de l'API : force-with-lease, qui refuse d'écraser des
/// commits distants inconnus. Aucune variante de forcage simple n'existe.
pub fn push_force_with_lease(dir: &Path, remote: Option<&str>) -> Result<String, CoreError> {
    let mut args: Vec<&str> = vec!["push", "--force-with-lease"];
    if let Some(remote) = remote {
        check_name(remote)?;
        args.push(remote);
        args.push("HEAD");
    }
    run(dir, &args)
}

// ------------------------------------------------------------ stash (plan 37)

/// Entrée de la pile de stash.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct StashRow {
    pub index: u32,
    pub selector: String,
    pub id: String,
    pub message: String,
    pub date: f64,
}

/// Stashes, du plus récent au plus ancien.
pub fn stash_list(dir: &Path) -> Result<Vec<StashRow>, CoreError> {
    let text = run(
        dir,
        &["stash", "list", "--format=%gd\u{1f}%H\u{1f}%gs\u{1f}%at"],
    )?;
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\u{1f}').collect();
        if fields.len() < 4 {
            continue;
        }
        let index = fields[0]
            .trim_start_matches("stash@{")
            .trim_end_matches('}')
            .parse()
            .unwrap_or(0);
        out.push(StashRow {
            index,
            selector: fields[0].to_owned(),
            id: fields[1].to_owned(),
            message: fields[2].to_owned(),
            date: fields[3].parse().unwrap_or(0.0),
        });
    }
    Ok(out)
}

/// git stash push, avec les fichiers non suivis en option.
pub fn stash_push_with(
    dir: &Path,
    message: Option<&str>,
    untracked: bool,
) -> Result<(), CoreError> {
    let mut args: Vec<&str> = vec!["stash", "push", "-q"];
    if untracked {
        args.push("--include-untracked");
    }
    if let Some(message) = message {
        args.push("-m");
        args.push(message);
    }
    run(dir, &args).map(drop)
}

fn stash_selector(index: u32) -> String {
    format!("stash@{{{index}}}")
}

/// Aperçu d'un stash (git stash show -p).
pub fn stash_show(dir: &Path, index: u32) -> Result<String, CoreError> {
    let selector = stash_selector(index);
    let out = output(dir, &["stash", "show", "-p", &selector])?;
    if !out.status.success() {
        return Err(failed(
            &["stash", "show", "-p", &selector],
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// git stash apply sur une entrée précise.
pub fn stash_apply_at(dir: &Path, index: u32) -> Result<(), CoreError> {
    run(dir, &["stash", "apply", "-q", &stash_selector(index)]).map(drop)
}

/// git stash pop sur une entrée précise.
pub fn stash_pop_at(dir: &Path, index: u32) -> Result<(), CoreError> {
    run(dir, &["stash", "pop", "-q", &stash_selector(index)]).map(drop)
}

/// git stash drop sur une entrée précise.
pub fn stash_drop_at(dir: &Path, index: u32) -> Result<(), CoreError> {
    run(dir, &["stash", "drop", "-q", &stash_selector(index)]).map(drop)
}

// ------------------------------------------------------------ .gitignore et extras (plan 37)

/// Contenu de .gitignore à la racine du dépôt (vide s'il n'existe pas).
pub fn read_ignore(dir: &Path) -> Result<String, CoreError> {
    let file = top(dir).join(".gitignore");
    match std::fs::read(&file) {
        Ok(bytes) => String::from_utf8(bytes)
            .map_err(|_| CoreError::new("file-not-utf8").arg("path", ".gitignore")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(io_error(&file, error)),
    }
}

/// Écrit .gitignore à la racine du dépôt.
pub fn write_ignore(dir: &Path, text: &str) -> Result<(), CoreError> {
    let file = top(dir).join(".gitignore");
    std::fs::write(&file, text).map_err(|error| io_error(&file, error))
}

fn io_error(path: &Path, error: std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.to_string_lossy().into_owned())
        .arg("message", error.to_string())
}

/// Signaux que le dépôt utilise git LFS ou des sous-modules : détectés et
/// signalés, pas gérés par u-fetch.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RepoExtras {
    pub lfs: bool,
    pub submodules: Vec<String>,
}

/// Détecte LFS et sous-modules dans le dépôt.
pub fn extras(dir: &Path) -> Result<RepoExtras, CoreError> {
    let top_dir = top(dir);
    let attributes = std::fs::read_to_string(top_dir.join(".gitattributes")).unwrap_or_default();
    let lfs =
        attributes.to_lowercase().contains("filter=lfs") || top_dir.join(".lfsconfig").exists();
    let mut submodules: Vec<String> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(top_dir.join(".gitmodules")) {
        for line in text.lines() {
            let line = line.trim();
            if let Some((key, value)) = line.split_once('=')
                && key.trim() == "path"
            {
                let value = value.trim().trim_matches('"').to_owned();
                if !value.is_empty() && !submodules.contains(&value) {
                    submodules.push(value);
                }
            }
        }
    }
    if let Ok(text) = run(&top_dir, &["ls-files", "--stage"]) {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("160000 ")
                && let Some((_, path)) = rest.split_once('\t')
            {
                let path = path.trim().to_owned();
                if !path.is_empty() && !submodules.contains(&path) {
                    submodules.push(path);
                }
            }
        }
    }
    Ok(RepoExtras { lfs, submodules })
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
    #[test]
    fn overview_log_branches_and_status() {
        let dir = temp("overview");
        repo_with_commit(&dir);
        let log = log(&dir, 10).unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].message, "chore: first");
        assert!(log[0].date > 0.0);
        assert_eq!(log[0].parents.len(), 0);
        let info = overview(&dir).unwrap();
        assert_eq!(info.branch.as_deref(), branch(&dir).as_deref());
        assert_eq!(info.dirty_count, 0);
        assert_eq!(info.last_commit.as_ref().unwrap().id, log[0].id);
        assert!(info.operation.is_none());
        let branches = branches(&dir).unwrap();
        assert!(branches.iter().any(|row| row.current));
        std::fs::write(dir.join("a.txt"), "changed").unwrap();
        let rows = status(&dir).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, "a.txt");
        assert_eq!(rows[0].worktree, "M");
        assert_eq!(overview(&dir).unwrap().dirty_count, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn operations_stage_commit_branch_merge_stash() {
        let dir = temp("operations");
        init(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "1").unwrap();
        commit_all(&dir, "one").unwrap();
        let main = branch(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "2").unwrap();
        let paths = vec!["a.txt".to_owned()];
        stage(&dir, &paths).unwrap();
        assert_eq!(status(&dir).unwrap()[0].index, "M");
        unstage(&dir, &paths).unwrap();
        assert_eq!(status(&dir).unwrap()[0].worktree, "M");
        stage(&dir, &paths).unwrap();
        commit(&dir, "two", false).unwrap();
        assert_eq!(log(&dir, 10).unwrap().len(), 2);
        branch_create(&dir, "feature").unwrap();
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        commit_all(&dir, "three").unwrap();
        switch(&dir, &main).unwrap();
        merge(&dir, "feature", false).unwrap();
        assert_eq!(log(&dir, 10).unwrap().len(), 3);
        std::fs::write(dir.join("a.txt"), "stash").unwrap();
        stash_push(&dir, Some("wip")).unwrap();
        assert!(status(&dir).unwrap().is_empty());
        stash_pop(&dir).unwrap();
        assert!(!status(&dir).unwrap().is_empty());
        discard(&dir, &paths).unwrap();
        assert!(status(&dir).unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn clone_modify_commit_push_cycle() {
        let root = temp("cycle");
        let source = root.join("source");
        repo_with_commit(&source);
        let bare = root.join("bare.git");
        run(&root, &["clone", "--quiet", "--bare", "source", "bare.git"]).unwrap();
        let target = root.join("copy");
        clone(
            &bare.to_string_lossy(),
            &target,
            |_| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        std::fs::write(target.join("b.txt"), "b").unwrap();
        stage(&target, &["b.txt".to_owned()]).unwrap();
        commit(&target, "cycle: b", false).unwrap();
        push(&target, None, true).unwrap();
        assert!(!has_unpushed(&target).unwrap());
        let top = run(&bare, &["log", "-1", "--format=%s"]).unwrap();
        assert_eq!(top, "cycle: b");
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn git_ok(dir: &Path, args: &[&str]) {
        run(dir, args).unwrap();
    }

    #[test]
    fn status_reads_renames_and_stage_works_from_a_subfolder() {
        let dir = temp("rename");
        let sub = dir.join("api");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("old.txt"), "a long enough line\n").unwrap();
        repo_with_commit(&dir);
        git_ok(&dir, &["mv", "api/old.txt", "api/new.txt"]);
        std::fs::write(sub.join("other.txt"), "b").unwrap();
        stage(&sub, &["api/other.txt".to_owned()]).unwrap();
        let rows: Vec<(String, String)> = status(&sub)
            .unwrap()
            .into_iter()
            .map(|row| (row.index, row.path))
            .collect();
        assert_eq!(
            rows,
            [
                ("R".to_owned(), "api/new.txt".to_owned()),
                ("A".to_owned(), "api/other.txt".to_owned()),
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn graph_page_places_a_merge_and_pages_join() {
        let dir = temp("graph");
        repo_with_commit(&dir);
        let main = branch(&dir).unwrap();
        git_ok(&dir, &["switch", "-c", "feature"]);
        std::fs::write(dir.join("f.txt"), "f").unwrap();
        commit_all(&dir, "feat: f").unwrap();
        git_ok(&dir, &["switch", &main]);
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        commit_all(&dir, "feat: b").unwrap();
        merge(&dir, "feature", true).unwrap();
        let page = graph_page(&dir, 0, 50).unwrap();
        assert_eq!(page.commits.len(), 4);
        assert_eq!(page.lanes.len(), 4);
        assert_eq!(page.commits[0].parents.len(), 2, "commit de fusion en tête");
        assert_eq!(page.lanes[0].column, 0);
        assert_eq!(page.lanes[0].width, 2);
        // Une page plus loin se raccorde au même placement.
        let second = graph_page(&dir, 2, 2).unwrap();
        assert_eq!(second.lanes, page.lanes[2..]);
        assert_eq!(second.commits, page.commits[2..]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn commit_diff_lists_files_and_patches() {
        let dir = temp("diff");
        repo_with_commit(&dir);
        let root = log(&dir, 1).unwrap().remove(0);
        let first = commit_diff(&dir, &root.id).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(
            (first[0].path.as_str(), first[0].status.as_str()),
            ("a.txt", "A")
        );
        assert_eq!(first[0].additions, 1);

        std::fs::write(dir.join("a.txt"), "a\nb\n").unwrap();
        std::fs::write(dir.join("é.bin"), [0u8, 1, 2, 255]).unwrap();
        std::fs::write(dir.join("long.txt"), "line\n".repeat(20)).unwrap();
        commit_all(&dir, "feat: more").unwrap();
        git_ok(&dir, &["mv", "long.txt", "renamed.txt"]);
        std::fs::write(dir.join("a.txt"), "b\n").unwrap();
        commit_all(&dir, "refactor: rename").unwrap();

        let head = log(&dir, 1).unwrap().remove(0);
        let files = commit_diff(&dir, &head.id).unwrap();
        let renamed = files.iter().find(|f| f.status == "R").unwrap();
        assert_eq!(renamed.path, "renamed.txt");
        assert_eq!(renamed.old_path.as_deref(), Some("long.txt"));
        let modified = files.iter().find(|f| f.path == "a.txt").unwrap();
        assert_eq!((modified.additions, modified.deletions), (0, 1));
        assert!(modified.patch.contains("-a"));

        let previous = log_page(&dir, 1, 1).unwrap().remove(0);
        let files = commit_diff(&dir, &previous.id).unwrap();
        let binary = files.iter().find(|f| f.path == "é.bin").unwrap();
        assert!(binary.binary);
        assert!(binary.patch.is_empty());
        assert!(commit_diff(&dir, "--output=x").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn overview_works_offline_with_an_unreachable_remote() {
        let dir = temp("offline");
        repo_with_commit(&dir);
        let main = branch(&dir).unwrap();
        // Distant injoignable (port fermé) et suivi configuré à la main.
        git_ok(
            &dir,
            &["remote", "add", "origin", "http://127.0.0.1:9/none.git"],
        );
        let head = run(&dir, &["rev-parse", "HEAD"]).unwrap();
        git_ok(
            &dir,
            &["update-ref", &format!("refs/remotes/origin/{main}"), &head],
        );
        git_ok(
            &dir,
            &["branch", "--set-upstream-to", &format!("origin/{main}")],
        );
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        commit_all(&dir, "feat: b").unwrap();
        let started = std::time::Instant::now();
        let view = overview(&dir).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(view.upstream, Some(format!("origin/{main}")));
        assert_eq!((view.ahead, view.behind), (1, 0));
        // Aucun fetch : pas de FETCH_HEAD, la ref distante n'a pas bougé.
        assert!(!dir.join(".git").join("FETCH_HEAD").exists());
        assert_eq!(
            run(&dir, &["rev-parse", &format!("origin/{main}")]).unwrap(),
            head
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
