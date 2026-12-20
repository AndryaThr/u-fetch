//! Spike git (ADR-05) : lectures en process avec gix (status, diff, log),
//! opérations réseau par le CLI `git` (credential helpers, SSH, hooks).

use std::path::Path;
use std::process::Command;

/// Une entrée de l'historique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub id: String,
    pub summary: String,
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Les `limit` premiers commits depuis HEAD (premier écran de l'historique).
pub fn log(repo: &Path, limit: usize) -> Result<Vec<LogEntry>> {
    let repo = gix::open(repo)?;
    let head = repo.head_id()?;
    let mut out = Vec::new();
    for info in repo.rev_walk([head.detach()]).all()?.take(limit) {
        let info = info?;
        let commit = info.object()?;
        out.push(LogEntry {
            id: info.id.to_string(),
            summary: commit.message()?.summary().to_string(),
        });
    }
    Ok(out)
}

/// Nombre total de commits accessibles depuis HEAD.
pub fn count_commits(repo: &Path) -> Result<usize> {
    let repo = gix::open(repo)?;
    let head = repo.head_id()?;
    let mut n = 0;
    for info in repo.rev_walk([head.detach()]).all()? {
        info?;
        n += 1;
    }
    Ok(n)
}

/// Chemins modifiés dans l'arbre de travail par rapport à l'index et à HEAD.
pub fn status(repo: &Path) -> Result<Vec<String>> {
    let repo = gix::open(repo)?;
    let mut out = Vec::new();
    for item in repo.status(gix::progress::Discard)?.into_iter(None)? {
        out.push(item?.location().to_string());
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Chemins changés entre deux commits (diff d'arbres).
pub fn diff(repo: &Path, from: &str, to: &str) -> Result<Vec<String>> {
    let repo = gix::open(repo)?;
    let tree = |rev: &str| -> Result<gix::Tree<'_>> {
        Ok(repo.rev_parse_single(rev)?.object()?.peel_to_tree()?)
    };
    let (old, new) = (tree(from)?, tree(to)?);
    let mut out = Vec::new();
    for change in repo.diff_tree_to_tree(Some(&old), Some(&new), None)? {
        if !change.entry_mode().is_tree() {
            out.push(change.location().to_string());
        }
    }
    out.sort();
    Ok(out)
}

/// Commande `git` (réseau, opérations complexes), sans configuration globale parasite.
pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=u-fetch",
            "-c",
            "user.email=spike@u-fetch.invalid",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?} : {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Génère un dépôt de `commits` commits linéaires avec `git fast-import`
/// (dépôt de banc : historique de 100 000 commits).
pub fn generate_repo(dir: &Path, commits: usize) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    git(dir, &["init", "-q"])?;
    let mut child = Command::new("git")
        .args(["fast-import", "--quiet"])
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    {
        let mut stdin = std::io::BufWriter::new(child.stdin.take().expect("stdin"));
        for i in 0..commits {
            let content =
                format!("format: 1\nid: R{i:025}\nname: requête {i}\nmethod: GET\nurl: /r/{i}\n");
            let message = format!("feat: requête {i}");
            write!(
                stdin,
                "commit refs/heads/main\nmark :{}\ncommitter u-fetch <bench@u-fetch.invalid> {} +0000\ndata {}\n{}\n",
                i + 1,
                1_700_000_000 + i,
                message.len(),
                message
            )?;
            if i > 0 {
                writeln!(stdin, "from :{i}")?;
            }
            let path = format!("collection/r{}.req.yaml", i % 1000);
            writeln!(
                stdin,
                "M 100644 inline {path}\ndata {}\n{content}",
                content.len()
            )?;
        }
    }
    if !child.wait()?.success() {
        return Err("git fast-import a échoué".into());
    }
    git(dir, &["reset", "-q", "--hard", "main"])?;
    Ok(())
}
