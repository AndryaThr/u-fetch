//! Interface de stockage : `uf-store` ne touche jamais le système de fichiers
//! directement, ce qui le garde portable (stockage du navigateur en version web).
//!
//! Les chemins sont relatifs à la racine de la collection, séparés par `/`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub trait Storage: Sync {
    fn read(&self, path: &str) -> io::Result<Vec<u8>>;
    /// Écriture atomique : jamais de fichier tronqué en cas de crash.
    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()>;
    /// Tous les fichiers sous `dir` (`""` = racine), récursivement, triés.
    fn list(&self, dir: &str) -> io::Result<Vec<String>>;
    fn exists(&self, path: &str) -> bool;
}

/// Dossiers jamais parcourus : état local, git, sorties d'automatisations.
pub const SKIPPED_DIRS: &[&str] = &[".ufetch", ".git", "exports", "node_modules"];

/// Stockage sur disque.
#[derive(Debug, Clone)]
pub struct FsStorage {
    root: PathBuf,
}

impl FsStorage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn walk(&self, dir: &Path, rel: &str, out: &mut Vec<String>) -> io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if !SKIPPED_DIRS.contains(&name.as_str()) {
                    self.walk(&entry.path(), &child, out)?;
                }
            } else if kind.is_file() {
                out.push(child);
            }
        }
        Ok(())
    }
}

impl Storage for FsStorage {
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        std::fs::read(self.path(path))
    }

    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let target = self.path(path);
        let dir = target.parent().unwrap_or(&self.root);
        std::fs::create_dir_all(dir)?;
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &target).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    fn list(&self, dir: &str) -> io::Result<Vec<String>> {
        let mut out = Vec::new();
        let start = self.path(dir);
        if start.is_dir() {
            self.walk(&start, dir.trim_end_matches('/'), &mut out)?;
        }
        out.sort();
        Ok(out)
    }

    fn exists(&self, path: &str) -> bool {
        self.path(path).exists()
    }
}

/// Stockage en mémoire (tests, et base de la version web).
#[derive(Debug, Default)]
pub struct MemStorage {
    files: RwLock<BTreeMap<String, Vec<u8>>>,
}

impl MemStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        self.files.read().expect("verrou").clone()
    }
}

impl Storage for MemStorage {
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        self.files
            .read()
            .expect("verrou")
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_owned()))
    }

    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        self.files
            .write()
            .expect("verrou")
            .insert(path.to_owned(), bytes.to_vec());
        Ok(())
    }

    fn list(&self, dir: &str) -> io::Result<Vec<String>> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{}/", dir.trim_end_matches('/'))
        };
        Ok(self
            .files
            .read()
            .expect("verrou")
            .keys()
            .filter(|p| p.starts_with(&prefix))
            .filter(|p| !p.split('/').any(|seg| SKIPPED_DIRS.contains(&seg)))
            .cloned()
            .collect())
    }

    fn exists(&self, path: &str) -> bool {
        self.files.read().expect("verrou").contains_key(path)
    }
}
