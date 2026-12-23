//! `ufetch settings` et `ufetch collections`.

use std::path::{Path, PathBuf};

use uf_core::CoreError;
use uf_core::collections::{
    CollectionInfo, Collections, ItemKind, ItemRef, Progress, expand_home, free_dir, repo_name,
};
use uf_core::settings::{self, Layer, SCHEMA, SettingsFiles, SettingsStore};
use uf_model::node::Node;

use super::write;
use crate::Stop;
use crate::args::{CollectionsAction, Scope, ScopeArgs, SettingsAction};
use crate::profile::closest;
use crate::session;
use crate::ui::{Tone, Ui};

/// Paramètres lus et fichier modifié par `--scope`.
struct Settings {
    store: SettingsStore,
    layer: Layer,
    file: PathBuf,
}

fn open(at: &ScopeArgs) -> Result<Settings, CoreError> {
    let store = SettingsStore::new(SettingsFiles::system());
    match at.scope {
        Scope::User => Ok(Settings {
            layer: Layer::User,
            file: store.user_file().to_path_buf(),
            store,
        }),
        Scope::Collection => {
            let root = session::root(&at.collection, &session::collections()?)?;
            store.set_collection(Some(root.clone()));
            Ok(Settings {
                layer: Layer::Collection,
                file: root.join("ufetch.yaml"),
                store,
            })
        }
    }
}

/// `(chemin, valeur)` de chaque paramètre ; une liste ne se découpe pas.
fn flatten(value: &serde_json::Value, path: &str, out: &mut Vec<(String, String)>) {
    if let serde_json::Value::Object(map) = value {
        for (key, value) in map {
            let path = if path.is_empty() {
                key.clone()
            } else {
                format!("{path}.{key}")
            };
            flatten(value, &path, out);
        }
    } else {
        let text = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        out.push((path.to_owned(), text));
    }
}

/// Chemins de tous les paramètres, d'après leur schéma.
fn known_keys() -> Vec<String> {
    fn walk(root: &serde_json::Value, node: &serde_json::Value, path: &str, out: &mut Vec<String>) {
        if !path.is_empty() {
            out.push(path.to_owned());
        }
        let target = node["$ref"].as_str().and_then(|r| r.strip_prefix('#'));
        let node = target.and_then(|at| root.pointer(at)).unwrap_or(node);
        for (key, value) in node["properties"].as_object().into_iter().flatten() {
            let dot = if path.is_empty() { "" } else { "." };
            walk(root, value, &format!("{path}{dot}{key}"), out);
        }
    }
    let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    let mut out = Vec::new();
    walk(&schema, &schema, "", &mut out);
    out
}

fn check_key(key: &str) -> Result<(), Stop> {
    let keys = known_keys();
    if keys.iter().any(|known| known == key) {
        return Ok(());
    }
    let near = closest(key, keys.iter().map(String::as_str));
    Err(Stop::usage(
        CoreError::new("cli-setting-unknown")
            .arg("key", key)
            .arg("suggestion", near.unwrap_or("none")),
    ))
}

pub fn settings(ui: &Ui, action: &SettingsAction) -> Result<(), Stop> {
    match action {
        SettingsAction::List(at) => {
            let effective = open(at)?.store.resolve().effective();
            ui.data(&effective.value);
            let mut rows = Vec::new();
            flatten(&effective.value.0, "", &mut rows);
            for (key, value) in rows {
                ui.line(&format!("{} = {value}", ui.paint(Tone::Strong, &key)));
            }
            for warning in &effective.warnings {
                ui.note(&ui.words.error(warning));
            }
        }
        SettingsAction::Get { key, at } => {
            check_key(key)?;
            let effective = open(at)?.store.resolve().effective();
            let pointer = format!("/{}", key.replace('.', "/"));
            let value = effective.value.0.pointer(&pointer);
            let value = value.cloned().unwrap_or(serde_json::Value::Null);
            ui.data(&value);
            ui.line(&match &value {
                serde_json::Value::Null => String::new(),
                serde_json::Value::String(text) => text.clone(),
                value => value.to_string(),
            });
        }
        SettingsAction::Set { key, value, at } => {
            check_key(key)?;
            let node = serde_json::from_str(value)
                .map_or_else(|_| Node::plain(value.clone()), |v| settings::from_json(&v));
            let settings = open(at)?;
            settings
                .store
                .set(settings.layer, key, node)
                .map_err(Stop::usage)?;
            changed(ui, "setting-set", key, &settings.file);
        }
        SettingsAction::Reset { key, at } => {
            if let Some(key) = key {
                check_key(key)?;
            }
            let settings = open(at)?;
            settings.store.reset(settings.layer, key.as_deref())?;
            let (id, key) = match key {
                Some(key) => ("setting-reset", key.as_str()),
                None => ("settings-reset", ""),
            };
            changed(ui, id, key, &settings.file);
        }
        SettingsAction::Edit(at) => {
            let settings = open(at)?;
            if !settings.file.exists() {
                write(&settings.file, b"")?;
            }
            edit(&settings.file)?;
            if let Some(warning) = settings.store.resolve().warnings.into_iter().next() {
                return Err(warning.into());
            }
        }
        SettingsAction::Path(at) => {
            let file = open(at)?.file.display().to_string();
            ui.data(&file);
            ui.line(&file);
        }
    }
    Ok(())
}

fn changed(ui: &Ui, id: &str, key: &str, file: &Path) {
    let file = file.display().to_string();
    ui.line(&ui.text(id, &[("key", key), ("file", &file)]));
    ui.data(&serde_json::json!({ "key": key, "file": file }));
}

/// Ouvre `file` dans `$VISUAL`, `$EDITOR`, ou l'éditeur du système.
pub(super) fn edit(file: &Path) -> Result<(), CoreError> {
    let editor = ["VISUAL", "EDITOR"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.trim().is_empty()))
        .unwrap_or_else(|| if cfg!(windows) { "notepad" } else { "vi" }.into());
    let failed = |message: String| {
        CoreError::new("cli-editor-failed")
            .arg("editor", editor.as_str())
            .arg("message", message)
    };
    // `code --wait` : des options peuvent suivre le programme.
    let whole = Path::new(&editor).is_file().then_some(editor.as_str());
    let mut words = whole
        .into_iter()
        .chain(editor.split_whitespace().filter(|_| whole.is_none()));
    let status = std::process::Command::new(words.next().unwrap_or_default())
        .args(words)
        .arg(file)
        .status()
        .map_err(|error| failed(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(failed(status.to_string()))
    }
}

/// Collection connue, par nom, identifiant ou dossier.
fn known(collections: &Collections, name: &str) -> Result<CollectionInfo, CoreError> {
    let list = collections.list()?;
    let mut found = list
        .iter()
        .filter(|c| c.row.id == name || c.row.name.to_lowercase() == name.to_lowercase());
    match (found.next(), found.next()) {
        (Some(_), Some(_)) => {
            return Err(CoreError::new("cli-collection-ambiguous").arg("name", name));
        }
        (Some(row), None) => return Ok(row.clone()),
        _ => {}
    }
    let path = std::path::absolute(expand_home(name)).unwrap_or_default();
    let near = closest(name, list.iter().map(|c| c.row.name.as_str())).unwrap_or("none");
    let missing = CoreError::new("cli-target-unknown")
        .arg("target", name)
        .arg("suggestion", near);
    list.into_iter()
        .find(|c| Path::new(&c.row.path) == path)
        .ok_or(missing)
}

fn said(ui: &Ui, id: &str, info: &CollectionInfo) {
    ui.line(&ui.text(id, &[("name", &info.row.name), ("path", &info.row.path)]));
    ui.data(info);
}

fn progress(ui: &Ui, name: &str, last: &mut String, step: &Progress) {
    if step.phase != *last {
        last.clone_from(&step.phase);
        ui.note(&format!("{name}: {}", step.phase));
    }
}

/// Dossier demandé, sinon un nouveau dossier `name` ici.
fn target_dir(directory: Option<&PathBuf>, name: &str) -> Result<PathBuf, CoreError> {
    let dir = match directory {
        Some(dir) => expand_home(&dir.to_string_lossy()),
        None => free_dir(&std::env::current_dir().unwrap_or_default(), name),
    };
    std::path::absolute(&dir).map_err(|error| super::io_error(&dir, &error))
}

pub fn collections(ui: &Ui, action: &CollectionsAction) -> Result<(), Stop> {
    // Pas de repli en mémoire ici : la liste est l'objet de la commande.
    let all = Collections::open_global()?;
    match action {
        CollectionsAction::List => {
            let list = all.list()?;
            ui.data(&list);
            for info in &list {
                let star = if info.favorite { "★" } else { " " };
                let missing = if info.missing {
                    format!("  {}", ui.paint(Tone::Bad, &ui.text("missing", &[])))
                } else {
                    String::new()
                };
                let tags: String = info
                    .row
                    .tags
                    .iter()
                    .map(|tag| format!("  #{tag}"))
                    .collect();
                let name = ui.paint(Tone::Strong, &info.row.name);
                ui.line(&format!("{star} {name}  {}{tags}{missing}", info.row.path));
            }
            if list.is_empty() {
                ui.note(&ui.text("collections-empty", &[]));
            }
        }
        CollectionsAction::Add { directory } => {
            let added = all.add(&target_dir(Some(directory), "")?)?;
            for warning in &added.warnings {
                ui.note(&ui.words.error(warning));
            }
            said(ui, "collection-added", &added.collection);
        }
        CollectionsAction::New { name, directory } => {
            let added = all.create(&target_dir(directory.as_ref(), name)?, name)?;
            said(ui, "collection-created", &added.collection);
        }
        CollectionsAction::Clone { url, directory } => {
            let name = repo_name(url);
            let dir = target_dir(directory.as_ref(), &name)?;
            let mut last = String::new();
            let cancel = session::interruption();
            let added = all.clone(url, &dir, |p| progress(ui, &name, &mut last, &p), &cancel);
            said(ui, "collection-added", &interrupted(added)?.collection);
        }
        CollectionsAction::Remove { name, delete_files } => {
            let info = known(&all, &name.collection)?;
            if *delete_files && all.has_unpushed(&info.row.id)? {
                return Err(CoreError::new("cli-collection-unpushed")
                    .arg("name", info.row.name)
                    .arg("path", info.row.path)
                    .into());
            }
            all.remove(&info.row.id, *delete_files)?;
            let id = if *delete_files {
                "collection-deleted"
            } else {
                "collection-removed"
            };
            said(ui, id, &info);
        }
        CollectionsAction::Fav(name) => favorite(ui, &all, &name.collection, true)?,
        CollectionsAction::Unfav(name) => favorite(ui, &all, &name.collection, false)?,
        CollectionsAction::Trust(name) => {
            let info = known(&all, &name.collection)?;
            said(
                ui,
                "collection-trusted",
                &all.set_trusted(&info.row.id, true)?,
            );
        }
        CollectionsAction::Untrust(name) => {
            let info = known(&all, &name.collection)?;
            let info = all.set_trusted(&info.row.id, false)?;
            said(ui, "collection-untrusted", &info);
        }
        CollectionsAction::Tag { name, tags } => {
            let row = known(&all, &name.collection)?.row;
            let info = all.set(&row.id, row.color.as_deref(), tags, row.archived)?;
            said(ui, "collection-tagged", &info);
        }
        CollectionsAction::Export { output } => {
            let text = all.export()?;
            match output {
                Some(file) => {
                    let path = expand_home(&file.to_string_lossy());
                    write(&path, text.as_bytes())?;
                    let file = path.display().to_string();
                    ui.line(&ui.text("file-written", &[("file", &file)]));
                    ui.data(&serde_json::json!({ "file": file }));
                }
                None => ui.raw(text.as_bytes()),
            }
        }
        CollectionsAction::Import { file, directory } => {
            let path = expand_home(&file.to_string_lossy());
            let text =
                std::fs::read_to_string(&path).map_err(|error| super::io_error(&path, &error))?;
            let into = match directory {
                Some(dir) => target_dir(Some(dir), "")?,
                None => std::env::current_dir().unwrap_or_default(),
            };
            let mut last = String::new();
            let cancel = session::interruption();
            let report = interrupted(all.import(
                &text,
                &into,
                |name, step| progress(ui, name, &mut last, &step),
                &cancel,
            ))?;
            ui.data(&report);
            if ui.human() {
                for info in &report.added {
                    said(ui, "collection-added", info);
                }
                for error in &report.errors {
                    ui.error(error);
                }
            }
            if !report.errors.is_empty() {
                return Err(Stop::code(crate::FAILED));
            }
        }
    }
    Ok(())
}

/// Un clone arrêté par Ctrl+C sort avec le code 130.
fn interrupted<T>(result: Result<T, CoreError>) -> Result<T, Stop> {
    result.map_err(|error| {
        if error.code == "git-cancelled" {
            Stop::code(crate::INTERRUPTED)
        } else {
            error.into()
        }
    })
}

fn favorite(ui: &Ui, all: &Collections, name: &str, wanted: bool) -> Result<(), CoreError> {
    let mut info = known(all, name)?;
    if info.favorite != wanted {
        info.favorite = all.toggle_favorite(&ItemRef {
            kind: ItemKind::Collection,
            collection_id: info.row.id.clone(),
            item_id: String::new(),
        })?;
    }
    let id = if wanted {
        "collection-favorite"
    } else {
        "collection-not-favorite"
    };
    said(ui, id, &info);
    Ok(())
}
