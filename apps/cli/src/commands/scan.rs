//! `ufetch scan` : détecte les secrets dans des fichiers ou dans l'index git.
//! Code 1 dès qu'un secret est trouvé ; utilisable dans un hook pre-commit.

use std::path::{Path, PathBuf};

use uf_core::CoreError;
use uf_core::secret_scan;
use uf_store::storage::FsStorage;

use crate::args::ScanArgs;
use crate::session;
use crate::ui::Ui;
use crate::{FAILED, Stop};

/// Filtre les détections d'un scan indexé par les chemins demandés.
fn filter_staged(
    report: &mut secret_scan::ScanReport,
    paths: &[PathBuf],
    cwd: &Path,
) -> Result<(), CoreError> {
    if paths.is_empty() {
        return Ok(());
    }
    let top = uf_core::git::top(cwd);
    let mut prefixes = Vec::new();
    for path in paths {
        let absolute = std::path::absolute(path).map_err(|error| {
            CoreError::new("io")
                .arg("path", path.display().to_string())
                .arg("message", error.to_string())
        })?;
        let inside = absolute.strip_prefix(&top).ok().ok_or_else(|| {
            CoreError::new("cli-not-a-collection").arg("path", path.display().to_string())
        })?;
        let text = inside
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        prefixes.push(text);
    }
    report.findings.retain(|finding| {
        prefixes.iter().any(|prefix| {
            prefix.is_empty()
                || finding.path == *prefix
                || finding.path.starts_with(&format!("{prefix}/"))
        })
    });
    Ok(())
}

pub fn scan(ui: &Ui, args: &ScanArgs) -> Result<(), Stop> {
    let report = if args.staged {
        let cwd = std::env::current_dir().map_err(|error| {
            CoreError::new("io")
                .arg("path", ".")
                .arg("message", error.to_string())
        })?;
        let storage_root = session::containing(&cwd)
            .map(|place| place.root)
            .unwrap_or_else(|| cwd.clone());
        let storage = FsStorage::new(storage_root);
        let mut report = secret_scan::scan_staged(&cwd, &storage)?;
        filter_staged(&mut report, &args.paths, &cwd)?;
        report
    } else {
        let paths: Vec<PathBuf> = if args.paths.is_empty() {
            vec![PathBuf::from(".")]
        } else {
            args.paths.clone()
        };
        secret_scan::scan_paths(&paths)?
    };
    ui.data(&report);
    if ui.human() {
        for finding in &report.findings {
            let description = ui
                .words
                .message(&format!("scan-rule-{}", finding.rule), None)
                .unwrap_or_else(|| finding.rule.clone());
            ui.line(&format!(
                "{}:{}:{}  {} — {}  [{}]",
                finding.path,
                finding.line,
                finding.column,
                finding.rule,
                description,
                finding.fingerprint
            ));
        }
    }
    let files = report.files.to_string();
    if report.findings.is_empty() {
        ui.note(&ui.text("scan-clean", &[("files", &files)]));
        Ok(())
    } else {
        let count = report.findings.len().to_string();
        ui.note(&ui.text("scan-found", &[("count", &count), ("files", &files)]));
        Err(Stop::code(FAILED))
    }
}
