//! Notes d'équipe (plan 79) : lecture, écriture, auteur et date d'après git.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::collection::FORMAT;
use uf_model::node::Map;
use uf_model::note::Note;
use uf_store::collection::{read_file, save as save_file};
use uf_store::file::{Item, ItemFile, Kind};
use uf_store::storage::Storage;

use crate::collections::new_id;
use crate::tree::Tree;

const DIR: &str = "notes";
const EXTENSION: &str = ".note.yaml";

/// Ce que l'arbre dit d'une note, sans git : compteurs et nouveautés.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NoteHead {
    pub id: String,
    pub item: Option<String>,
    pub reply_to: Option<String>,
    pub resolved: bool,
}

impl NoteHead {
    pub(crate) fn of(item: &Item) -> Option<Self> {
        match item {
            Item::Note(note) => Some(Self {
                id: note.id.clone(),
                item: note.item.clone(),
                reply_to: note.reply_to.clone(),
                resolved: note.resolved,
            }),
            _ => None,
        }
    }
}

/// Où en est une note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum NoteState {
    /// Dans un commit, sans modification depuis.
    Shared,
    /// Pas encore commitée, ou modifiée depuis.
    Pending,
    /// La collection n'est pas dans un dépôt git.
    Local,
}

/// Note affichée.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NoteView {
    pub id: String,
    pub item: Option<String>,
    pub field: Option<String>,
    pub reply_to: Option<String>,
    pub resolved: bool,
    pub text: String,
    /// Auteur et date (secondes Unix) du commit qui a ajouté la note.
    pub author: Option<String>,
    pub date: Option<f64>,
    pub state: NoteState,
}

/// Note écrite par l'interface. Sans `id`, c'est une nouvelle note.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NoteEdit {
    pub id: Option<String>,
    pub item: Option<String>,
    pub field: Option<String>,
    pub reply_to: Option<String>,
    pub resolved: bool,
    pub text: String,
}

/// Chemin d'une note ; un identifiant venu de l'interface ne sort pas du dossier.
fn path_of(id: &str) -> Result<String, CoreError> {
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(CoreError::new("item-unknown").arg("path", id));
    }
    Ok(format!("{DIR}/{id}{EXTENSION}"))
}

fn read(storage: &dyn Storage, path: &str) -> Result<(Note, ItemFile), CoreError> {
    let file = read_file(storage, path)?;
    match &file.item {
        Item::Note(note) => Ok((note.clone(), file)),
        _ => Err(CoreError::new("item-unknown").arg("path", path)),
    }
}

/// Notes de la collection, de la plus ancienne à la plus récente (ordre des `id`).
/// Un fichier illisible est laissé de côté : l'arbre le signale déjà.
pub fn list(tree: &Tree) -> Result<Vec<NoteView>, CoreError> {
    let storage = tree.storage();
    let mut notes: Vec<(String, Note)> = storage
        .list(DIR)
        .unwrap_or_default()
        .into_iter()
        .filter(|path| Kind::of(path) == Some(Kind::Note))
        .filter_map(|path| read(storage, &path).ok().map(|(note, _)| (path, note)))
        .collect();
    notes.sort_by(|(_, a), (_, b)| a.id.cmp(&b.id));
    if notes.is_empty() {
        return Ok(Vec::new());
    }
    let repository = uf_git::toplevel(tree.root()).is_some();
    let (added, changed): (HashMap<_, _>, HashSet<_>) = if repository {
        (
            uf_git::added(tree.root(), DIR)?,
            uf_git::changed(tree.root(), DIR)?.into_iter().collect(),
        )
    } else {
        Default::default()
    };
    Ok(notes
        .into_iter()
        .map(|(path, note)| {
            let commit = added.get(&path);
            NoteView {
                id: note.id,
                item: note.item,
                field: note.field,
                reply_to: note.reply_to,
                resolved: note.resolved,
                text: note.text,
                author: commit.map(|(author, _)| author.clone()),
                date: commit.map(|(_, date)| *date as f64),
                state: match (repository, commit) {
                    (false, _) => NoteState::Local,
                    (true, Some(_)) if !changed.contains(&path) => NoteState::Shared,
                    _ => NoteState::Pending,
                },
            }
        })
        .collect())
}

/// Écrit une note et renvoie son identifiant. Une note existante garde sa cible, ses
/// commentaires de tête et ses clés inconnues.
pub fn save(tree: &Tree, edit: NoteEdit) -> Result<String, CoreError> {
    if edit.text.trim().is_empty() {
        return Err(CoreError::new("note-empty"));
    }
    let storage = tree.storage();
    if let Some(id) = edit.id {
        let path = path_of(&id)?;
        let (note, _) = read(storage, &path)?;
        let note = Note {
            text: edit.text,
            resolved: edit.resolved,
            ..note
        };
        tree.save_item(&path, Item::Note(note))?;
        return Ok(id);
    }
    if let Some(parent) = &edit.reply_to {
        read(storage, &path_of(parent)?)?;
    }
    let id = new_id();
    let file = ItemFile {
        header: String::new(),
        item: Item::Note(Note {
            format: FORMAT,
            id: id.clone(),
            item: edit.item,
            field: edit.field,
            reply_to: edit.reply_to,
            resolved: edit.resolved,
            text: edit.text,
            extra: Map::new(),
        }),
        read_only: None,
    };
    save_file(storage, &path_of(&id)?, &file)?;
    tree.reconcile()?;
    Ok(id)
}

/// Supprime une note et ses réponses.
pub fn delete(tree: &Tree, id: &str) -> Result<(), CoreError> {
    let storage = tree.storage();
    let path = path_of(id)?;
    read(storage, &path)?;
    let replies = storage.list(DIR).unwrap_or_default();
    for path in replies.into_iter().filter(|candidate| {
        Kind::of(candidate) == Some(Kind::Note)
            && read(storage, candidate).is_ok_and(|(note, _)| note.reply_to.as_deref() == Some(id))
    }) {
        remove(storage, &path)?;
    }
    remove(storage, &path)?;
    tree.reconcile().map(drop)
}

fn remove(storage: &dyn Storage, path: &str) -> Result<(), CoreError> {
    storage.remove(path).map_err(|e| {
        CoreError::new("io")
            .arg("path", path)
            .arg("message", e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("uf-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn collection(dir: &Path) {
        std::fs::create_dir_all(dir.join("collection")).unwrap();
        std::fs::write(dir.join("ufetch.yaml"), "format: 1\nid: C\nname: C\n").unwrap();
    }

    fn open(dir: &Path) -> Tree {
        let tree = Tree::open(dir);
        tree.reconcile().unwrap();
        tree
    }

    fn note(text: &str) -> NoteEdit {
        NoteEdit {
            item: Some("R1".into()),
            text: text.into(),
            ..NoteEdit::default()
        }
    }

    #[test]
    fn notes_live_in_their_own_files() {
        let dir = temp("files");
        collection(&dir);
        let tree = open(&dir);
        let id = save(&tree, note("Pourquoi **404** ?\n\n- a")).unwrap();
        let reply = NoteEdit {
            reply_to: Some(id.clone()),
            ..note("Corrigé")
        };
        let reply = save(&tree, reply).unwrap();
        let notes = list(&tree).unwrap();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].text, "Pourquoi **404** ?\n\n- a");
        assert_eq!(notes[0].state, NoteState::Local);
        assert_eq!(notes[1].reply_to.as_deref(), Some(id.as_str()));
        assert_eq!(tree.snapshot().notes.len(), 2);

        // Résoudre ne touche ni la cible, ni une clé écrite par une version future.
        let path = dir.join(path_of(&id).unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("# lu\n{text}later: 1\n")).unwrap();
        let resolved = NoteEdit {
            id: Some(id.clone()),
            resolved: true,
            text: "Pourquoi ?".into(),
            ..NoteEdit::default()
        };
        save(&tree, resolved).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with("# lu\n") && text.contains("item: R1"),
            "{text}"
        );
        assert!(text.contains("later: 1") && text.contains("resolved: true"));

        // Le cache ne garde pas les notes : un arbre rouvert les relit.
        tree.close();
        let tree = open(&dir);
        assert!(tree.snapshot().notes.iter().any(|n| n.resolved));

        assert_eq!(save(&tree, note("  ")).unwrap_err().code, "note-empty");
        assert_eq!(delete(&tree, "../ufetch").unwrap_err().code, "item-unknown");
        delete(&tree, &id).unwrap();
        assert!(!dir.join(path_of(&reply).unwrap()).exists());
        assert!(tree.snapshot().notes.is_empty());
        tree.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_clones_share_their_notes_without_conflict() {
        let base = temp("clones");
        let (ana, bob) = (base.join("ana"), base.join("bob"));
        let git = |dir: &Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
                .unwrap();
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "git {args:?} : {error}");
        };
        std::fs::create_dir_all(&base).unwrap();
        git(
            &base,
            &["init", "--quiet", "--bare", "-b", "main", "origin"],
        );
        let setup = |dir: &Path, name: &str| {
            git(
                &base,
                &["clone", "--quiet", "origin", dir.to_str().unwrap()],
            );
            git(dir, &["config", "user.name", name]);
            git(dir, &["config", "user.email", "dev@example.com"]);
            git(dir, &["config", "commit.gpgsign", "false"]);
        };
        setup(&ana, "Ana");
        git(&ana, &["checkout", "--quiet", "-B", "main"]);
        collection(&ana);
        git(&ana, &["add", "ufetch.yaml"]);
        git(&ana, &["commit", "--quiet", "-m", "init"]);
        git(&ana, &["push", "--quiet", "-u", "origin", "main"]);
        setup(&bob, "Bob");

        for (dir, text) in [(&ana, "note d'Ana"), (&bob, "note de Bob")] {
            let tree = open(dir);
            save(&tree, note(text)).unwrap();
            assert_eq!(list(&tree).unwrap()[0].state, NoteState::Pending);
            tree.close();
            git(dir, &["add", "notes"]);
            git(dir, &["commit", "--quiet", "-m", "note"]);
        }
        git(&ana, &["push", "--quiet"]);
        git(&bob, &["pull", "--quiet", "--no-rebase", "--no-edit"]);
        git(&bob, &["push", "--quiet"]);
        git(&ana, &["pull", "--quiet", "--no-rebase", "--no-edit"]);
        for dir in [&ana, &bob] {
            let tree = open(dir);
            let mut seen: Vec<_> = list(&tree)
                .unwrap()
                .into_iter()
                .map(|n| (n.author.unwrap(), n.text, n.state, n.date.is_some()))
                .collect();
            seen.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(
                seen,
                [
                    ("Ana".into(), "note d'Ana".into(), NoteState::Shared, true),
                    ("Bob".into(), "note de Bob".into(), NoteState::Shared, true),
                ]
            );
            assert_eq!(uf_git::people(dir).unwrap().len(), 2);
            tree.close();
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
