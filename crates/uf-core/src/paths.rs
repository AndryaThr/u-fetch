//! Dossiers des données de l'utilisateur (plan 24). Une copie portable (fichier
//! `portable` à côté de l'exécutable) range tout dans `<dossier de l'app>/data/`.

use std::path::{Path, PathBuf};

/// Nom du marqueur de copie portable.
pub const PORTABLE_MARKER: &str = "portable";

/// `<dossier>/data` si `exe` appartient à une copie portable.
pub fn portable_data(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    dir.join(PORTABLE_MARKER)
        .is_file()
        .then(|| dir.join("data"))
}

fn portable() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| portable_data(&exe))
}

/// Dossier du système ; dans le navigateur, celui que l'hôte monte.
fn system(dir: fn() -> Option<PathBuf>, web: &str) -> Option<PathBuf> {
    if cfg!(target_os = "wasi") {
        return Some(web.into());
    }
    dir()
}

/// Réglages, profils, thèmes : `%APPDATA%\u-fetch`, `~/.config/u-fetch`.
pub fn config_dir() -> PathBuf {
    portable().unwrap_or_else(|| {
        system(dirs::config_dir, "/config")
            .unwrap_or_else(uf_model::platform::temp_dir)
            .join("u-fetch")
    })
}

/// Base globale, cache, journaux : `%LOCALAPPDATA%\u-fetch`, `~/.local/share/u-fetch`.
pub fn data_dir() -> PathBuf {
    portable().unwrap_or_else(|| {
        system(dirs::data_local_dir, "/data")
            .unwrap_or_else(uf_model::platform::temp_dir)
            .join("u-fetch")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_next_to_the_exe_makes_the_copy_portable() {
        let dir = std::env::temp_dir().join(format!("uf-portable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("u-fetch.exe");
        assert_eq!(portable_data(&exe), None);
        std::fs::write(dir.join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(portable_data(&exe), Some(dir.join("data")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
