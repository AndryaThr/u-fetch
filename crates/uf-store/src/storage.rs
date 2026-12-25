//! Interface de stockage : `uf-store` ne touche jamais le système de fichiers
//! directement, ce qui le garde portable (stockage du navigateur en version web).
//!
//! Les chemins sont relatifs à la racine de la collection, séparés par `/`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Empreinte d'un fichier pour le cache d'index : il est relu si elle change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metadata {
    /// Date de modification en millisecondes (ou compteur d'écritures en mémoire).
    pub mtime: u64,
    pub size: u64,
}

pub trait Storage: Sync {
    fn read(&self, path: &str) -> io::Result<Vec<u8>>;
    /// Écriture atomique : jamais de fichier tronqué en cas de crash.
    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()>;
    /// Tous les fichiers sous `dir` (`""` = racine), récursivement, triés.
    fn list(&self, dir: &str) -> io::Result<Vec<String>>;
    /// Fichier ou dossier existant.
    fn exists(&self, path: &str) -> bool;
    /// Déplace un fichier ou un dossier (dossiers parents créés au besoin).
    fn rename(&self, from: &str, to: &str) -> io::Result<()>;
    /// Supprime un fichier, ou un dossier et son contenu.
    fn remove(&self, path: &str) -> io::Result<()>;
    fn metadata(&self, path: &str) -> io::Result<Metadata>;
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
        let tmp = dir.join(format!(".{name}.{}.tmp", uf_model::platform::process_id()));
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

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let target = self.path(to);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::rename(self.path(from), target)
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        let target = self.path(path);
        if target.is_dir() {
            std::fs::remove_dir_all(target)
        } else {
            std::fs::remove_file(target)
        }
    }

    fn metadata(&self, path: &str) -> io::Result<Metadata> {
        let meta = std::fs::metadata(self.path(path))?;
        let mtime = meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        Ok(Metadata {
            mtime,
            size: meta.len(),
        })
    }
}

/// Stockage en mémoire (tests, et base de la version web). Un dossier existe
/// tant qu'il contient un fichier.
#[derive(Debug, Default)]
pub struct MemStorage {
    files: RwLock<BTreeMap<String, Vec<u8>>>,
    /// Numéro de la dernière écriture de chaque fichier (tient lieu de mtime).
    stamps: RwLock<BTreeMap<String, u64>>,
    clock: AtomicU64,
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
        self.touch(path);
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
        let prefix = format!("{}/", path.trim_end_matches('/'));
        let files = self.files.read().expect("verrou");
        files.contains_key(path)
            || files
                .range(prefix.clone()..)
                .next()
                .is_some_and(|(k, _)| k.starts_with(&prefix))
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let moved = self.take(from);
        if moved.is_empty() {
            return Err(io::Error::new(io::ErrorKind::NotFound, from.to_owned()));
        }
        for (path, bytes) in moved {
            let target = format!("{to}{}", &path[from.len()..]);
            self.write(&target, &bytes)?;
        }
        Ok(())
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        if self.take(path).is_empty() {
            return Err(io::Error::new(io::ErrorKind::NotFound, path.to_owned()));
        }
        Ok(())
    }

    fn metadata(&self, path: &str) -> io::Result<Metadata> {
        let size = self
            .files
            .read()
            .expect("verrou")
            .get(path)
            .map(|b| b.len() as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.to_owned()))?;
        let mtime = self
            .stamps
            .read()
            .expect("verrou")
            .get(path)
            .copied()
            .unwrap_or(0);
        Ok(Metadata { mtime, size })
    }
}

impl MemStorage {
    fn touch(&self, path: &str) {
        let stamp = self.clock.fetch_add(1, Ordering::Relaxed) + 1;
        self.stamps
            .write()
            .expect("verrou")
            .insert(path.to_owned(), stamp);
    }

    /// Retire le fichier `path` ou tous ceux du dossier `path`, et les renvoie.
    fn take(&self, path: &str) -> Vec<(String, Vec<u8>)> {
        let prefix = format!("{}/", path.trim_end_matches('/'));
        let mut files = self.files.write().expect("verrou");
        let keys: Vec<String> = files
            .keys()
            .filter(|k| *k == path || k.starts_with(&prefix))
            .cloned()
            .collect();
        let mut stamps = self.stamps.write().expect("verrou");
        keys.into_iter()
            .map(|k| {
                stamps.remove(&k);
                let bytes = files.remove(&k).unwrap_or_default();
                (k, bytes)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Même comportement pour les deux stockages.
    fn exercise(s: &dyn Storage) {
        s.write("a/b/c.txt", b"1").unwrap();
        s.write("a/d.txt", b"22").unwrap();
        assert!(s.exists("a") && s.exists("a/b") && s.exists("a/d.txt"));
        assert!(!s.exists("a/b/c"));
        let m1 = s.metadata("a/d.txt").unwrap();
        assert_eq!(m1.size, 2);
        s.rename("a/b", "x/y").unwrap();
        assert_eq!(s.list("").unwrap(), ["a/d.txt", "x/y/c.txt"]);
        s.rename("a/d.txt", "x/d.txt").unwrap();
        s.remove("x/y").unwrap();
        assert_eq!(s.list("").unwrap(), ["x/d.txt"]);
        s.remove("x/d.txt").unwrap();
        assert!(s.list("").unwrap().is_empty());
        assert!(s.remove("x/d.txt").is_err());
    }

    #[test]
    fn memory_storage() {
        let s = MemStorage::new();
        exercise(&s);
        s.write("f", b"1").unwrap();
        let first = s.metadata("f").unwrap().mtime;
        s.write("f", b"2").unwrap();
        assert_ne!(s.metadata("f").unwrap().mtime, first);
    }

    #[test]
    fn file_storage() {
        let dir = std::env::temp_dir().join(format!("uf-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        exercise(&FsStorage::new(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
