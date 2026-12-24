//! Rebase interactif (plan 60) : plan, aperçu et exécution pilotée par une todo list.
//!
//! `git rebase -i` reste le moteur : la sous-commande interne est un petit script
//! qui recopie la todo list fournie (`GIT_SEQUENCE_EDITOR`). Les messages de
//! `reword` sont écrits par un éditeur en file d'attente (`GIT_EDITOR`). L'état
//! nécessaire à `--continue` vit dans `<git-dir>/uf-rebase/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uf_model::CoreError;

use crate::{failed, git, identity, operation, resolve, run, spawn_error};

/// Action d'une ligne de la todo list de rebase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", content = "message", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum TodoAction {
    Pick,
    Squash,
    Fixup,
    /// Nouveau message complet.
    Reword(String),
    Drop,
}

/// Une ligne de la todo list : le commit et l'action à lui appliquer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TodoItem {
    /// Identifiant du commit (abrégeable à l'entrée).
    pub commit: String,
    pub action: TodoAction,
}

/// Un commit qui existera après le rebase : le résultat d'un groupe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RebasePreviewItem {
    /// Premier commit du groupe, celui qui porte le message.
    pub commit: String,
    pub message: String,
    /// Commits absorbés par squash ou fixup, dans l'ordre.
    pub merged: Vec<String>,
}

/// Aperçu du résultat d'un rebase interactif, sans rien exécuter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RebasePreview {
    /// Les commits qui resteront, du plus ancien au plus récent.
    pub commits: Vec<RebasePreviewItem>,
    /// Commits supprimés par `drop`.
    pub dropped: Vec<String>,
}

/// Script exécuté par git comme éditeur de la todo list : copie la nôtre.
const SEQUENCE_SCRIPT: &str = concat!(
    "#!/bin/sh\n",
    "d=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\n",
    "cat \"$d/todo\" > \"$1\"\n",
);

/// Éditeur de message : une file de messages pour les `reword` ; les messages
/// combinés par `squash` sont laissés tels que git les propose.
const MESSAGE_SCRIPT: &str = concat!(
    "#!/bin/sh\n",
    "d=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\n",
    "if grep -q '^# This is a combination of' \"$1\" 2>/dev/null; then\n",
    "  exit 0\n",
    "fi\n",
    "n=$(cat \"$d/next\" 2>/dev/null || echo 0)\n",
    // Un `rebase --continue` rouvre aussi le message du commit en conflit : ne
    // consommer le message en attente que si le sujet est celui du commit à renommer.
    "if [ -f \"$d/msg-$n\" ] && [ -f \"$d/want-$n\" ]; then\n",
    "  first=$(head -n 1 \"$1\" | tr -d '\\r')\n",
    "  want=$(head -n 1 \"$d/want-$n\" | tr -d '\\r')\n",
    "  if [ \"$first\" = \"$want\" ]; then\n",
    "    cat \"$d/msg-$n\" > \"$1\"\n",
    "    echo $((n + 1)) > \"$d/next\"\n",
    "  fi\n",
    "fi\n",
    "exit 0\n",
);

/// Dossier d'état du rebase interactif, dans le dossier git (aucun fichier suivi).
fn state_dir(dir: &Path) -> Option<PathBuf> {
    let git_dir = run(dir, &["rev-parse", "--absolute-git-dir"]).ok()?;
    Some(PathBuf::from(git_dir.trim()).join("uf-rebase"))
}

/// Oublie l'état du rebase interactif (fin, abandon ou nouvelle tentative).
pub(crate) fn cleanup(dir: &Path) {
    if let Some(state) = state_dir(dir) {
        let _ = std::fs::remove_dir_all(state);
    }
}

/// Chemin tel que git le passe au shell : entre guillemets simples.
fn editor_command(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Retire l'habillage d'un message (fins de ligne et espaces de tête).
fn tidy(message: &str) -> String {
    message.trim().to_owned()
}

fn invalid(code: &str, arg: Option<(&str, &str)>) -> CoreError {
    match arg {
        Some((name, value)) => CoreError::new(code).arg(name, value),
        None => CoreError::new(code),
    }
}

/// Vérifie le plan et remplace les noms de commits par leur identifiant complet.
/// Les commits de `base..HEAD` doivent tous y figurer, une seule fois.
fn checked(
    dir: &Path,
    base: &str,
    plan: &[TodoItem],
) -> Result<(String, Vec<(String, TodoAction)>), CoreError> {
    let base = resolve(dir, base)
        .map_err(|_| CoreError::new("git-rebase-unknown-commit").arg("commit", base))?;
    let text = run(dir, &["rev-list", "--reverse", &format!("{base}..HEAD")])?;
    let range: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<(String, TodoAction)> = Vec::new();
    let mut live = false;
    for item in plan {
        let commit = resolve(dir, &item.commit)
            .ok()
            .filter(|commit| range.contains(&commit.as_str()))
            .ok_or_else(|| invalid("git-rebase-unknown-commit", Some(("commit", &item.commit))))?;
        if seen.contains(&commit) {
            return Err(invalid(
                "git-rebase-duplicate-commit",
                Some(("commit", &commit)),
            ));
        }
        seen.push(commit.clone());
        match &item.action {
            TodoAction::Squash | TodoAction::Fixup if !live => {
                return Err(CoreError::new("git-rebase-squash-first"));
            }
            TodoAction::Reword(message) if message.trim().is_empty() => {
                return Err(invalid(
                    "git-rebase-empty-message",
                    Some(("commit", &commit)),
                ));
            }
            _ => {}
        }
        if !matches!(item.action, TodoAction::Drop) {
            live = true;
        }
        out.push((commit, item.action.clone()));
    }
    if out.len() != range.len() {
        return Err(CoreError::new("git-rebase-incomplete"));
    }
    Ok((base, out))
}

/// Commits de `base..HEAD`, du plus ancien au plus récent, tous en `pick`.
pub fn rebase_plan(dir: &Path, base: &str) -> Result<Vec<TodoItem>, CoreError> {
    let base = resolve(dir, base)
        .map_err(|_| CoreError::new("git-rebase-unknown-commit").arg("commit", base))?;
    let text = run(dir, &["rev-list", "--reverse", &format!("{base}..HEAD")])?;
    Ok(text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|commit| TodoItem {
            commit: commit.to_owned(),
            action: TodoAction::Pick,
        })
        .collect())
}

fn messages(dir: &Path, commits: &[String]) -> Result<HashMap<String, String>, CoreError> {
    if commits.is_empty() {
        return Ok(HashMap::new());
    }
    let mut args: Vec<String> = vec![
        "log".to_owned(),
        "--no-walk=unsorted".to_owned(),
        "--format=%H\u{1f}%B\u{1e}".to_owned(),
    ];
    args.extend(commits.iter().cloned());
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let text = run(dir, &borrowed)?;
    let mut out = HashMap::new();
    for record in text.split('\u{1e}') {
        let Some((id, body)) = record.trim_start().split_once('\u{1f}') else {
            continue;
        };
        out.insert(id.trim().to_owned(), tidy(body));
    }
    Ok(out)
}

/// Résultat prévu du plan : commits restants, messages finaux, commits absorbés.
/// Ne touche pas au dépôt : c'est le gestionnaire qui choisit ensuite d'exécuter.
pub fn rebase_preview(
    dir: &Path,
    base: &str,
    plan: &[TodoItem],
) -> Result<RebasePreview, CoreError> {
    let (_, items) = checked(dir, base, plan)?;
    let originals = messages(
        dir,
        &items.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
    )?;
    let mut commits: Vec<RebasePreviewItem> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    let mut current: Option<usize> = None;
    for (commit, action) in items {
        let original = originals.get(&commit).cloned().unwrap_or_default();
        match action {
            TodoAction::Drop => dropped.push(commit),
            TodoAction::Pick => {
                commits.push(RebasePreviewItem {
                    commit,
                    message: original,
                    merged: Vec::new(),
                });
                current = Some(commits.len() - 1);
            }
            TodoAction::Reword(message) => {
                commits.push(RebasePreviewItem {
                    commit,
                    message: tidy(&message),
                    merged: Vec::new(),
                });
                current = Some(commits.len() - 1);
            }
            TodoAction::Squash => {
                let at = current.ok_or_else(|| CoreError::new("git-rebase-squash-first"))?;
                let item = &mut commits[at];
                item.message = format!("{}\n\n{}", item.message.trim_end(), original.trim());
                item.merged.push(commit);
            }
            TodoAction::Fixup => {
                let at = current.ok_or_else(|| CoreError::new("git-rebase-squash-first"))?;
                commits[at].merged.push(commit);
            }
        }
    }
    Ok(RebasePreview { commits, dropped })
}

fn todo_text(items: &[(String, TodoAction)]) -> String {
    let mut out = String::new();
    for (commit, action) in items {
        let name = match action {
            TodoAction::Pick => "pick",
            TodoAction::Squash => "squash",
            TodoAction::Fixup => "fixup",
            TodoAction::Reword(_) => "reword",
            TodoAction::Drop => "drop",
        };
        out.push_str(&format!("{name} {commit}\n"));
    }
    out
}

/// Écrit un fichier de l'état du rebase.
fn write(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    std::fs::write(path, bytes).map_err(|e| failed(&["rebase", "--interactive"], e.to_string()))
}

#[cfg(unix)]
fn executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut permissions = meta.permissions();
        permissions.set_mode(0o755);
        let _ = std::fs::set_permissions(path, permissions);
    }
}

#[cfg(not(unix))]
fn executable(_path: &Path) {}

/// Construit l'environnement qui pilote les éditeurs de git.
fn editor_env(cmd: &mut std::process::Command, state: &Path) {
    cmd.env(
        "GIT_SEQUENCE_EDITOR",
        editor_command(&state.join("sequence-editor.sh")),
    );
    cmd.env(
        "GIT_EDITOR",
        editor_command(&state.join("message-editor.sh")),
    );
}

/// Lance `git rebase --continue` avec l'éditeur de messages du plan si le rebase
/// interactif est en pause ; nettoie l'état une fois le rebase terminé.
pub(crate) fn continue_rebase(dir: &Path) -> Result<(), CoreError> {
    let state = state_dir(dir).filter(|state| state.join("message-editor.sh").exists());
    let result = match state.as_deref() {
        Some(state) => {
            let mut args = identity(dir)?;
            args.extend(["rebase".to_owned(), "--continue".to_owned()]);
            let mut cmd = git(dir);
            cmd.args(&args);
            cmd.env(
                "GIT_EDITOR",
                editor_command(&state.join("message-editor.sh")),
            );
            let out = cmd
                .output()
                .map_err(|e| spawn_error(&["rebase", "--continue"], e))?;
            if out.status.success() {
                Ok(())
            } else {
                Err(failed(
                    &["rebase", "--continue"],
                    String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                ))
            }
        }
        None => crate::run_committing(dir, &["rebase", "--continue"]).map(drop),
    };
    if result.is_ok() && operation(dir).is_none() {
        cleanup(dir);
    }
    result
}

/// Exécute le rebase interactif décrit par `plan` sur `base`.
///
/// Un conflit laisse git en pleine opération et renvoie `git-failed` ;
/// `operation(dir) == Some("rebase")` et `unmerged(dir)` disent quoi résoudre,
/// puis [`crate::proceed`] (`--continue`) ou [`crate::abort`] terminent le travail.
pub fn rebase_interactive(dir: &Path, base: &str, plan: &[TodoItem]) -> Result<(), CoreError> {
    if operation(dir).is_some() {
        return Err(CoreError::new("git-rebase-in-progress"));
    }
    let (base, items) = checked(dir, base, plan)?;
    let state = state_dir(dir).ok_or_else(|| failed(&["rebase", "--interactive"], "git dir"))?;
    let _ = std::fs::remove_dir_all(&state);
    std::fs::create_dir_all(&state)
        .map_err(|e| failed(&["rebase", "--interactive"], e.to_string()))?;
    write(&state.join("todo"), todo_text(&items).as_bytes())?;
    write(
        &state.join("sequence-editor.sh"),
        SEQUENCE_SCRIPT.as_bytes(),
    )?;
    write(&state.join("message-editor.sh"), MESSAGE_SCRIPT.as_bytes())?;
    executable(&state.join("sequence-editor.sh"));
    executable(&state.join("message-editor.sh"));
    let originals = messages(
        dir,
        &items
            .iter()
            .map(|(commit, _)| commit.clone())
            .collect::<Vec<_>>(),
    )?;
    let mut next = 0;
    for (commit, action) in &items {
        if let TodoAction::Reword(message) = action {
            write(&state.join(format!("msg-{next}")), message.as_bytes())?;
            let want = originals.get(commit).map(String::as_str).unwrap_or("");
            write(&state.join(format!("want-{next}")), want.as_bytes())?;
            next += 1;
        }
    }
    write(&state.join("next"), b"0")?;
    let mut args = identity(dir)?;
    args.extend([
        "rebase".to_owned(),
        "--interactive".to_owned(),
        "--no-autosquash".to_owned(),
        base.clone(),
    ]);
    let mut cmd = git(dir);
    cmd.args(&args);
    editor_env(&mut cmd, &state);
    let out = cmd
        .output()
        .map_err(|e| spawn_error(&["rebase", "--interactive"], e))?;
    if out.status.success() {
        if operation(dir).is_none() {
            cleanup(dir);
        }
        return Ok(());
    }
    let message = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if operation(dir).is_none() {
        cleanup(dir);
    }
    Err(failed(&["rebase", "--interactive", &base], message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_quote_les_chemins() {
        assert_eq!(editor_command(Path::new("/a b/ed.sh")), "'/a b/ed.sh'");
    }
}
