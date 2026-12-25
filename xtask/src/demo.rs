//! `cargo xtask demo` : collections d'`examples/demo` dans la copie portable de
//! `dist`. Les archives et les installeurs, déjà écrits, ne les contiennent pas.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::package::{copy, files_under};

/// Installe les collections absentes : celles déjà copiées ont pu être modifiées.
pub fn install(portable: &Path) -> crate::Result {
    // Sans ce marqueur, `ufetch` écrirait dans la liste de l'utilisateur.
    if !portable.join("portable").is_file() {
        return Err(format!(
            "{} : copie portable absente (cargo xtask package)",
            portable.display()
        ));
    }
    let source = crate::root().join("examples").join("demo");
    let entries = fs::read_dir(&source).map_err(|e| format!("{} : {e}", source.display()))?;
    let mut names: Vec<_> = entries.flatten().map(|entry| entry.file_name()).collect();
    names.sort();
    for name in names {
        let (from, to) = (
            source.join(&name),
            portable.join("data").join("demo").join(&name),
        );
        if !from.join("ufetch.yaml").is_file() || to.exists() {
            continue;
        }
        for file in files_under(&from) {
            // Historique et journaux d'une collection ouverte sur place.
            if !file.starts_with(".ufetch/") {
                copy(&from.join(&file), &to.join(&file))?;
            }
        }
        for action in ["add", "trust"] {
            let status =
                Command::new(portable.join(format!("ufetch{}", std::env::consts::EXE_SUFFIX)))
                    .args(["collections", action])
                    .arg(&to)
                    .stdout(Stdio::null())
                    .status()
                    .map_err(|e| format!("ufetch : {e}"))?;
            if !status.success() {
                return Err(format!("ufetch collections {action} {}", to.display()));
            }
        }
        println!("demo : {}", to.display());
    }
    Ok(())
}
