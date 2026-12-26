//! Dossiers des données de l'utilisateur (plan 24). Une copie portable (fichier
//! `portable` à côté de l'exécutable) range tout dans `<dossier de l'app>/data/`.

use std::path::{Path, PathBuf};

use serde::Serialize;
use uf_model::CoreError;

use crate::collections::expand_home;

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

/// Au-delà, la suite du nom doit être tapée.
const MAX_SUGGESTIONS: usize = 50;

/// Dossier où vont les fichiers copiés dans une collection.
const FILES: &str = "files";

/// Fichier ou dossier écrit par l'utilisateur (plan 79, lot H).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PathCheck {
    /// Chemin complet, `~` développé.
    pub resolved: String,
    pub exists: bool,
    pub folder: bool,
    /// Un dossier où rien ne peut être écrit.
    pub read_only: bool,
    /// Chemin à écrire dans un fichier de la collection, s'il est dedans.
    pub relative: Option<String>,
    /// Clé privée ou certificat client : ne se copie jamais dans une collection.
    pub secret: bool,
    /// Chemins qui complètent la saisie ; un dossier finit par un séparateur.
    pub suggestions: Vec<String>,
}

fn io_error(path: &Path, error: &std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", error.to_string())
}

/// Vérifie `text`. `base` : collection ouverte, d'où partent les chemins relatifs.
/// `folder` : un dossier est attendu, et son écriture essayée.
pub fn check(text: &str, base: Option<&Path>, folder: bool) -> PathCheck {
    let typed = expand_home(text.trim());
    let path = match base {
        // `join` garde un chemin absolu tel quel.
        Some(base) => base.join(&typed),
        None => typed,
    };
    let is_folder = path.is_dir();
    PathCheck {
        resolved: path.display().to_string(),
        exists: path.exists(),
        folder: is_folder,
        read_only: folder && is_folder && !writable(&path),
        relative: base.and_then(|base| relative(base, &path)),
        secret: !is_folder && is_secret(&path),
        suggestions: suggest(text.trim(), &path, folder),
    }
}

/// Un essai réel : les droits affichés par le système ne disent pas tout.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".u-fetch-{}", uf_model::platform::process_id()));
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe);
    let _ = made.is_ok().then(|| std::fs::remove_file(&probe));
    made.is_ok()
}

/// `./a/b.png`, si `path` est dans la collection.
fn relative(base: &Path, path: &Path) -> Option<String> {
    let inside = crate::output::location(base, path).ok()? == crate::output::Location::Inside;
    let rest = path.strip_prefix(base).ok().filter(|_| inside)?;
    let parts: Vec<_> = rest.iter().map(|part| part.to_string_lossy()).collect();
    (!parts.is_empty()).then(|| format!("./{}", parts.join("/")))
}

/// Ce qui suit la saisie, dans la forme où l'utilisateur l'écrit (`~`, relatif).
fn suggest(text: &str, path: &Path, folder: bool) -> Vec<String> {
    let cut = text.rfind(['/', '\\']).map_or(0, |at| at + 1);
    let (head, typed) = text.split_at(cut);
    let dir = if typed.is_empty() && !text.is_empty() {
        Some(path)
    } else {
        path.parent()
    };
    let Some(entries) = dir.and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return Vec::new();
    };
    let wanted = typed.to_lowercase();
    let mut out: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_folder = entry.path().is_dir();
            let hidden = name.starts_with('.') && !wanted.starts_with('.');
            let kept = name.to_lowercase().starts_with(&wanted) && !hidden;
            let end = if !is_folder {
                ""
            } else if head.contains('\\') {
                "\\"
            } else {
                "/"
            };
            (kept && (is_folder || !folder)).then(|| format!("{head}{name}{end}"))
        })
        .collect();
    out.sort_by_key(|name| name.to_lowercase());
    out.truncate(MAX_SUGGESTIONS);
    out
}

/// Clé privée, d'après l'extension ou le début du fichier.
fn is_secret(path: &Path) -> bool {
    use std::io::Read;
    let named = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["key", "pfx", "p12", "jks", "ppk"].contains(&ext.to_lowercase().as_str())
        });
    named
        || std::fs::File::open(path).is_ok_and(|file| {
            let mut start = Vec::new();
            let _ = file.take(64 * 1024).read_to_end(&mut start);
            has_key(&start)
        })
}

fn has_key(bytes: &[u8]) -> bool {
    const MARK: &[u8] = b"PRIVATE KEY-----";
    bytes.windows(MARK.len()).any(|part| part == MARK)
}

/// Crée un dossier écrit par l'utilisateur, avec ses parents.
pub fn create_folder(text: &str) -> Result<(), CoreError> {
    let path = expand_home(text.trim());
    if !path.is_absolute() {
        return Err(CoreError::new("path-not-absolute").arg("path", text));
    }
    std::fs::create_dir_all(&path).map_err(|e| io_error(&path, &e))
}

/// Copie `source` dans la collection et rend son chemin relatif.
pub fn adopt(root: &Path, source: &Path) -> Result<String, CoreError> {
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if is_secret(source) {
        return Err(CoreError::new("path-secret").arg("path", name));
    }
    place(root, &name, |target| {
        std::fs::copy(source, target)
            .map(drop)
            .map_err(|e| io_error(source, &e))
    })
}

/// Écrit dans la collection un fichier déposé dont seul le contenu est connu.
pub fn adopt_bytes(root: &Path, name: &str, bytes: &[u8]) -> Result<String, CoreError> {
    let secret = is_secret(Path::new(name)) || has_key(&bytes[..bytes.len().min(64 * 1024)]);
    if secret {
        return Err(CoreError::new("path-secret").arg("path", name));
    }
    place(root, name, |target| {
        std::fs::write(target, bytes).map_err(|e| io_error(target, &e))
    })
}

/// [`adopt_bytes`], le contenu arrivant en base64 par l'IPC.
pub fn adopt_base64(root: &Path, name: &str, content: &str) -> Result<String, CoreError> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(content)
        .map_err(|e| {
            CoreError::new("io")
                .arg("path", name)
                .arg("message", e.to_string())
        })?;
    adopt_bytes(root, name, &bytes)
}

/// Fait écrire un fichier nouveau de `files/`, sans jamais en remplacer un.
fn place(
    root: &Path,
    name: &str,
    write: impl FnOnce(&Path) -> Result<(), CoreError>,
) -> Result<String, CoreError> {
    // Le nom vient d'ailleurs : ni dossier, ni caractère qu'un système refuse.
    let name: String = Path::new(&name.replace('\\', "/"))
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_matches(['.', ' ']);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) => (stem, format!(".{ext}")),
        None if name.is_empty() => ("file", String::new()),
        None => (name, String::new()),
    };
    let relative = (1..)
        .map(|n| match n {
            1 => format!("{FILES}/{stem}{ext}"),
            n => format!("{FILES}/{stem}-{n}{ext}"),
        })
        .find(|relative| !root.join(relative).exists())
        .expect("suite infinie");
    let target = crate::request::collection_file(root, &relative)?;
    let dir = root.join(FILES);
    std::fs::create_dir_all(&dir).map_err(|e| io_error(&dir, &e))?;
    write(&target)?;
    Ok(format!("./{relative}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_path_is_checked_completed_and_made_relative() {
        let root = tempfile::tempdir().unwrap();
        let shop = root.path().join("shop");
        std::fs::create_dir_all(shop.join("fixtures")).unwrap();
        std::fs::write(shop.join("fixtures/avatar.png"), "png").unwrap();
        std::fs::write(shop.join("fixtures/.hidden"), "").unwrap();

        let inside = check("./fixtures/a", Some(&shop), false);
        assert!(!inside.exists);
        assert_eq!(inside.suggestions, ["./fixtures/avatar.png"]);
        let full = shop.join("fixtures").join("avatar.png");
        let found = check(&full.display().to_string(), Some(&shop), false);
        assert_eq!(found.relative.as_deref(), Some("./fixtures/avatar.png"));
        let elsewhere = check(&root.path().display().to_string(), Some(&shop), true);
        assert_eq!(elsewhere.relative, None);
        assert!(elsewhere.exists && elsewhere.folder && !elsewhere.read_only);
        // Un dossier attendu ne propose que des dossiers.
        assert_eq!(check("./", Some(&shop), true).suggestions, ["./fixtures/"]);
        assert!(
            check("./fixtures/", Some(&shop), true)
                .suggestions
                .is_empty()
        );

        let made = root.path().join("a/b");
        create_folder(&made.display().to_string()).unwrap();
        assert!(made.is_dir());
        assert_eq!(create_folder("a/b").unwrap_err().code, "path-not-absolute");
    }

    #[test]
    fn a_file_is_copied_in_the_collection_but_never_a_private_key() {
        let root = tempfile::tempdir().unwrap();
        let shop = root.path().join("shop");
        std::fs::create_dir(&shop).unwrap();
        let photo = root.path().join("photo.png");
        std::fs::write(&photo, "one").unwrap();
        assert_eq!(adopt(&shop, &photo).unwrap(), "./files/photo.png");
        assert_eq!(adopt(&shop, &photo).unwrap(), "./files/photo-2.png");
        for hostile in ["../../evil.txt", "..\\..\\evil.txt"] {
            assert!(
                adopt_bytes(&shop, hostile, b"x")
                    .unwrap()
                    .starts_with("./files/evil")
            );
        }
        assert_eq!(adopt_bytes(&shop, "..", b"x").unwrap(), "./files/file");

        let key = root.path().join("server.txt");
        std::fs::write(&key, "-----BEGIN PRIVATE KEY-----\n").unwrap();
        assert!(check(&key.display().to_string(), None, false).secret);
        assert_eq!(adopt(&shop, &key).unwrap_err().code, "path-secret");
        assert_eq!(
            adopt_bytes(&shop, "id.pfx", b"x").unwrap_err().code,
            "path-secret"
        );
    }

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
