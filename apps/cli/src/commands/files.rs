//! `ufetch fmt` et `ufetch migrate` : réécriture canonique des fichiers.

use serde::Serialize;
use uf_core::CoreError;
use uf_store::file::{self, Kind};
use uf_store::storage::{FsStorage, Storage};

use crate::args::{FmtArgs, MigrateArgs};
use crate::session;
use crate::ui::{Tone, Ui};
use crate::{FAILED, Stop};

#[derive(Debug, Default, Serialize)]
struct Rewritten {
    /// Fichiers réécrits, ou à réécrire avec `--check`.
    changed: Vec<String>,
    unchanged: usize,
    failed: Vec<Failure>,
}

#[derive(Debug, Serialize)]
struct Failure {
    file: String,
    error: CoreError,
}

/// Forme canonique de tous les fichiers de `target`. Un fichier illisible est
/// signalé et n'empêche pas de traiter les autres.
fn rewrite(target: &str, check: bool) -> Result<Rewritten, CoreError> {
    let place = session::locate(target, &session::collections()?)?;
    let storage = FsStorage::new(&place.root);
    let inside = place.inside.as_deref();
    let files = storage
        .list("")
        .map_err(|error| super::io_error(&place.root, &error))?
        .into_iter()
        .filter(|path| Kind::of(path).is_some())
        .filter(|path| {
            inside.is_none_or(|inside| {
                path == inside
                    || path
                        .strip_prefix(inside)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
        });
    let mut out = Rewritten::default();
    for path in files {
        let done = storage
            .read(&path)
            .map_err(|error| super::io_error(&place.root.join(&path), &error))
            .and_then(|bytes| {
                let text = String::from_utf8(bytes)
                    .map_err(|_| CoreError::new("file-unsupported").arg("path", path.as_str()))?;
                let canonical = file::format(&path, &text)?;
                if canonical == text {
                    return Ok(false);
                }
                if !check {
                    storage
                        .write(&path, canonical.as_bytes())
                        .map_err(|error| super::io_error(&place.root.join(&path), &error))?;
                }
                Ok(true)
            });
        match done {
            Ok(true) => out.changed.push(path),
            Ok(false) => out.unchanged += 1,
            Err(error) => out.failed.push(Failure { file: path, error }),
        }
    }
    Ok(out)
}

fn finish(ui: &Ui, result: &Rewritten, summary: &str, check: bool) -> Result<(), Stop> {
    ui.data(result);
    if !ui.quiet {
        for path in &result.changed {
            ui.line(path);
        }
    }
    if ui.human() {
        for failure in &result.failed {
            let text = ui.words.error(&failure.error);
            eprintln!("{} {} — {text}", ui.paint_err(Tone::Bad, "✗"), failure.file);
        }
    }
    let count = result.changed.len().to_string();
    let unchanged = result.unchanged.to_string();
    ui.note(&ui.text(summary, &[("count", &count), ("unchanged", &unchanged)]));
    if !result.failed.is_empty() || (check && !result.changed.is_empty()) {
        return Err(Stop::code(FAILED));
    }
    Ok(())
}

pub fn fmt(ui: &Ui, args: &FmtArgs) -> Result<(), Stop> {
    let result = rewrite(&args.target, args.check)?;
    let summary = if args.check { "fmt-check" } else { "fmt-done" };
    finish(ui, &result, summary, args.check)
}

/// Un seul format existe : migrer revient à réécrire en forme canonique.
pub fn migrate(ui: &Ui, args: &MigrateArgs) -> Result<(), Stop> {
    finish(ui, &rewrite(&args.target, false)?, "migrate-done", false)
}
