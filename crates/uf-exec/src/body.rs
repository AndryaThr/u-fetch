//! Bodies de réponse : en mémoire sous un seuil, sinon dans un fichier temporaire
//! hors collection. Lus par morceaux (`uf://body/{exec_id}`), jamais par chemin.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::http::ExecId;

/// Nombre de bodies gardés ; au-delà, les plus anciens sont libérés.
pub const MAX_BODIES: usize = 32;

#[derive(Debug)]
enum Stored {
    Memory(Vec<u8>),
    File { path: PathBuf, len: u64 },
}

impl Drop for Stored {
    fn drop(&mut self) {
        if let Stored::File { path, .. } = self {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Debug, Default)]
struct Inner {
    bodies: HashMap<ExecId, Stored>,
    order: VecDeque<ExecId>,
}

/// Bodies des réponses terminées, partagés entre le moteur et le protocole `uf://`.
#[derive(Debug, Clone, Default)]
pub struct BodyStore {
    inner: Arc<Mutex<Inner>>,
}

impl BodyStore {
    fn insert(&self, id: ExecId, stored: Stored) {
        let mut inner = self.inner.lock().expect("verrou");
        inner.bodies.insert(id, stored);
        inner.order.push_back(id);
        while inner.order.len() > MAX_BODIES {
            if let Some(old) = inner.order.pop_front() {
                inner.bodies.remove(&old);
            }
        }
    }

    /// Taille du body de `id`, s'il est connu.
    pub fn len(&self, id: ExecId) -> Option<u64> {
        let inner = self.inner.lock().expect("verrou");
        inner.bodies.get(&id).map(|stored| match stored {
            Stored::Memory(bytes) => bytes.len() as u64,
            Stored::File { len, .. } => *len,
        })
    }

    /// Lit `len` octets à partir de `offset` (moins en fin de body).
    pub fn read(&self, id: ExecId, offset: u64, len: u64) -> Option<io::Result<Vec<u8>>> {
        let inner = self.inner.lock().expect("verrou");
        Some(match inner.bodies.get(&id)? {
            Stored::Memory(bytes) => {
                let start = (offset as usize).min(bytes.len());
                let end = start.saturating_add(len as usize).min(bytes.len());
                Ok(bytes[start..end].to_vec())
            }
            Stored::File { path, len: size } => (|| {
                let mut file = File::open(path)?;
                file.seek(SeekFrom::Start(offset.min(*size)))?;
                let mut out = Vec::new();
                file.take(len).read_to_end(&mut out)?;
                Ok(out)
            })(),
        })
    }

    /// Libère le body de `id`.
    pub fn remove(&self, id: ExecId) {
        let mut inner = self.inner.lock().expect("verrou");
        inner.bodies.remove(&id);
        inner.order.retain(|other| *other != id);
    }
}

/// Body en cours de réception : mémoire jusqu'à `limit`, puis fichier.
#[derive(Debug)]
pub(crate) struct BodySink {
    id: ExecId,
    limit: u64,
    memory: Vec<u8>,
    file: Option<(File, PathBuf)>,
    len: u64,
}

/// Dossier des bodies sur disque, propre au processus.
fn spill_dir() -> PathBuf {
    uf_model::platform::temp_dir()
        .join("u-fetch")
        .join(format!("bodies-{}", uf_model::platform::process_id()))
}

impl BodySink {
    pub(crate) fn new(id: ExecId, limit: u64) -> Self {
        Self {
            id,
            limit,
            memory: Vec::new(),
            file: None,
            len: 0,
        }
    }

    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    /// Recommence (nouvelle réponse après une redirection).
    pub(crate) fn clear(&mut self) {
        self.memory.clear();
        if let Some((file, path)) = self.file.take() {
            drop(file);
            let _ = std::fs::remove_file(path);
        }
        self.len = 0;
    }

    pub(crate) fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.len += data.len() as u64;
        if self.file.is_none() && self.len > self.limit {
            let dir = spill_dir();
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("{}.body", self.id));
            let mut file = File::create(&path)?;
            file.write_all(&self.memory)?;
            self.memory = Vec::new();
            self.file = Some((file, path));
        }
        match &mut self.file {
            Some((file, _)) => file.write_all(data),
            None => {
                self.memory.extend_from_slice(data);
                Ok(())
            }
        }
    }

    /// Range le body dans `store` ; renvoie `true` s'il est sur disque.
    pub(crate) fn finish(mut self, store: &BodyStore) -> io::Result<bool> {
        let stored = match self.file.take() {
            Some((mut file, path)) => {
                file.flush()?;
                Stored::File {
                    path,
                    len: self.len,
                }
            }
            None => Stored::Memory(std::mem::take(&mut self.memory)),
        };
        let on_disk = matches!(stored, Stored::File { .. });
        store.insert(self.id, stored);
        Ok(on_disk)
    }
}

impl Drop for BodySink {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spills_past_the_limit_and_reads_ranges() {
        let store = BodyStore::default();
        let mut small = BodySink::new(1, 10);
        small.write(b"hello").unwrap();
        assert!(!small.finish(&store).unwrap());
        assert_eq!(store.read(1, 1, 3).unwrap().unwrap(), b"ell");

        let mut big = BodySink::new(2, 4);
        big.write(b"abc").unwrap();
        big.write(b"defgh").unwrap();
        assert!(big.finish(&store).unwrap());
        assert_eq!(store.len(2), Some(8));
        assert_eq!(store.read(2, 2, 100).unwrap().unwrap(), b"cdefgh");
        let path = spill_dir().join("2.body");
        assert!(path.exists());
        store.remove(2);
        assert!(!path.exists());
        assert!(store.read(2, 0, 1).is_none());
    }

    #[test]
    fn keeps_a_bounded_number_of_bodies() {
        let store = BodyStore::default();
        for id in 0..(MAX_BODIES as u32 + 2) {
            BodySink::new(id + 100, 10).finish(&store).unwrap();
        }
        assert!(store.len(100).is_none());
        assert!(store.len(101).is_none());
        assert!(store.len(102).is_some());
    }
}
