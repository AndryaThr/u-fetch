//! Ce que la bibliothèque standard ne sait pas faire sous WASI (plan 66).

use std::path::PathBuf;

/// Numéro du processus, pour nommer ses fichiers ; un navigateur n'a qu'un cœur.
pub fn process_id() -> u32 {
    if cfg!(target_os = "wasi") {
        return 1;
    }
    std::process::id()
}

/// Dossier temporaire.
pub fn temp_dir() -> PathBuf {
    if cfg!(target_os = "wasi") {
        return "/tmp".into();
    }
    std::env::temp_dir()
}
