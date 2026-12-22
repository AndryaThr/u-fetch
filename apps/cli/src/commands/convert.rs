//! `ufetch import`, `export` et `convert` (formats du plan 22).

use std::path::{Path, PathBuf};

use uf_core::CoreError;
use uf_core::collections::{expand_home, free_dir};
use uf_core::convert::ir::Import;
use uf_core::convert::{Input, postman};
use uf_core::exec::HttpEngine;
use uf_core::import::{self, ImportNote, ImportSummary};
use uf_core::secrets::KeyringStore;
use uf_core::tree::Tree;
use uf_store::file::Kind;

use super::write;
use crate::Stop;
use crate::args::{ConvertArgs, ConvertFormat, ExportArgs, ImportArgs};
use crate::session;
use crate::ui::Ui;

/// Lit un fichier, ou une adresse à télécharger.
fn read(source: &str) -> Result<Import, CoreError> {
    let input = if source.contains("://") {
        let engine = HttpEngine::start();
        let bytes = import::download(&engine, source)?;
        let path = source.split(['?', '#']).next().unwrap_or(source);
        Input::new(path.rsplit('/').next().unwrap_or(path), bytes)
    } else {
        import::read_input(&expand_home(source))?
    };
    import::preview(&input)
}

fn show_notes(ui: &Ui, title: &str, notes: &[ImportNote]) {
    if notes.is_empty() || ui.quiet {
        return;
    }
    eprintln!("{}", ui.text(title, &[("count", &notes.len().to_string())]));
    for note in notes {
        let args: Vec<(&str, &str)> = note
            .args
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let text = ui.message(&format!("convert-{}", note.code), &args);
        eprintln!("  {} — {text}", note.location);
    }
}

/// Affiche ce qui change. Avec `--strict`, une perte arrête avant d'écrire.
fn check(ui: &Ui, import: &Import, strict: bool) -> Result<ImportSummary, Stop> {
    let summary = import::summary(import);
    if ui.human() {
        show_notes(ui, "import-approximations", &summary.approximations);
        show_notes(ui, "import-ignored", &summary.ignored);
    }
    if strict && !(summary.approximations.is_empty() && summary.ignored.is_empty()) {
        ui.data(&summary);
        let count = summary.approximations.len() + summary.ignored.len();
        return Err(CoreError::new("cli-convert-strict")
            .arg("count", u32::try_from(count).unwrap_or(u32::MAX))
            .into());
    }
    Ok(summary)
}

fn done(ui: &Ui, summary: &ImportSummary, id: &str, place: &Path) {
    let path = place.display().to_string();
    let requests = summary.requests.to_string();
    let args = [("path", path.as_str()), ("requests", requests.as_str())];
    ui.line(&ui.text(id, &args));
    ui.data(&serde_json::json!({ "path": path, "import": summary }));
}

pub fn import(ui: &Ui, args: &ImportArgs) -> Result<(), Stop> {
    let import = read(&args.source)?;
    let summary = check(ui, &import, args.strict)?;
    let collections = session::collections()?;
    let store = KeyringStore::new();
    if let Some(into) = &args.into {
        let place = session::locate(into, &collections)?;
        let tree = Tree::open(&place.root);
        tree.reconcile()?;
        let parent = parent_folder(&tree, place.inside.as_deref())?;
        import::store_secrets(&store, &session::collection_id(&place.root)?, &import)?;
        let created = import::apply_into(&tree, &import, parent.as_deref())?;
        let path = created.map_or(place.root.clone(), |path| place.root.join(path));
        done(ui, &summary, "imported", &path);
        return Ok(());
    }
    let dir = match &args.directory {
        Some(dir) => expand_home(&dir.to_string_lossy()),
        None => free_dir(&std::env::current_dir().unwrap_or_default(), &import.name),
    };
    let dir = std::path::absolute(&dir).map_err(|error| super::io_error(&dir, &error))?;
    let found = import::apply_new(&import, &dir)?;
    import::store_secrets(&store, &found.id, &import)?;
    collections.add(&dir)?;
    done(ui, &summary, "imported", &dir);
    Ok(())
}

/// `_folder.yaml` du dossier `inside` ; la racine est `None`.
fn parent_folder(tree: &Tree, inside: Option<&str>) -> Result<Option<String>, CoreError> {
    let Some(inside) = inside else {
        return Ok(None);
    };
    let inside = inside
        .trim_end_matches("_folder.yaml")
        .trim_end_matches('/');
    if inside == "collection" || inside.is_empty() {
        return Ok(None);
    }
    let candidates = [
        format!("{inside}/_folder.yaml"),
        format!("collection/{inside}/_folder.yaml"),
    ];
    candidates
        .into_iter()
        .find(|path| tree.root().join(path).is_file())
        .map(Some)
        .ok_or_else(|| CoreError::new("item-parent-invalid").arg("path", inside))
}

/// Écrit dans `output`, sinon sur stdout.
fn deliver(ui: &Ui, text: &str, output: Option<&PathBuf>) -> Result<(), CoreError> {
    let Some(output) = output else {
        ui.raw(text.as_bytes());
        return Ok(());
    };
    let path = expand_home(&output.to_string_lossy());
    write(&path, text.as_bytes())?;
    let file = path.display().to_string();
    ui.line(&ui.text("file-written", &[("file", &file)]));
    ui.data(&serde_json::json!({ "file": file }));
    Ok(())
}

/// Collection, dossier ou environnement au format Postman.
fn postman_of(target: &str) -> Result<String, CoreError> {
    let place = session::locate(target, &session::collections()?)?;
    let tree = Tree::open(&place.root);
    tree.reconcile()?;
    if let Some(inside) = &place.inside
        && Kind::of(inside) == Some(Kind::Environment)
    {
        let entries = uf_core::variables::environment_entries(tree.storage());
        let entry = entries.into_iter().find(|entry| entry.path == *inside);
        return entry
            .map(|entry| postman::export_environment(&entry.env))
            .ok_or_else(|| CoreError::new("item-unknown").arg("path", inside.as_str()));
    }
    let folder = parent_folder(&tree, place.inside.as_deref())?;
    import::export_postman(&tree, folder.as_deref())
}

pub fn export(ui: &Ui, args: &ExportArgs) -> Result<(), Stop> {
    let crate::args::ExportFormat::Postman = args.format;
    Ok(deliver(
        ui,
        &postman_of(&args.target)?,
        args.output.as_ref(),
    )?)
}

pub fn convert(ui: &Ui, args: &ConvertArgs) -> Result<(), Stop> {
    let source = expand_home(&args.source);
    if source.join("ufetch.yaml").is_file() {
        return match args.format {
            ConvertFormat::Postman => {
                Ok(deliver(ui, &postman_of(&args.source)?, Some(&args.output))?)
            }
            ConvertFormat::Ufetch => Err(CoreError::new("cli-convert-same").into()),
        };
    }
    let import = read(&args.source)?;
    let summary = check(ui, &import, args.strict)?;
    match args.format {
        ConvertFormat::Postman => {
            deliver(ui, &postman::export(&import), Some(&args.output))?;
        }
        ConvertFormat::Ufetch => {
            let dir = expand_home(&args.output.to_string_lossy());
            import::materialize(&import, &dir)?;
            done(ui, &summary, "converted", &dir);
        }
    }
    if !import.secrets.is_empty() {
        // Convertir n'écrit que des fichiers : les secrets n'y ont pas leur place.
        let count = import.secrets.len().to_string();
        ui.note(&ui.text("secrets-left-out", &[("count", &count)]));
    }
    Ok(())
}
