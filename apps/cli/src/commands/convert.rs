//! `ufetch import`, `export` et `convert` (formats des plans 22 et 35).

use std::path::{Path, PathBuf};

use uf_core::CoreError;
use uf_core::collections::{expand_home, free_dir};
use uf_core::convert::ir::Import;
use uf_core::convert::{Export, Format, Input, postman};
use uf_core::exec::HttpEngine;
use uf_core::import::{self, ImportNote, ImportSummary};
use uf_core::plugins::Target;
use uf_core::secrets::KeyringStore;
use uf_core::tree::Tree;
use uf_store::file::Kind;

use crate::Stop;
use crate::args::{ConvertArgs, ExportArgs, ImportArgs, OURS};
use crate::session;
use crate::ui::Ui;

/// Lit un fichier, ou une adresse à télécharger.
fn read(source: &str) -> Result<Input, CoreError> {
    if source.contains("://") {
        let engine = HttpEngine::start();
        import::download_input(&engine, source)
    } else {
        import::read_input(&expand_home(source))
    }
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
fn check(
    ui: &Ui,
    approximations: &[ImportNote],
    ignored: &[ImportNote],
    strict: bool,
) -> Result<(), CoreError> {
    if ui.human() {
        show_notes(ui, "import-approximations", approximations);
        show_notes(ui, "import-ignored", ignored);
    }
    let count = approximations.len() + ignored.len();
    if strict && count > 0 {
        return Err(CoreError::new("cli-convert-strict")
            .arg("count", u32::try_from(count).unwrap_or(u32::MAX)));
    }
    Ok(())
}

fn check_import(ui: &Ui, imports: &[Import], strict: bool) -> Result<ImportSummary, Stop> {
    let summary = import::summary_all(imports);
    if let Err(error) = check(ui, &summary.approximations, &summary.ignored, strict) {
        ui.data(&summary);
        return Err(error.into());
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
    let mut input = read(&args.source)?;
    let mut imports = import::preview(&input)?;
    if args.fetch_schemas {
        // Un schéma en cite d'autres : on s'arrête quand il n'en manque pas de nouveau.
        let mut asked: Vec<String> = Vec::new();
        loop {
            let missing: Vec<String> = imports.iter().flat_map(|i| i.missing.clone()).collect();
            if missing.iter().all(|address| asked.contains(address)) {
                break;
            }
            import::fetch_missing(&HttpEngine::start(), &mut input, &missing)?;
            imports = import::preview(&input)?;
            asked.extend(missing);
        }
    }
    let summary = check_import(ui, &imports, args.strict)?;
    let collections = session::collections()?;
    let store = KeyringStore::new();
    if let Some(into) = &args.into {
        let place = session::locate(into, &collections)?;
        let tree = Tree::open(&place.root);
        tree.reconcile()?;
        let parent = parent_folder(&tree, place.inside.as_deref())?;
        let id = session::collection_id(&place.root)?;
        let mut path = place.root.clone();
        for import in &imports {
            import::store_secrets(&store, &id, import)?;
            if let Some(created) = import::apply_into(&tree, import, parent.as_deref())?
                && imports.len() == 1
            {
                path = place.root.join(created);
            }
        }
        done(ui, &summary, "imported", &path);
        return Ok(());
    }
    let here = std::env::current_dir().unwrap_or_default();
    let wanted = args
        .directory
        .as_ref()
        .map(|dir| expand_home(&dir.to_string_lossy()));
    let several = imports.len() > 1;
    let mut place = None;
    for import in &imports {
        // Plusieurs collections : un sous-dossier chacune.
        let dir = match &wanted {
            Some(dir) if !several => dir.clone(),
            Some(dir) => free_dir(dir, &import.name),
            None => free_dir(&here, &import.name),
        };
        let dir = std::path::absolute(&dir).map_err(|error| super::io_error(&dir, &error))?;
        let found = import::apply_new(import, &dir)?;
        import::store_secrets(&store, &found.id, import)?;
        collections.add(&dir)?;
        place = Some(dir);
    }
    let place = if several {
        wanted.unwrap_or(here)
    } else {
        place.unwrap_or(here)
    };
    done(ui, &summary, "imported", &place);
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

/// Écrit dans `output` (et à côté), sinon le fichier principal sur stdout.
fn deliver(ui: &Ui, export: &Export, output: Option<&PathBuf>) -> Result<(), CoreError> {
    let Some(output) = output else {
        ui.raw(export.files[0].1.as_bytes());
        let others: Vec<&str> = export
            .files
            .iter()
            .skip(1)
            .map(|(name, _)| name.as_str())
            .collect();
        if !others.is_empty() {
            ui.note(&ui.text("export-others", &[("files", &others.join(", "))]));
        }
        return Ok(());
    };
    let main = expand_home(&output.to_string_lossy());
    if let Some(dir) = main.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|error| super::io_error(dir, &error))?;
    }
    let files: Vec<String> = import::write_export(export, &main)?
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    for file in &files {
        ui.line(&ui.text("file-written", &[("file", file)]));
    }
    ui.data(&serde_json::json!({
        "file": files[0],
        "files": files,
        "approximations": import::notes(&export.report.approximations),
        "ignored": import::notes(&export.report.ignored),
    }));
    Ok(())
}

/// Collection, dossier ou environnement dans un autre format.
fn export_of(target: &str, format: Target) -> Result<Export, CoreError> {
    let place = session::locate(target, &session::collections()?)?;
    let tree = Tree::open(&place.root);
    tree.reconcile()?;
    if let Some(inside) = &place.inside
        && Kind::of(inside) == Some(Kind::Environment)
    {
        if format != Target::Format(Format::Postman) {
            // Les autres formats rangent l'environnement dans la collection.
            return Err(CoreError::new("cli-export-environment").arg("format", format.code()));
        }
        let entries = uf_core::variables::environment_entries(tree.storage());
        let entry = entries.into_iter().find(|entry| entry.path == *inside);
        let entry =
            entry.ok_or_else(|| CoreError::new("item-unknown").arg("path", inside.as_str()))?;
        return Ok(Export {
            files: vec![(String::new(), postman::export_environment(&entry.env))],
            report: uf_core::convert::Report::default(),
        });
    }
    let folder = parent_folder(&tree, place.inside.as_deref())?;
    import::export(&tree, folder.as_deref(), format)
}

fn check_export(ui: &Ui, export: &Export, strict: bool) -> Result<(), CoreError> {
    let approximations = import::notes(&export.report.approximations);
    let ignored = import::notes(&export.report.ignored);
    check(ui, &approximations, &ignored, strict)
}

pub fn export(ui: &Ui, args: &ExportArgs) -> Result<(), Stop> {
    let export = export_of(&args.target, import::export_format(&args.format)?)?;
    check_export(ui, &export, false)?;
    Ok(deliver(ui, &export, args.output.as_ref())?)
}

pub fn convert(ui: &Ui, args: &ConvertArgs) -> Result<(), Stop> {
    let ours = args.format == OURS;
    let source = expand_home(&args.source);
    if source.join("ufetch.yaml").is_file() {
        if ours {
            return Err(CoreError::new("cli-convert-same").into());
        }
        let export = export_of(&args.source, import::export_format(&args.format)?)?;
        check_export(ui, &export, args.strict)?;
        return Ok(deliver(ui, &export, Some(&args.output))?);
    }
    let import = import::preview_one(&read(&args.source)?)?;
    let summary = check_import(ui, std::slice::from_ref(&import), args.strict)?;
    if ours {
        let dir = expand_home(&args.output.to_string_lossy());
        import::materialize(&import, &dir)?;
        done(ui, &summary, "converted", &dir);
    } else {
        let export = import::export_import(&import, &import::export_format(&args.format)?)?;
        check_export(ui, &export, args.strict)?;
        deliver(ui, &export, Some(&args.output))?;
    }
    if !import.secrets.is_empty() {
        // Convertir n'écrit que des fichiers : les secrets n'y ont pas leur place.
        let count = import.secrets.len().to_string();
        ui.note(&ui.text("secrets-left-out", &[("count", &count)]));
    }
    Ok(())
}
