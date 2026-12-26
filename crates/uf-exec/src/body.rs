//! Bodies de réponse : en mémoire sous un seuil, sinon dans un fichier temporaire
//! hors collection. Lus par morceaux (`uf://body/{exec_id}`), jamais par chemin.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once, OnceLock, mpsc};
use std::time::Duration;

use uf_model::CoreError;

use crate::http::{ExecId, ResolvedRequest};

/// Nombre de bodies gardés ; au-delà, les plus anciens sont libérés.
pub const MAX_BODIES: usize = 32;

/// Au-delà, une réponse n'est plus lue en entier : ni scripts, ni tests, ni
/// réécriture de son body (plan 82).
pub const MAX_WHOLE: u64 = 32 * 1024 * 1024;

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
    /// Réponses interrompues dont la suite peut être demandée.
    unfinished: HashMap<ExecId, ResolvedRequest>,
}

impl Inner {
    fn forget(&mut self, id: ExecId) -> Option<Stored> {
        self.unfinished.remove(&id);
        self.bodies.remove(&id)
    }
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
                inner.forget(old);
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
        inner.forget(id);
        inner.order.retain(|other| *other != id);
    }

    /// Note la requête qui demandera la suite de `id`.
    pub(crate) fn resumable(&self, id: ExecId, request: ResolvedRequest) {
        let mut inner = self.inner.lock().expect("verrou");
        inner.unfinished.insert(id, request);
    }

    pub(crate) fn unfinished(&self, id: ExecId) -> Option<ResolvedRequest> {
        let inner = self.inner.lock().expect("verrou");
        inner.unfinished.get(&id).cloned()
    }

    fn take(&self, id: ExecId) -> Option<Stored> {
        let mut inner = self.inner.lock().expect("verrou");
        inner.order.retain(|other| *other != id);
        inner.forget(id)
    }
}

/// Fichier choisi pour une réponse, et qui attend qu'il soit complet. Lâché sans
/// nouvelle, l'envoi s'est interrompu.
#[derive(Debug)]
pub struct Destination {
    pub path: PathBuf,
    pub done: mpsc::Sender<Result<(), CoreError>>,
}

/// Où se trouve un body reçu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kept {
    Memory,
    Disk,
    /// Dans le fichier choisi, et plus dans le [`BodyStore`].
    Saved(PathBuf),
}

fn error(e: &io::Error) -> CoreError {
    CoreError::new("http-body-write").arg("message", e.to_string())
}

/// Body en cours de réception : mémoire jusqu'à `limit`, puis fichier.
#[derive(Debug)]
pub(crate) struct BodySink {
    id: ExecId,
    limit: u64,
    memory: Vec<u8>,
    file: Option<(File, PathBuf)>,
    len: u64,
    destination: Option<Destination>,
}

const PREFIX: &str = "bodies-";
/// Verrouillé tant que l'application qui possède le dossier est ouverte.
const LOCK: &str = "lock";
/// Âge d'un dossier sans verrou (ancienne version, ou en cours de création)
/// au-delà duquel plus personne ne s'en sert.
const ABANDONED: Duration = Duration::from_secs(24 * 3600);

fn temp() -> PathBuf {
    uf_model::platform::temp_dir().join("u-fetch")
}

/// Dossier des bodies sur disque, propre au processus.
fn spill_dir() -> io::Result<PathBuf> {
    static OWNED: OnceLock<Option<File>> = OnceLock::new();
    let dir = temp().join(format!("{PREFIX}{}", uf_model::platform::process_id()));
    std::fs::create_dir_all(&dir)?;
    OWNED.get_or_init(|| {
        if cfg!(target_os = "wasi") {
            return None;
        }
        // Gardé jusqu'à la fin du processus, même tué : le système lâche le verrou.
        let lock = File::create(dir.join(LOCK)).ok()?;
        lock.try_lock().ok()?;
        Some(lock)
    });
    Ok(dir)
}

/// Supprime les dossiers laissés par une application tuée, une fois par processus.
pub(crate) fn sweep() {
    static ONCE: Once = Once::new();
    if cfg!(target_os = "wasi") {
        // Le navigateur vide son dossier temporaire à chaque ouverture.
        return;
    }
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("uf-sweep".into())
            .spawn(|| sweep_in(&temp()));
    });
}

fn sweep_in(temp: &Path) {
    let own = format!("{PREFIX}{}", uf_model::platform::process_id());
    for entry in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = name.to_str().is_some_and(|name| {
            name != own
                && name
                    .strip_prefix(PREFIX)
                    .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
        });
        if !ours || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let dir = entry.path();
        let free = match File::open(dir.join(LOCK)) {
            Ok(lock) => lock.try_lock().is_ok(),
            Err(_) => entry
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.elapsed().ok())
                .is_some_and(|age| age > ABANDONED),
        };
        if free {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl BodySink {
    pub(crate) fn new(id: ExecId, limit: u64) -> Self {
        Self {
            id,
            limit,
            memory: Vec::new(),
            file: None,
            len: 0,
            destination: None,
        }
    }

    /// Reprend le body interrompu de `from`, retiré de `store`.
    pub(crate) fn again(
        id: ExecId,
        limit: u64,
        store: &BodyStore,
        from: ExecId,
    ) -> io::Result<Self> {
        let mut sink = Self::new(id, limit);
        match store.take(from).as_mut() {
            None => return Err(io::ErrorKind::NotFound.into()),
            Some(Stored::Memory(bytes)) => {
                sink.len = bytes.len() as u64;
                sink.memory = std::mem::take(bytes);
            }
            Some(Stored::File { path, len }) => {
                let file = File::options().append(true).open(&*path)?;
                sink.len = *len;
                sink.file = Some((file, std::mem::take(path)));
            }
        }
        Ok(sink)
    }

    /// Écrit désormais, et ce qui est déjà reçu avec, à côté du fichier choisi ; il
    /// ne prend son nom qu'une fois complet.
    pub(crate) fn divert(&mut self, destination: Destination) -> io::Result<()> {
        let mut part = destination.path.clone().into_os_string();
        part.push(".part");
        let part = PathBuf::from(part);
        let file = match self.file.take() {
            Some((file, old)) => {
                drop(file);
                // D'un disque à l'autre, il faut copier.
                if std::fs::rename(&old, &part).is_err() {
                    let copied = std::fs::copy(&old, &part);
                    let _ = std::fs::remove_file(&old);
                    copied?;
                }
                File::options().append(true).open(&part)?
            }
            None => {
                let mut file = File::create(&part)?;
                file.write_all(&self.memory)?;
                self.memory = Vec::new();
                file
            }
        };
        self.file = Some((file, part));
        self.destination = Some(destination);
        Ok(())
    }

    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    pub(crate) fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.len += data.len() as u64;
        if self.file.is_none() && self.len > self.limit {
            let path = spill_dir()?.join(format!("{}.body", self.id));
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

    /// Range le body complet : dans le fichier choisi, sinon dans `store`.
    pub(crate) fn finish(mut self, store: &BodyStore) -> Result<Kept, CoreError> {
        let Some(Destination { path, done }) = self.destination.take() else {
            return self.keep(store);
        };
        let (mut file, part) = self.file.take().expect("ouvert par `divert`");
        let moved = file.flush().and_then(|()| {
            drop(file);
            std::fs::rename(&part, &path)
        });
        let result = moved.map_err(|e| {
            let _ = std::fs::remove_file(&part);
            error(&e)
        });
        let _ = done.send(result.clone());
        result.map(|()| Kept::Saved(path))
    }

    /// Range dans `store` ce qui a été reçu, où que ce soit écrit.
    pub(crate) fn keep(mut self, store: &BodyStore) -> Result<Kept, CoreError> {
        let (stored, kept) = match self.file.take() {
            Some((mut file, path)) => {
                file.flush().map_err(|e| error(&e))?;
                let len = self.len;
                (Stored::File { path, len }, Kept::Disk)
            }
            None => {
                let bytes = std::mem::take(&mut self.memory);
                (Stored::Memory(bytes), Kept::Memory)
            }
        };
        store.insert(self.id, stored);
        Ok(kept)
    }
}

impl Drop for BodySink {
    fn drop(&mut self) {
        if let Some((file, path)) = self.file.take() {
            drop(file);
            let _ = std::fs::remove_file(path);
        }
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
        assert_eq!(small.finish(&store).unwrap(), Kept::Memory);
        assert_eq!(store.read(1, 1, 3).unwrap().unwrap(), b"ell");

        let mut big = BodySink::new(2, 4);
        big.write(b"abc").unwrap();
        big.write(b"defgh").unwrap();
        assert_eq!(big.finish(&store).unwrap(), Kept::Disk);
        assert_eq!(store.len(2), Some(8));
        assert_eq!(store.read(2, 2, 100).unwrap().unwrap(), b"cdefgh");
        let path = spill_dir().unwrap().join("2.body");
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

    #[test]
    fn a_chosen_file_gets_its_name_once_complete() {
        let dir = tempfile::tempdir().unwrap();
        let store = BodyStore::default();
        for (id, limit) in [(901, 2), (902, 100)] {
            let path = dir.path().join(format!("{id}.bin"));
            let part = dir.path().join(format!("{id}.bin.part"));
            let (done, news) = mpsc::channel();
            let mut sink = BodySink::new(id, limit);
            sink.write(b"abc").unwrap();
            sink.divert(Destination {
                path: path.clone(),
                done,
            })
            .unwrap();
            sink.write(b"def").unwrap();
            assert!(part.exists() && !path.exists());
            assert_eq!(sink.finish(&store).unwrap(), Kept::Saved(path.clone()));
            assert_eq!(news.recv().unwrap(), Ok(()));
            assert_eq!(std::fs::read(&path).unwrap(), b"abcdef");
            assert!(!part.exists() && store.len(id).is_none());
        }
        // Interrompu : ce qui est reçu reste lisible, et disparaît avec la réponse.
        let path = dir.path().join("cut.bin");
        let (done, news) = mpsc::channel();
        let mut sink = BodySink::new(903, 100);
        sink.divert(Destination { path, done }).unwrap();
        sink.write(b"abc").unwrap();
        sink.keep(&store).unwrap();
        assert!(news.recv().is_err());
        assert_eq!(store.read(903, 1, 9).unwrap().unwrap(), b"bc");
        let mut next = BodySink::again(904, 100, &store, 903).unwrap();
        next.write(b"def").unwrap();
        next.keep(&store).unwrap();
        assert_eq!(store.read(904, 0, 9).unwrap().unwrap(), b"abcdef");
        store.remove(904);
        assert!(!dir.path().join("cut.bin.part").exists());
    }

    #[test]
    fn only_abandoned_folders_are_removed() {
        let temp = tempfile::tempdir().unwrap();
        let dir = |name: &str| {
            let dir = temp.path().join(name);
            std::fs::create_dir(&dir).unwrap();
            dir
        };
        let (killed, open) = (dir("bodies-999999"), dir("bodies-999998"));
        let (recent, other) = (dir("bodies-999997"), dir("bodies-abc"));
        File::create(killed.join(LOCK)).unwrap();
        let lock = File::create(open.join(LOCK)).unwrap();
        lock.try_lock().unwrap();
        sweep_in(temp.path());
        assert!(!killed.exists());
        assert!(open.exists() && recent.exists() && other.exists());
    }
}
