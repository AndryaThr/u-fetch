//! Gestionnaire de collections (plan 11) : création, ajout, clone, liste
//! globale, favoris et récents.
//!
//! Une collection = un dossier = un dépôt git. Les données du gestionnaire
//! vivent dans la base globale de l'utilisateur (`uf-db`), jamais dans le
//! dossier de la collection.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use uf_db::Db;
use uf_model::collection::{FORMAT, Folder, Manifest};
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode};
use uf_model::{CoreError, id, record, slug};
use uf_store::collection::{GITIGNORE, ignores_local_state, save};
use uf_store::file::{Item, ItemFile, Kind};
use uf_store::storage::FsStorage;
use uf_store::yaml;

use crate::essential::ESSENTIAL;

pub use uf_db::{CollectionRow, GlobalVariable, ItemKind, ItemRef};
pub use uf_git::Progress;

/// Message du commit initial d'une collection créée.
pub const INITIAL_COMMIT: &str = "chore: create collection";

/// Fichier de la base globale : `%LOCALAPPDATA%\u-fetch\global.db`,
/// `~/.local/share/u-fetch/global.db`, ou `data/` d'une copie portable.
pub fn global_db_path() -> PathBuf {
    crate::paths::data_dir().join("global.db")
}

/// Nouvel identifiant ULID.
pub fn new_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    id::ulid(millis, random_80())
}

/// 80 bits imprévisibles sans dépendance : hachage aléatoire de la bibliothèque
/// standard (graine du système) mêlé à l'instant et à un compteur.
fn random_80() -> u128 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let word = || {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        h.write_u128(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.finish()
    };
    (u128::from(word()) << 64) | u128::from(word())
}

/// Dossier `collections.defaultFolder`, `~` développé.
pub fn expand_home(path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => dirs::home_dir()
            .unwrap_or_default()
            .join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(path),
    }
}

/// Dossier libre pour une nouvelle collection nommée `name` dans `parent`.
pub fn free_dir(parent: &Path, name: &str) -> PathBuf {
    parent.join(slug::unique(&slug::slugify(name), |s| {
        parent.join(s).exists()
    }))
}

/// Nom d'un dépôt d'après son URL : `git@host:team/api.git` → `api`.
pub fn repo_name(url: &str) -> String {
    let last = url
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\', ':'])
        .next()
        .unwrap_or_default();
    let name = last.strip_suffix(".git").unwrap_or(last);
    if name.is_empty() {
        "collection".to_owned()
    } else {
        name.to_owned()
    }
}

fn path_text(path: &Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn io_error(path: &Path, err: std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", err.to_string())
}

/// Collection lue sur disque.
#[derive(Debug, Clone, PartialEq)]
pub struct Inspected {
    pub id: String,
    pub name: String,
    /// Avertissements non bloquants (`collection-local-state-tracked`, `collection-in-parent-repo`).
    pub warnings: Vec<CoreError>,
}

/// Lit `ufetch.yaml` et signale ce qui mérite attention.
pub fn inspect(dir: &Path) -> Result<Inspected, CoreError> {
    let manifest_path = dir.join("ufetch.yaml");
    let text = match std::fs::read_to_string(&manifest_path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(CoreError::new("collection-not-found").arg("path", path_text(dir)));
        }
        Err(e) => return Err(io_error(&manifest_path, e)),
    };
    let Item::Manifest(manifest) = uf_store::file::read(Kind::Manifest, &text)?.item else {
        unreachable!("lecture d'un manifeste");
    };
    let mut warnings = Vec::new();
    let gitignore = std::fs::read_to_string(dir.join(".gitignore")).unwrap_or_default();
    if !ignores_local_state(&gitignore) {
        warnings.push(CoreError::new("collection-local-state-tracked"));
    }
    if let Some(top) = uf_git::toplevel(dir) {
        let same = |a: &Path, b: &Path| {
            std::fs::canonicalize(a)
                .ok()
                .is_some_and(|a| std::fs::canonicalize(b).ok() == Some(a))
        };
        if !same(&top, dir) {
            warnings.push(
                CoreError::new("collection-in-parent-repo").arg("repo", top.display().to_string()),
            );
        }
    }
    Ok(Inspected {
        id: manifest.id,
        name: manifest.name,
        warnings,
    })
}

fn write_item(storage: &FsStorage, path: &str, item: Item) -> Result<(), CoreError> {
    save(
        storage,
        path,
        &ItemFile {
            header: String::new(),
            item,
            read_only: None,
        },
    )
}

/// Crée une collection dans `dir` (absent ou vide), avec son dépôt git et son
/// commit initial.
pub fn create(dir: &Path, name: &str) -> Result<Inspected, CoreError> {
    scaffold(dir, name)?;
    if !ESSENTIAL {
        uf_git::init(dir)?;
        uf_git::commit_all(dir, INITIAL_COMMIT)?;
    }
    inspect(dir)
}

/// Fichiers d'une collection vide : manifeste, dossier racine, `environments/`
/// et `.gitignore`.
pub fn scaffold(dir: &Path, name: &str) -> Result<(), CoreError> {
    let occupied = std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some());
    if occupied {
        return Err(CoreError::new("collection-dir-not-empty").arg("path", path_text(dir)));
    }
    let id = new_id();
    let storage = FsStorage::new(dir);
    write_item(
        &storage,
        "ufetch.yaml",
        Item::Manifest(Manifest {
            format: FORMAT,
            id: id.clone(),
            name: name.to_owned(),
            default_environment: None,
            recipients: Vec::new(),
            secret_scan: None,
            mcp: None,
            settings: None,
            spec: None,
            spec_lint: Default::default(),
            visualizer: None,
            plugins: Vec::new(),
            extra: Map::new(),
        }),
    )?;
    write_item(
        &storage,
        "collection/_folder.yaml",
        Item::Folder(Folder {
            format: FORMAT,
            id: new_id(),
            name: None,
            order: None,
            headers: Vec::new(),
            variables: Vec::new(),
            auth: None,
            scripts: None,
            settings: None,
            docs: None,
            spec: None,
            extra: Map::new(),
        }),
    )?;
    let environments = dir.join("environments");
    std::fs::create_dir_all(&environments).map_err(|e| io_error(&environments, e))?;
    let gitignore = dir.join(".gitignore");
    std::fs::write(&gitignore, GITIGNORE).map_err(|e| io_error(&gitignore, e))
}

/// Collection de la liste, telle que l'affiche l'écran d'accueil.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct CollectionInfo {
    #[serde(flatten)]
    pub row: CollectionRow,
    /// Dossier ou manifeste introuvable : proposer de relocaliser.
    pub missing: bool,
    /// Branche courante (l'aperçu git complet vient du plan 21).
    pub branch: Option<String>,
    pub favorite: bool,
    /// Scripts approuvés (plan 26) ; une collection ajoutée, clonée ou
    /// importée ne l'est pas, une collection créée dans l'application l'est.
    pub trusted: bool,
}

/// Collection ajoutée, avec ses avertissements.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub collection: CollectionInfo,
    pub warnings: Vec<CoreError>,
}

/// Bilan d'un import de liste.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// Collections ajoutées (déjà présentes sur disque ou reclonées).
    pub added: Vec<CollectionInfo>,
    /// Entrées ignorées, avec la raison.
    pub errors: Vec<CoreError>,
}

/// Progression d'un clone, pour l'UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CloneProgress {
    /// Collection en cours (utile pendant un import).
    pub name: String,
    /// Phase nommée par git (`Receiving objects`…).
    pub phase: String,
    pub percent: u8,
}

impl CloneProgress {
    pub fn new(name: &str, progress: Progress) -> Self {
        Self {
            name: name.to_owned(),
            phase: progress.phase,
            percent: progress.percent,
        }
    }
}

record! {
    /// Entrée de la liste exportée.
    pub struct ListEntry {
        req path: String = "path",
        opt remote: Option<String> = "remote",
        opt name: Option<String> = "name",
        list tags: Vec<String> = "tags",
        opt color: Option<String> = "color",
        def(false) favorite: bool = "favorite",
    }
}

/// Gestionnaire : la base globale derrière un verrou.
#[derive(Debug)]
pub struct Collections {
    db: Mutex<Db>,
}

impl Collections {
    pub fn new(db: Db) -> Self {
        Self { db: Mutex::new(db) }
    }

    /// Base en mémoire : tests, ou repli si la base globale ne s'ouvre pas.
    pub fn in_memory() -> Result<Self, CoreError> {
        Ok(Self::new(Db::open_in_memory()?))
    }

    /// Ouvre la base globale de l'utilisateur.
    pub fn open_global() -> Result<Self, CoreError> {
        Ok(Self::new(Db::open(&global_db_path())?))
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn info(&self, db: &Db, row: CollectionRow) -> Result<CollectionInfo, CoreError> {
        let dir = Path::new(&row.path);
        let missing = !dir.join("ufetch.yaml").is_file();
        let favorite = db.is_favorite(&ItemRef {
            kind: ItemKind::Collection,
            collection_id: row.id.clone(),
            item_id: String::new(),
        })?;
        let trusted = db.is_trusted(&row.id, &row.path)?;
        Ok(CollectionInfo {
            branch: if missing { None } else { uf_git::branch(dir) },
            row,
            missing,
            favorite,
            trusted,
        })
    }

    fn get(&self, db: &Db, id: &str) -> Result<CollectionRow, CoreError> {
        db.collection(id)?
            .ok_or_else(|| CoreError::new("collection-unknown").arg("id", id))
    }

    /// Collection connue, sans lecture du disque.
    pub fn row(&self, id: &str) -> Result<CollectionRow, CoreError> {
        self.get(&self.db(), id)
    }

    /// Collections connues, sans lecture du disque.
    pub fn rows(&self) -> Result<Vec<CollectionRow>, CoreError> {
        self.db().collections()
    }

    /// Collections connues ; le nom suit le manifeste s'il a changé (pull, édition).
    pub fn list(&self) -> Result<Vec<CollectionInfo>, CoreError> {
        let db = self.db();
        db.collections()?
            .into_iter()
            .map(|mut row| {
                if let Ok(found) = inspect(Path::new(&row.path))
                    && found.id == row.id
                    && found.name != row.name
                {
                    db.set_collection_name(&row.id, &found.name)?;
                    row.name = found.name;
                }
                self.info(&db, row)
            })
            .collect()
    }

    /// Enregistre une collection lue sur disque (idempotent pour un même dossier).
    fn register(&self, dir: &Path, found: Inspected) -> Result<Added, CoreError> {
        let db = self.db();
        let path = path_text(dir);
        if let Some(row) = db.collection(&found.id)? {
            if row.path != path {
                if Path::new(&row.path).join("ufetch.yaml").is_file() {
                    return Err(
                        CoreError::new("collection-duplicate-id").arg("path", row.path.clone())
                    );
                }
                db.set_collection_path(&row.id, &path)?;
            }
        } else {
            db.add_collection(&found.id, &path, &found.name)?;
        }
        let row = self.get(&db, &found.id)?;
        Ok(Added {
            collection: self.info(&db, row)?,
            warnings: found.warnings,
        })
    }

    /// Crée une collection et l'ajoute à la liste.
    pub fn create(&self, dir: &Path, name: &str) -> Result<Added, CoreError> {
        let found = create(dir, name)?;
        let id = found.id.clone();
        let mut added = self.register(dir, found)?;
        added.collection = self.set_trusted(&id, true)?;
        Ok(added)
    }

    /// Approuve (ou non) les scripts d'une collection, pour son dossier actuel.
    pub fn set_trusted(&self, id: &str, trusted: bool) -> Result<CollectionInfo, CoreError> {
        let db = self.db();
        let row = self.get(&db, id)?;
        db.set_trusted(id, &row.path, trusted)?;
        self.info(&db, row)
    }

    /// Vrai si les scripts de la collection peuvent s'exécuter.
    pub fn is_trusted(&self, id: &str) -> Result<bool, CoreError> {
        let db = self.db();
        let row = self.get(&db, id)?;
        db.is_trusted(id, &row.path)
    }

    /// Ajoute une collection existante.
    pub fn add(&self, dir: &Path) -> Result<Added, CoreError> {
        let found = inspect(dir)?;
        self.register(dir, found)
    }

    /// Clone un dépôt (HTTPS, SSH, chemin local) dans `dir` et l'ajoute.
    pub fn clone(
        &self,
        url: &str,
        dir: &Path,
        progress: impl FnMut(Progress),
        cancel: &AtomicBool,
    ) -> Result<Added, CoreError> {
        uf_git::clone(url, dir, progress, cancel)?;
        self.add(dir)
    }

    /// Vrai si supprimer les fichiers perdrait du travail non poussé.
    pub fn has_unpushed(&self, id: &str) -> Result<bool, CoreError> {
        let row = self.get(&self.db(), id)?;
        let dir = Path::new(&row.path);
        if !dir.exists() {
            return Ok(false);
        }
        if ESSENTIAL {
            // Sans git, impossible de le savoir : un dépôt mérite l'avertissement.
            return Ok(dir.join(".git").exists());
        }
        uf_git::has_unpushed(dir)
    }

    /// Retire de la liste ; avec `delete_files`, supprime aussi le dossier.
    pub fn remove(&self, id: &str, delete_files: bool) -> Result<(), CoreError> {
        let db = self.db();
        let row = self.get(&db, id)?;
        let dir = Path::new(&row.path);
        if delete_files && dir.exists() {
            // Garde-fou : on ne supprime qu'un dossier de collection.
            inspect(dir)?;
            std::fs::remove_dir_all(dir).map_err(|e| io_error(dir, e))?;
        }
        db.remove_collection(id)
    }

    /// Nouveau dossier d'une collection déplacée ; le manifeste doit avoir le même id.
    pub fn relocate(&self, id: &str, dir: &Path) -> Result<CollectionInfo, CoreError> {
        let found = inspect(dir)?;
        if found.id != id {
            return Err(CoreError::new("collection-id-mismatch")
                .arg("expected", id)
                .arg("found", found.id));
        }
        let db = self.db();
        db.set_collection_path(id, &path_text(dir))?;
        let row = self.get(&db, id)?;
        self.info(&db, row)
    }

    /// Couleur, étiquettes et archivage.
    pub fn set(
        &self,
        id: &str,
        color: Option<&str>,
        tags: &[String],
        archived: bool,
    ) -> Result<CollectionInfo, CoreError> {
        let mut db = self.db();
        self.get(&db, id)?;
        db.set_collection(id, color, tags, archived)?;
        let row = self.get(&db, id)?;
        self.info(&db, row)
    }

    pub fn toggle_favorite(&self, item: &ItemRef) -> Result<bool, CoreError> {
        let db = self.db();
        self.get(&db, &item.collection_id)?;
        db.toggle_favorite(item)
    }

    pub fn favorites(&self) -> Result<Vec<ItemRef>, CoreError> {
        self.db().favorites()
    }

    pub fn reorder_favorites(&self, order: &[ItemRef]) -> Result<Vec<ItemRef>, CoreError> {
        let mut db = self.db();
        db.reorder_favorites(order)?;
        db.favorites()
    }

    /// Note l'ouverture d'une collection ou d'un de ses éléments.
    pub fn opened(&self, item: &ItemRef) -> Result<(), CoreError> {
        let mut db = self.db();
        self.get(&db, &item.collection_id)?;
        db.push_recent(item)
    }

    pub fn recents(&self) -> Result<Vec<ItemRef>, CoreError> {
        self.db().recents()
    }

    /// Variables globales (plan 14), communes à toutes les collections.
    pub fn globals(&self) -> Result<Vec<GlobalVariable>, CoreError> {
        self.db().globals()
    }

    pub fn set_global(&self, name: &str, value: &str, secret: bool) -> Result<(), CoreError> {
        self.db().set_global(name, value, secret)
    }

    pub fn delete_global(&self, name: &str) -> Result<(), CoreError> {
        self.db().delete_global(name)
    }

    pub fn ui_state(&self, key: &str) -> Result<Option<String>, CoreError> {
        self.db().ui_state(key)
    }

    pub fn set_ui_state(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.db().set_ui_state(key, value)
    }

    /// Liste exportée en YAML : `[{ path, remote, name, tags, color, favorite }]`.
    pub fn export(&self) -> Result<String, CoreError> {
        let entries: Vec<ListEntry> = self
            .list()?
            .into_iter()
            .map(|c| ListEntry {
                remote: uf_git::remote_url(Path::new(&c.row.path)),
                path: c.row.path,
                name: Some(c.row.name),
                tags: c.row.tags,
                color: c.row.color,
                favorite: c.favorite,
                extra: Map::new(),
            })
            .collect();
        Ok(yaml::emit(&yaml::Document {
            header: String::new(),
            root: entries.to_node(),
        }))
    }

    /// Importe une liste exportée. Une collection absente du disque et qui a un
    /// `remote` est reclonée dans `clone_into` ; une erreur n'arrête pas les autres.
    pub fn import(
        &self,
        text: &str,
        clone_into: &Path,
        mut progress: impl FnMut(&str, Progress),
        cancel: &AtomicBool,
    ) -> Result<ImportReport, CoreError> {
        let root = yaml::parse(text)?.root;
        let entries = match root {
            Node::Seq(_) => Vec::<ListEntry>::from_node(root, "")?,
            other => Vec::<ListEntry>::from_node(Node::Seq(vec![other]), "")?,
        };
        let mut report = ImportReport::default();
        for entry in entries {
            let dir = PathBuf::from(&entry.path);
            let result = if dir.join("ufetch.yaml").is_file() {
                self.add(&dir)
            } else if let Some(remote) = &entry.remote {
                let name = entry.name.clone().unwrap_or_else(|| {
                    dir.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                });
                let target = free_dir(clone_into, &name);
                self.clone(remote, &target, |p| progress(&name, p), cancel)
            } else {
                Err(CoreError::new("collection-not-found").arg("path", entry.path.clone()))
            };
            match result.and_then(|added| self.apply_entry(&entry, added.collection)) {
                Ok(info) => report.added.push(info),
                Err(err) if err.code == "git-cancelled" => return Err(err),
                Err(err) => report.errors.push(err),
            }
        }
        Ok(report)
    }

    fn apply_entry(
        &self,
        entry: &ListEntry,
        info: CollectionInfo,
    ) -> Result<CollectionInfo, CoreError> {
        let id = info.row.id.clone();
        let mut info = self.set(&id, entry.color.as_deref(), &entry.tags, info.row.archived)?;
        if entry.favorite && !info.favorite {
            info.favorite = self.toggle_favorite(&ItemRef {
                kind: ItemKind::Collection,
                collection_id: id,
                item_id: String::new(),
            })?;
        }
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("uf-collections-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn manager() -> Collections {
        Collections::in_memory().unwrap()
    }

    #[test]
    fn ids_are_unique_and_sortable() {
        let a = new_id();
        let b = new_id();
        assert_eq!(a.len(), 26);
        assert_ne!(a, b);
    }

    #[test]
    fn names_repositories() {
        assert_eq!(repo_name("https://host/team/api.git"), "api");
        assert_eq!(repo_name("git@host:team/api.git"), "api");
        assert_eq!(repo_name("git@host:api"), "api");
        assert_eq!(repo_name("C:\\repos\\shop.git\\"), "shop");
        assert_eq!(repo_name(""), "collection");
    }

    #[test]
    fn expands_home() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_home("~/x"), home.join("x"));
        assert_eq!(expand_home("~"), home);
        assert_eq!(expand_home("/abs"), PathBuf::from("/abs"));
        assert_eq!(expand_home("~other"), PathBuf::from("~other"));
    }

    #[test]
    fn creates_a_canonical_committed_collection() {
        let root = temp("create");
        let dir = free_dir(&root, "Mon API");
        assert_eq!(dir, root.join("mon-api"));
        let m = manager();
        let added = m.create(&dir, "Mon API").unwrap();
        assert!(added.warnings.is_empty(), "{:?}", added.warnings);
        assert_eq!(added.collection.row.name, "Mon API");
        assert!(added.collection.branch.is_some());
        for file in ["ufetch.yaml", "collection/_folder.yaml"] {
            let text = std::fs::read_to_string(dir.join(file)).unwrap();
            assert!(uf_store::file::is_formatted(file, &text).unwrap(), "{file}");
        }
        assert!(dir.join("environments").is_dir());
        assert_eq!(
            std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
            GITIGNORE
        );
        assert_eq!(git(&dir, &["log", "--format=%s"]).trim(), INITIAL_COMMIT);
        assert_eq!(free_dir(&root, "Mon API"), root.join("mon-api-2"));
        assert_eq!(
            m.create(&dir, "x").unwrap_err().code,
            "collection-dir-not-empty"
        );

        // Rien du gestionnaire n'apparaît dans `git status`.
        let id = added.collection.row.id.clone();
        m.set(&id, Some("#336699"), &["web".into()], false).unwrap();
        let item = ItemRef {
            kind: ItemKind::Collection,
            collection_id: id.clone(),
            item_id: String::new(),
        };
        assert!(m.toggle_favorite(&item).unwrap());
        m.opened(&item).unwrap();
        m.set_ui_state("shell", "{}").unwrap();
        assert_eq!(git(&dir, &["status", "--porcelain", "--ignored"]), "");
        assert!(m.has_unpushed(&id).unwrap(), "commit initial jamais poussé");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn adds_relocates_and_removes() {
        let root = temp("add");
        let dir = root.join("c");
        create(&dir, "C").unwrap();
        std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
        let m = manager();
        let added = m.add(&dir).unwrap();
        let codes: Vec<_> = added.warnings.iter().map(|w| w.code.as_str()).collect();
        assert_eq!(codes, ["collection-local-state-tracked"]);
        assert_eq!(
            m.add(&dir).unwrap().collection.row.id,
            added.collection.row.id
        );
        assert_eq!(m.add(&root).unwrap_err().code, "collection-not-found");

        let id = added.collection.row.id;
        let moved = root.join("moved");
        std::fs::rename(&dir, &moved).unwrap();
        assert!(m.list().unwrap()[0].missing);
        let other = root.join("other");
        create(&other, "Other").unwrap();
        assert_eq!(
            m.relocate(&id, &other).unwrap_err().code,
            "collection-id-mismatch"
        );
        assert!(!m.relocate(&id, &moved).unwrap().missing);

        assert!(m.has_unpushed(&id).unwrap(), "gitignore modifié");
        m.remove(&id, false).unwrap();
        assert!(moved.exists());
        let id = m.add(&moved).unwrap().collection.row.id;
        m.remove(&id, true).unwrap();
        assert!(!moved.exists());
        assert!(m.list().unwrap().is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn scripts_are_approved_for_a_collection_and_its_current_folder_only() {
        let root = temp("trust");
        let m = manager();
        let created = m.create(&root.join("created"), "Créée").unwrap();
        assert!(
            created.collection.trusted,
            "une collection créée dans l'app est approuvée"
        );

        // Ajoutée (ou clonée) : jamais approuvée tant que l'utilisateur n'a pas confirmé.
        let existing = root.join("existing");
        create(&existing, "Existante").unwrap();
        let added = m.add(&existing).unwrap();
        assert!(!added.collection.trusted);
        let id = added.collection.row.id.clone();
        assert!(!m.is_trusted(&id).unwrap());
        let approved = m.set_trusted(&id, true).unwrap();
        assert!(approved.trusted);
        assert!(m.is_trusted(&id).unwrap());

        // Déplacée : le chemin fait partie de l'approbation, elle est redemandée.
        let moved = root.join("moved");
        std::fs::rename(&existing, &moved).unwrap();
        assert!(!m.relocate(&id, &moved).unwrap().trusted);
        assert!(!m.is_trusted(&id).unwrap());

        // Retirer l'approbation la retire réellement.
        m.set_trusted(&id, true).unwrap();
        assert!(!m.set_trusted(&id, false).unwrap().trusted);
        assert!(!m.is_trusted(&id).unwrap());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn warns_about_a_parent_repository() {
        let root = temp("parent");
        uf_git::init(&root).unwrap();
        let dir = root.join("api");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ufetch.yaml"), "format: 1\nid: X\nname: X\n").unwrap();
        std::fs::write(dir.join(".gitignore"), GITIGNORE).unwrap();
        let codes: Vec<_> = inspect(&dir)
            .unwrap()
            .warnings
            .into_iter()
            .map(|w| w.code)
            .collect();
        assert_eq!(codes, ["collection-in-parent-repo"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn export_then_import_on_a_blank_machine_reclones() {
        let root = temp("export");
        let source = root.join("source");
        create(&source, "Shop").unwrap();
        git(&root, &["clone", "--quiet", "--bare", "source", "shop.git"]);
        let bare = root.join("shop.git");
        let work = root.join("work");
        let m = manager();
        let added = m
            .clone(
                &bare.to_string_lossy(),
                &work,
                |_| {},
                &AtomicBool::new(false),
            )
            .unwrap();
        let id = added.collection.row.id.clone();
        m.set(&id, None, &["shop".into()], false).unwrap();
        m.toggle_favorite(&ItemRef {
            kind: ItemKind::Collection,
            collection_id: id.clone(),
            item_id: String::new(),
        })
        .unwrap();
        let exported = m.export().unwrap();
        assert!(exported.contains("favorite: true"), "{exported}");
        assert!(exported.contains("remote: "), "{exported}");

        // Machine vierge : base vide, dossier absent.
        std::fs::remove_dir_all(&work).unwrap();
        let blank = manager();
        let into = root.join("into");
        let mut phases = 0;
        let report = blank
            .import(
                &exported,
                &into,
                |_, _| phases += 1,
                &AtomicBool::new(false),
            )
            .unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let info = &report.added[0];
        assert_eq!(info.row.id, id);
        assert_eq!(info.row.tags, ["shop"]);
        assert!(info.favorite);
        assert_eq!(Path::new(&info.row.path), into.join("shop"));
        assert!(into.join("shop/ufetch.yaml").is_file());

        let bad = blank
            .import(
                "- path: /nowhere/at/all\n",
                &into,
                |_, _| {},
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(bad.errors[0].code, "collection-not-found");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
