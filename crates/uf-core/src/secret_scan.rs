//! Scan de secrets (plan 38) : lecture des fichiers de la collection, allowlist
//! du manifeste, scan de l'index git et conversion en variable secrète.
//!
//! Le moteur portable est `uf_git::scan` ; ici, on ne fait qu'y brancher le
//! stockage, le manifeste et le trousseau.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use uf_git::scan::{self, ScanFile};
use uf_model::CoreError;
use uf_model::collection::Variable;
use uf_model::node::Map;
use uf_model::record::ToNode;
use uf_store::collection::{read_file, save};
use uf_store::file::{Item, Kind};
use uf_store::storage::{FsStorage, Storage};

use crate::secrets::{self, SecretStore};
use crate::variables;

pub use uf_git::rules::RULES;
pub use uf_git::scan::Finding;

/// Dossiers jamais parcourus lors d'un scan de chemins.
const SKIPPED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    ".ufetch",
    "exports",
    "target",
    "dist",
    "build",
];

/// Résultat d'un scan : les détections et le nombre de fichiers lus.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScanReport {
    pub findings: Vec<Finding>,
    pub files: u32,
}

/// Secret converti en variable secrète : de quoi rafraîchir l'UI sans révéler
/// la valeur, qui vit désormais dans le trousseau.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Converted {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub rule: String,
    pub fingerprint: String,
    pub name: String,
    /// Identifiant de l'environnement où la variable a été ajoutée.
    pub environment: String,
    pub environment_path: String,
}

fn storage_io(path: &str, error: impl std::fmt::Display) -> CoreError {
    CoreError::new("io")
        .arg("path", path)
        .arg("message", error.to_string())
}

fn path_io(path: &Path, error: impl std::fmt::Display) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", error.to_string())
}

/// Empreintes exemptées dans `ufetch.yaml > secretScan.allow`.
pub fn allowlist(storage: &dyn Storage) -> Vec<String> {
    match read_file(storage, "ufetch.yaml") {
        Ok(file) => match file.item {
            Item::Manifest(manifest) => manifest
                .secret_scan
                .map(|secret| secret.allow)
                .unwrap_or_default(),
            _ => Vec::new(),
        },
        Err(_) => Vec::new(),
    }
}

/// Empreintes exemptées d'une collection sur disque.
pub fn allowlist_at(root: &Path) -> Vec<String> {
    allowlist(&FsStorage::new(root))
}

/// Ajoute ou retire une empreinte de l'allowlist du manifeste.
pub fn set_allowed(
    storage: &dyn Storage,
    fingerprint: &str,
    allowed: bool,
) -> Result<Vec<String>, CoreError> {
    if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(
            CoreError::new("secret-scan-fingerprint-invalid").arg("fingerprint", fingerprint)
        );
    }
    let mut file = read_file(storage, "ufetch.yaml")?;
    let Item::Manifest(manifest) = &mut file.item else {
        return Err(CoreError::new("file-unsupported").arg("path", "ufetch.yaml"));
    };
    let mut allow = manifest
        .secret_scan
        .take()
        .map(|secret| secret.allow)
        .unwrap_or_default();
    if allowed {
        if !allow.iter().any(|entry| entry == fingerprint) {
            allow.push(fingerprint.to_owned());
        }
    } else {
        allow.retain(|entry| entry != fingerprint);
    }
    manifest.secret_scan = (!allow.is_empty()).then(|| uf_model::collection::SecretScan {
        allow: allow.clone(),
        extra: Map::new(),
    });
    save(storage, "ufetch.yaml", &file)?;
    Ok(allow)
}

/// Scanne tous les fichiers lisibles de la collection (hors dossiers ignorés).
pub fn scan_collection(storage: &dyn Storage) -> Result<ScanReport, CoreError> {
    let paths = storage.list("").map_err(|error| storage_io("", error))?;
    let allow = allowlist(storage);
    let mut files = Vec::new();
    for path in paths {
        let Ok(bytes) = storage.read(&path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        files.push(ScanFile::new(path, text));
    }
    let count = files.len() as u32;
    Ok(ScanReport {
        findings: scan::scan_allowed(&files, &allow),
        files: count,
    })
}

/// Scanne les fichiers indexés (index git de la collection).
pub fn scan_staged(root: &Path, storage: &dyn Storage) -> Result<ScanReport, CoreError> {
    let files = scan::staged_files(root)?;
    let count = files.len() as u32;
    Ok(ScanReport {
        findings: scan::scan_allowed(&files, &allowlist(storage)),
        files: count,
    })
}

/// Scanne des chemins arbitraires (fichiers ou dossiers récursifs), avec
/// l'allowlist de la collection qui contient chaque fichier s'il y en a une.
pub fn scan_paths(paths: &[PathBuf]) -> Result<ScanReport, CoreError> {
    let cwd = std::env::current_dir().map_err(|error| path_io(Path::new("."), error))?;
    let mut absolute = Vec::new();
    for path in paths {
        collect_files(path, &mut absolute)?;
    }
    absolute.sort();
    absolute.dedup();
    let mut allow_cache: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut findings = Vec::new();
    let mut count = 0u32;
    for path in absolute {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        count += 1;
        let allow = match collection_root(&path) {
            Some(root) => allow_cache
                .entry(root.clone())
                .or_insert_with(|| allowlist_at(&root))
                .clone(),
            None => Vec::new(),
        };
        let file = ScanFile::new(display_path(&path, &cwd), text);
        findings.extend(scan::scan_allowed(std::slice::from_ref(&file), &allow));
    }
    findings.sort_by(|a, b| {
        (a.path.as_str(), a.line, a.column, a.rule.as_str()).cmp(&(
            b.path.as_str(),
            b.line,
            b.column,
            b.rule.as_str(),
        ))
    });
    Ok(ScanReport {
        findings,
        files: count,
    })
}

fn collect_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), CoreError> {
    let metadata = std::fs::metadata(path).map_err(|error| path_io(path, error))?;
    if metadata.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if !metadata.is_dir() {
        return Ok(());
    }
    let entries = std::fs::read_dir(path).map_err(|error| path_io(path, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| path_io(path, error))?;
        let name = entry.file_name();
        if SKIPPED_DIRS.contains(&name.to_string_lossy().as_ref()) {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            collect_files(&entry.path(), out)?;
        } else if kind.is_file() {
            out.push(entry.path());
        }
    }
    Ok(())
}

fn collection_root(file: &Path) -> Option<PathBuf> {
    file.parent()?
        .ancestors()
        .find(|dir| dir.join("ufetch.yaml").is_file())
        .map(Path::to_path_buf)
}

fn display_path(path: &Path, cwd: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(inside) => inside
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

/// Vrai si la position tombe dans un scalaire YAML ou JSON entre guillemets.
fn inside_quotes(text: &str, offset: usize) -> bool {
    let line_start = text[..offset].rfind('\n').map_or(0, |at| at + 1);
    let before = &text[line_start..offset];
    let doubles = before.bytes().filter(|&b| b == b'"').count();
    let singles = before.bytes().filter(|&b| b == b'\'').count();
    doubles % 2 == 1 || singles % 2 == 1
}

fn suggested_name(rule: &str) -> String {
    let base: String = rule
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let base = base.trim_matches('_').to_owned();
    if base.is_empty() {
        "SECRET".to_owned()
    } else if base.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("SECRET_{base}")
    } else {
        base
    }
}

fn unique_name(base: &str, taken: &[&str]) -> String {
    if !taken.contains(&base) {
        return base.to_owned();
    }
    let mut number = 2u32;
    loop {
        let candidate = format!("{base}_{number}");
        if !taken.contains(&candidate.as_str()) {
            return candidate;
        }
        number += 1;
    }
}

/// Convertit une détection en variable secrète : la valeur part dans le
/// trousseau, le fichier reçoit `{{nom}}` et l'environnement choisi la variable
/// `secret: true` (sans valeur dans le fichier).
pub fn convert_to_secret(
    storage: &dyn Storage,
    secrets: &dyn SecretStore,
    collection_id: &str,
    environment: &str,
    finding: &Finding,
    name: Option<&str>,
) -> Result<Converted, CoreError> {
    let path = finding.path.as_str();
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part == ".." || part == "." || part.is_empty())
    {
        return Err(CoreError::new("secret-scan-path-invalid").arg("path", path));
    }
    let bytes = storage
        .read(path)
        .map_err(|error| storage_io(path, error))?;
    let text =
        String::from_utf8(bytes).map_err(|_| CoreError::new("file-not-utf8").arg("path", path))?;
    // La ligne et la colonne viennent d'un scan précédent : on retrouve la
    // détection telle quelle, sinon le fichier a changé entre-temps.
    let hits = scan::scan_hits(&[ScanFile::new(path, text.as_str())], &[]);
    let Some(hit) = hits.into_iter().find(|hit| {
        hit.finding.line == finding.line
            && hit.finding.column == finding.column
            && hit.finding.rule == finding.rule
            && hit.finding.fingerprint == finding.fingerprint
    }) else {
        return Err(CoreError::new("secret-scan-stale").arg("path", path));
    };
    let Some(entry) = variables::environment_entries(storage)
        .into_iter()
        .find(|entry| entry.env.id == environment || entry.env.name == environment)
    else {
        return Err(CoreError::new("environment-unknown").arg("id", environment));
    };
    let taken: Vec<&str> = entry
        .env
        .variables
        .iter()
        .map(|v| v.name.as_str())
        .collect();
    let base = match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => suggested_name(name),
        None => suggested_name(&finding.rule),
    };
    let name = unique_name(&base, &taken);
    let template = ["{{", name.as_str(), "}}"].concat();
    let replacement = if inside_quotes(&text, hit.start) {
        template.clone()
    } else {
        format!("\"{template}\"")
    };
    let mut new_text = String::with_capacity(text.len() + replacement.len());
    new_text.push_str(&text[..hit.start]);
    new_text.push_str(&replacement);
    new_text.push_str(&text[hit.end..]);
    if let Some(kind) = Kind::of(path) {
        uf_store::file::read(kind, &new_text)
            .map_err(|_| CoreError::new("secret-scan-convert-failed").arg("path", path))?;
    }
    let key = secrets::secret_key(collection_id, &entry.env.id, &name);
    secrets.set(&key, &hit.value)?;
    let mut updated = entry.env.clone();
    updated.variables.push(Variable {
        name: name.clone(),
        value: None,
        description: None,
        secret: true,
        enabled: true,
        extra: Map::new(),
    });
    let draft = crate::settings::to_json(&updated.to_node());
    if let Err(error) = variables::save_environment(storage, &draft, Some(&entry.path)) {
        let _ = secrets.delete(&key);
        return Err(error);
    }
    if let Err(error) = storage.write(path, new_text.as_bytes()) {
        let _ = secrets.delete(&key);
        return Err(storage_io(path, error));
    }
    Ok(Converted {
        path: path.to_owned(),
        line: finding.line,
        column: finding.column,
        rule: finding.rule.clone(),
        fingerprint: finding.fingerprint.clone(),
        name,
        environment: entry.env.id,
        environment_path: entry.path,
    })
}

/// Commit qui applique le réglage `git.scanBeforeCommit` : l'index git est
/// scanné avant d'appeler `git commit` ; une détection renvoie `git-secret-scan`
/// avec le nombre de détections, et git n'est pas appelé.
pub fn commit_checked(
    root: &Path,
    storage: &dyn Storage,
    message: &str,
    amend: bool,
    scan_before_commit: bool,
) -> Result<(), CoreError> {
    if scan_before_commit {
        let report = scan_staged(root, storage)?;
        if !report.findings.is_empty() {
            return Err(
                CoreError::new("git-secret-scan").arg("count", report.findings.len() as u32)
            );
        }
    }
    crate::git::commit(root, message, amend)
}
