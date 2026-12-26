//! Collection ouverte (plan 12) : index en mémoire, cache dans
//! `.ufetch/local.db`, réconciliation avec le disque et opérations sur l'arbre.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use rayon::prelude::*;
use serde::Serialize;
use uf_db::{CachedFile, LocalDb};
use uf_model::CoreError;
use uf_model::automation::Automation;
use uf_model::collection::Folder;
use uf_store::file::{self, Kind};
use uf_store::index::{self, Change, EntryKind, Index, IndexEntry, entry_of};
use uf_store::storage::{FsStorage, Metadata, SKIPPED_DIRS, Storage};

use uf_store::collection::{read_file, save};

use crate::collections::new_id;
use crate::notes::NoteHead;
use crate::request::{self, EffectiveRequest};
use crate::settings::SettingsStore;
use crate::watch::{self, Watcher};

/// Réglages et description de la collection elle-même.
const ROOT_FOLDER: &str = "collection/_folder.yaml";

/// Fichier de collection illisible, avec son erreur.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileIssue {
    pub path: String,
    pub error: CoreError,
}

/// Arbre complet envoyé à l'UI, nœuds en ordre d'affichage.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TreeSnapshot {
    pub entries: Vec<IndexEntry>,
    pub issues: Vec<FileIssue>,
    /// Notes d'équipe, par identifiant (plan 79).
    pub notes: Vec<NoteHead>,
}

#[derive(Debug, Default)]
struct State {
    index: Index,
    issues: Vec<FileIssue>,
    /// Par chemin ; absentes du cache, donc relues à chaque ouverture.
    notes: BTreeMap<String, NoteHead>,
    /// Empreinte de chaque fichier lu sans erreur.
    known: HashMap<String, Metadata>,
    cache: Option<LocalDb>,
}

/// Collection ouverte.
#[derive(Debug)]
pub struct Tree {
    root: PathBuf,
    storage: FsStorage,
    state: Mutex<State>,
}

/// Ce que l'arbre retient d'un fichier lu.
struct Read {
    entry: Option<IndexEntry>,
    note: Option<NoteHead>,
}

/// Fichiers lus par l'index : les types de fichiers connus.
fn indexed(path: &str) -> bool {
    Kind::of(path).is_some()
}

impl Tree {
    /// Ouvre la collection de `root` avec l'arbre du cache, sans lire le disque ;
    /// appeler ensuite [`Tree::reconcile`]. Un cache illisible est ignoré.
    pub fn open(root: &Path) -> Self {
        let mut state = State::default();
        let cache = LocalDb::open(&root.join(".ufetch").join("local.db")).ok();
        if let Some(files) = cache.as_ref().and_then(|db| db.cached_files().ok()) {
            let mut changes = Vec::new();
            for f in files {
                let entry = match &f.entry {
                    Some(json) => match serde_json::from_str::<IndexEntry>(json) {
                        Ok(entry) => Some(entry),
                        Err(_) => continue, // relu à la réconciliation
                    },
                    None => None,
                };
                state.known.insert(
                    f.path,
                    Metadata {
                        mtime: f.mtime,
                        size: f.size,
                    },
                );
                changes.extend(entry.map(Change::Upsert));
            }
            state.index.apply(changes);
        }
        state.cache = cache;
        Self {
            root: root.to_path_buf(),
            storage: FsStorage::new(root),
            state: Mutex::new(state),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Stockage de la collection (lecture des environnements, surcharges…).
    pub fn storage(&self) -> &dyn Storage {
        &self.storage
    }

    /// Ferme le cache (`local.db`) : à faire avant de supprimer le dossier,
    /// car un fichier ouvert ne peut pas être supprimé sous Windows.
    pub fn close(&self) {
        self.state().cache = None;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> TreeSnapshot {
        let state = self.state();
        TreeSnapshot {
            entries: state.index.ordered(),
            issues: state.issues.clone(),
            notes: state.notes.values().cloned().collect(),
        }
    }

    /// Relit les fichiers ajoutés ou modifiés depuis la dernière lecture (en
    /// parallèle), oublie les supprimés et met le cache à jour. Vrai si l'arbre
    /// ou ses erreurs ont pu changer.
    pub fn reconcile(&self) -> Result<bool, CoreError> {
        let io = |e: std::io::Error| {
            CoreError::new("io")
                .arg("path", self.root.display().to_string())
                .arg("message", e.to_string())
        };
        let paths: Vec<String> = self
            .storage
            .list("")
            .map_err(io)?
            .into_iter()
            .filter(|p| indexed(p))
            .collect();
        let mut state = self.state();
        let stamped: Vec<(String, Option<Metadata>)> = paths
            .into_par_iter()
            .map(|p| {
                let meta = self.storage.metadata(&p).ok();
                (p, meta)
            })
            .collect();
        let present: std::collections::HashSet<String> =
            stamped.iter().map(|(p, _)| p.clone()).collect();
        let removed: Vec<String> = state
            .known
            .keys()
            .filter(|p| !present.contains(*p))
            .cloned()
            .collect();
        let stale_issues = state
            .issues
            .iter()
            .any(|i| !present.contains(i.path.as_str()));
        let to_read: Vec<(String, Metadata)> = stamped
            .into_iter()
            .filter_map(|(p, meta)| {
                let meta = meta?;
                (state.known.get(&p) != Some(&meta)).then_some((p, meta))
            })
            .collect();
        if to_read.is_empty() && removed.is_empty() && !stale_issues {
            return Ok(false);
        }

        let results: Vec<(String, Metadata, Result<Read, CoreError>)> = to_read
            .into_par_iter()
            .map(|(path, meta)| {
                let result = Kind::of(&path)
                    .ok_or_else(|| CoreError::new("file-unsupported").arg("path", path.clone()))
                    .and_then(|kind| {
                        let bytes = self.storage.read(&path).map_err(|e| {
                            CoreError::new("io")
                                .arg("path", path.clone())
                                .arg("message", e.to_string())
                        })?;
                        let text = String::from_utf8(bytes).map_err(|_| {
                            CoreError::new("file-not-utf8").arg("path", path.clone())
                        })?;
                        file::read(kind, &text)
                    })
                    .map(|f| Read {
                        entry: entry_of(&path, &f),
                        note: NoteHead::of(&f.item),
                    });
                (path, meta, result)
            })
            .collect();

        let mut changes: Vec<Change> = removed.iter().cloned().map(Change::Remove).collect();
        let mut cache_put = Vec::new();
        let mut cache_drop = removed.clone();
        let touched: std::collections::HashSet<&str> = results
            .iter()
            .map(|(p, _, _)| p.as_str())
            .chain(removed.iter().map(String::as_str))
            .collect();
        let mut issues: Vec<FileIssue> = state
            .issues
            .iter()
            .filter(|i| !touched.contains(i.path.as_str()) && present.contains(i.path.as_str()))
            .cloned()
            .collect();
        for path in &removed {
            state.known.remove(path);
            state.notes.remove(path);
        }
        for (path, meta, result) in results {
            match result {
                Ok(Read {
                    note: Some(note), ..
                }) => {
                    state.known.insert(path.clone(), meta);
                    state.notes.insert(path, note);
                }
                Ok(Read { entry, .. }) => {
                    cache_put.push(CachedFile {
                        path: path.clone(),
                        mtime: meta.mtime,
                        size: meta.size,
                        entry: entry.as_ref().and_then(|e| serde_json::to_string(e).ok()),
                    });
                    state.known.insert(path.clone(), meta);
                    changes.push(match entry {
                        Some(e) => Change::Upsert(e),
                        None => Change::Remove(path),
                    });
                }
                Err(error) => {
                    state.known.remove(&path);
                    state.notes.remove(&path);
                    cache_drop.push(path.clone());
                    changes.push(Change::Remove(path.clone()));
                    issues.push(FileIssue { path, error });
                }
            }
        }
        issues.sort_by(|a, b| a.path.cmp(&b.path));
        state.issues = issues;
        state.index.apply(changes);
        if let Some(cache) = state.cache.as_mut() {
            // Le cache n'est qu'une accélération : une erreur d'écriture ne bloque rien.
            let _ = cache.update_cache(&cache_put, &cache_drop);
        }
        Ok(true)
    }

    /// Applique une opération sur l'index courant, puis relit le disque.
    fn edit<T>(
        &self,
        run: impl FnOnce(&dyn Storage, &Index) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let index = self.state().index.clone();
        let result = run(&self.storage, &index);
        self.reconcile()?;
        result
    }

    pub fn create(
        &self,
        kind: EntryKind,
        parent: Option<&str>,
        name: &str,
    ) -> Result<String, CoreError> {
        self.edit(|s, i| index::create(s, i, kind, parent, name, new_id()))
    }

    pub fn rename(&self, path: &str, name: &str) -> Result<String, CoreError> {
        self.edit(|s, i| index::rename(s, i, path, name))
    }

    pub fn duplicate(&self, path: &str, name: &str) -> Result<String, CoreError> {
        self.edit(|s, i| index::duplicate(s, i, path, name, &mut new_id))
    }

    pub fn delete(&self, path: &str) -> Result<(), CoreError> {
        self.edit(|s, i| index::delete(s, i, path))
    }

    pub fn move_to(
        &self,
        path: &str,
        parent: Option<&str>,
        position: usize,
    ) -> Result<String, CoreError> {
        self.edit(|s, i| index::move_to(s, i, path, parent, position))
    }

    /// Chemin du nœud d'identifiant `id`, s'il est dans l'arbre.
    pub fn path_of_id(&self, id: &str) -> Option<String> {
        self.state().index.by_id(id).map(|entry| entry.path.clone())
    }

    /// Nom du nœud d'identifiant `id`, s'il est dans l'arbre.
    pub fn name_of_id(&self, id: &str) -> Option<String> {
        self.state().index.by_id(id).map(|entry| entry.name.clone())
    }

    /// Fichier qui porte l'auth d'identifiant `id` : un nœud, ou le dossier
    /// racine de la collection, absent de l'index.
    pub fn auth_path_of_id(&self, id: &str) -> Option<String> {
        self.path_of_id(id).or_else(|| {
            let root = format!("{}/_folder.yaml", uf_store::index::ROOT_DIR);
            match read_file(&self.storage, &root).ok()?.item {
                file::Item::Folder(folder) if folder.id == id => Some(root),
                _ => None,
            }
        })
    }

    /// Contenu d'un fichier de requête (`.req.yaml`, `.ws.yaml`…).
    pub fn read_request(&self, path: &str) -> Result<file::Item, CoreError> {
        let item = read_file(&self.storage, path)?.item;
        match item.head() {
            Some(_) => Ok(item),
            None => Err(CoreError::new("item-unknown").arg("path", path)),
        }
    }

    /// Automatisation `automations/*.auto.yaml`.
    pub fn read_automation(&self, path: &str) -> Result<Automation, CoreError> {
        match read_file(&self.storage, path)?.item {
            file::Item::Automation(automation) => Ok(automation),
            _ => Err(CoreError::new("item-unknown").arg("path", path)),
        }
    }

    /// Enregistre un élément édité, en gardant les commentaires de tête ;
    /// refuse un fichier en lecture seule (format plus récent).
    pub fn save_item(&self, path: &str, item: file::Item) -> Result<(), CoreError> {
        let current = read_file(&self.storage, path)?;
        if let Some(err) = current.read_only {
            return Err(err);
        }
        save(
            &self.storage,
            path,
            &file::ItemFile {
                header: current.header,
                item,
                read_only: None,
            },
        )?;
        self.reconcile().map(drop)
    }

    /// Description d'un dossier ; `None` : celle de la collection, portée par son
    /// dossier racine (créé au premier enregistrement s'il manque).
    pub fn folder_docs(&self, path: Option<&str>) -> Result<String, CoreError> {
        match self.folder(path)? {
            Some(folder) => Ok(folder.docs.unwrap_or_default()),
            None => Ok(String::new()),
        }
    }

    /// Enregistre la description d'un dossier (voir [`Tree::folder_docs`]).
    pub fn save_folder_docs(&self, path: Option<&str>, docs: &str) -> Result<(), CoreError> {
        let file = path.unwrap_or(ROOT_FOLDER);
        let folder = match self.folder(path)? {
            Some(folder) => folder,
            None => {
                let text = format!("format: 1\nid: {}\n", new_id());
                self.storage.write(file, text.as_bytes()).map_err(|e| {
                    CoreError::new("io")
                        .arg("path", file)
                        .arg("message", e.to_string())
                })?;
                return self.save_folder_docs(path, docs);
            }
        };
        let docs = (!docs.trim().is_empty()).then(|| docs.to_owned());
        self.save_item(file, file::Item::Folder(Folder { docs, ..folder }))
    }

    /// Dossier de `path` ; `None` si la racine n'a pas de `_folder.yaml`.
    fn folder(&self, path: Option<&str>) -> Result<Option<Folder>, CoreError> {
        let file = path.unwrap_or(ROOT_FOLDER);
        if path.is_none() && !self.storage.exists(file) {
            return Ok(None);
        }
        match read_file(&self.storage, file)?.item {
            file::Item::Folder(folder) => Ok(Some(folder)),
            _ => Err(CoreError::new("item-unknown").arg("path", file)),
        }
    }

    /// Requête effective de `path` d'après `item` (le fichier ou un brouillon).
    pub fn effective(
        &self,
        path: &str,
        item: &file::Item,
        settings: &SettingsStore,
    ) -> Result<EffectiveRequest, CoreError> {
        request::effective(&self.storage, &self.root, path, item, settings)
    }

    /// Surveille la collection : à chaque lot de modifications externes,
    /// réconcilie et appelle `on_change` si l'arbre a pu changer.
    pub fn watch(
        self: &Arc<Self>,
        on_change: impl Fn(TreeSnapshot) + Send + 'static,
    ) -> notify::Result<Watcher> {
        let root = self.root.clone();
        let tree = Arc::clone(self);
        watch::watch(
            &self.root,
            true,
            move |p| relevant(&root, p),
            move |_| {
                if tree.reconcile().unwrap_or(false) {
                    on_change(tree.snapshot());
                }
            },
        )
    }
}

/// Chemin utile : hors des dossiers ignorés et des fichiers temporaires de
/// l'écriture atomique (`.<nom>.<pid>.tmp`).
pub(crate) fn relevant(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return true;
    };
    let mut parts = rel.components().map(|c| c.as_os_str().to_string_lossy());
    let skipped = parts.any(|p| SKIPPED_DIRS.contains(&p.as_ref()));
    let name = rel
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    !skipped && !(name.starts_with('.') && name.ends_with(".tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("uf-tree-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn request(id: &str, name: &str) -> String {
        format!("format: 1\nid: {id}\nname: {name}\nmethod: GET\nurl: /{name}\n")
    }

    fn collection(name: &str, requests: usize) -> PathBuf {
        let dir = temp(name);
        let s = FsStorage::new(&dir);
        s.write("ufetch.yaml", b"format: 1\nid: C\nname: C\n")
            .unwrap();
        s.write("collection/_folder.yaml", b"format: 1\nid: ROOT\n")
            .unwrap();
        for i in 0..requests {
            let path = format!("collection/r{i:04}.req.yaml");
            s.write(
                &path,
                request(&format!("R{i}"), &format!("r{i:04}")).as_bytes(),
            )
            .unwrap();
        }
        dir
    }

    fn names(tree: &Tree) -> Vec<String> {
        tree.snapshot()
            .entries
            .into_iter()
            .map(|e| e.name)
            .collect()
    }

    #[test]
    fn rereads_only_changed_files_and_uses_the_cache() {
        let dir = collection("cache", 3);
        let tree = Tree::open(&dir);
        assert!(tree.snapshot().entries.is_empty());
        assert!(tree.reconcile().unwrap());
        assert_eq!(names(&tree), ["r0000", "r0001", "r0002"]);
        assert!(!tree.reconcile().unwrap(), "rien n'a changé");
        drop(tree);

        // Cache : l'arbre est là avant toute lecture du disque.
        let tree = Tree::open(&dir);
        assert_eq!(names(&tree), ["r0000", "r0001", "r0002"]);
        assert!(!tree.reconcile().unwrap());

        std::fs::write(
            dir.join("collection/r0001.req.yaml"),
            request("R1", "renamed"),
        )
        .unwrap();
        std::fs::write(dir.join("collection/bad.req.yaml"), "format: 1\nid: [\n").unwrap();
        std::fs::remove_file(dir.join("collection/r0002.req.yaml")).unwrap();
        assert!(tree.reconcile().unwrap());
        assert_eq!(names(&tree), ["r0000", "renamed"]);
        let issues = tree.snapshot().issues;
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "collection/bad.req.yaml");
        std::fs::remove_file(dir.join("collection/bad.req.yaml")).unwrap();
        assert!(tree.reconcile().unwrap());
        assert!(tree.snapshot().issues.is_empty());
        drop(tree); // libère local.db (verrouillé sous Windows)
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn descriptions_are_kept_and_summed_up_in_the_tree() {
        let dir = collection("docs", 1);
        let tree = Tree::open(&dir);
        tree.reconcile().unwrap();
        let folder = tree.create(EntryKind::Folder, None, "Users").unwrap();
        let text = "# Les **comptes**\n\nTout sur `users`.\n";
        tree.save_folder_docs(Some(&folder), text).unwrap();
        assert_eq!(tree.folder_docs(Some(&folder)).unwrap(), text);
        let entry = |tree: &Tree| tree.snapshot().entries[0].clone();
        assert_eq!(entry(&tree).docs.as_deref(), Some("Les comptes"));
        // La collection : son `id` reste, et son fichier est recréé s'il manque.
        tree.save_folder_docs(None, "Boutique").unwrap();
        let root = dir.join("collection/_folder.yaml");
        assert!(std::fs::read_to_string(&root).unwrap().contains("id: ROOT"));
        std::fs::remove_file(&root).unwrap();
        assert_eq!(tree.folder_docs(None).unwrap(), "");
        tree.save_folder_docs(None, "Boutique").unwrap();
        assert_eq!(tree.folder_docs(None).unwrap(), "Boutique");
        // Une requête n'est pas un dossier.
        assert!(tree.folder_docs(Some("collection/r0000.req.yaml")).is_err());
        tree.save_folder_docs(Some(&folder), " ").unwrap();
        assert_eq!(entry(&tree).docs, None);
        drop(tree);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edits_on_disk_update_the_tree() {
        let dir = collection("edit", 1);
        let tree = Tree::open(&dir);
        tree.reconcile().unwrap();
        let folder = tree.create(EntryKind::Folder, None, "Users").unwrap();
        let req = tree
            .create(EntryKind::Request, Some(&folder), "Get user")
            .unwrap();
        assert_eq!(req, "collection/users/get-user.req.yaml");
        // Position 0 : avant tout, les éléments ordonnés précédant ceux sans `order`.
        let moved = tree.move_to(&req, None, 0).unwrap();
        assert_eq!(names(&tree), ["Get user", "Users", "r0000"]);
        let copy = tree.duplicate(&moved, "Get user copy").unwrap();
        tree.rename(&copy, "Copy").unwrap();
        tree.delete(&folder).unwrap();
        assert_eq!(names(&tree), ["Get user", "Copy", "r0000"]);
        drop(tree);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn external_changes_reach_the_watcher_in_one_batch() {
        let dir = collection("watch", 0);
        let tree = Arc::new(Tree::open(&dir));
        tree.reconcile().unwrap();
        let (tx, rx) = mpsc::channel();
        let _watcher = tree.watch(move |snapshot| drop(tx.send(snapshot))).unwrap();
        std::thread::sleep(Duration::from_millis(100));

        let start = Instant::now();
        std::fs::write(dir.join("collection/one.req.yaml"), request("R1", "one")).unwrap();
        let snapshot = rx.recv_timeout(Duration::from_secs(5)).expect("événement");
        let latency = start.elapsed();
        assert_eq!(snapshot.entries.len(), 1);
        // Budget de 200 ms vérifié au plan 65 ; ici une borne large contre les faux échecs.
        assert!(latency < Duration::from_secs(2), "{latency:?}");

        // Rafale de 2 000 fichiers (comme un `git checkout`) : une seule réconciliation.
        for i in 0..2000 {
            let path = dir.join(format!("collection/b{i:04}.req.yaml"));
            std::fs::write(path, request(&format!("B{i}"), &format!("b{i:04}"))).unwrap();
        }
        // Sur une machine chargée, relire 2 000 fichiers prend plus d'une demi-seconde.
        let mut snapshots = vec![rx.recv_timeout(Duration::from_secs(30)).expect("rafale")];
        while let Ok(s) = rx.recv_timeout(Duration::from_millis(500)) {
            snapshots.push(s);
        }
        assert_eq!(snapshots.last().map(|s| s.entries.len()), Some(2001));
        assert_eq!(snapshots.len(), 1, "une seule réconciliation");
        // Les écritures du cache dans `.ufetch/` ne déclenchent rien.
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
        drop(_watcher);
        drop(tree);
        // Le fil du watcher lâche sa copie de l'arbre peu après.
        let deadline = Instant::now() + Duration::from_secs(2);
        while std::fs::remove_dir_all(&dir).is_err() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!dir.exists());
    }

    #[test]
    fn filters_irrelevant_paths() {
        let root = Path::new("/c");
        assert!(relevant(root, Path::new("/c/collection/a.req.yaml")));
        assert!(!relevant(root, Path::new("/c/.ufetch/local.db")));
        assert!(!relevant(root, Path::new("/c/.git/index")));
        assert!(!relevant(
            root,
            Path::new("/c/collection/.a.req.yaml.12.tmp")
        ));
    }
}
