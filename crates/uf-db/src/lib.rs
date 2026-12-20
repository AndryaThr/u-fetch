//! État local en SQLite : historique, cache d'index, jetons (ADR-07).
//!
//! Crate de **plateforme** : non compilée pour le web.
//!
//! Deux bases :
//! - [`Db`], la base **globale** de l'utilisateur (plan 11) : collections
//!   connues, favoris, récents, variables globales et état de l'interface ;
//! - [`LocalDb`], la base **locale** d'une collection (`.ufetch/local.db`,
//!   ignorée par git) : cache d'index (plan 12).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uf_model::CoreError;

/// Migrations de la base globale, une par version (`PRAGMA user_version`). Ne
/// jamais modifier une migration publiée : en ajouter une.
const MIGRATIONS: &[&str] = &[
    // 1 : base du gestionnaire de collections.
    "CREATE TABLE collections (
        id TEXT PRIMARY KEY,
        path TEXT NOT NULL UNIQUE,
        name TEXT NOT NULL,
        color TEXT,
        archived INTEGER NOT NULL DEFAULT 0,
        added_at INTEGER NOT NULL,
        last_opened_at INTEGER
    );
    CREATE TABLE collection_tags (
        collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
        tag TEXT NOT NULL,
        PRIMARY KEY (collection_id, tag)
    );
    CREATE TABLE favorites (
        kind TEXT NOT NULL,
        collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
        item_id TEXT NOT NULL DEFAULT '',
        position INTEGER NOT NULL,
        PRIMARY KEY (kind, collection_id, item_id)
    );
    CREATE TABLE recents (
        kind TEXT NOT NULL,
        collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
        item_id TEXT NOT NULL DEFAULT '',
        opened_at INTEGER NOT NULL,
        PRIMARY KEY (kind, collection_id, item_id)
    );
    CREATE TABLE globals (
        name TEXT PRIMARY KEY,
        value TEXT NOT NULL,
        secret INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE ui_state (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );",
];

/// Migrations de la base locale d'une collection.
const LOCAL_MIGRATIONS: &[&str] = &[
    // 1 : cache d'index. `entry` : nœud sérialisé (JSON), absent pour un fichier hors de l'arbre.
    "CREATE TABLE index_cache (
        path TEXT PRIMARY KEY,
        mtime INTEGER NOT NULL,
        size INTEGER NOT NULL,
        entry TEXT
    );",
];

/// Récents conservés par type d'élément.
pub const MAX_RECENTS: usize = 50;

fn db_error(err: rusqlite::Error) -> CoreError {
    CoreError::new("db-failed").arg("reason", err.to_string())
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Variable globale de la base globale (plan 14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GlobalVariable {
    pub name: String,
    pub value: String,
    pub secret: bool,
}

/// Type d'élément favori ou récent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Collection,
    Request,
    Automation,
}

impl ItemKind {
    fn as_str(self) -> &'static str {
        match self {
            ItemKind::Collection => "collection",
            ItemKind::Request => "request",
            ItemKind::Automation => "automation",
        }
    }

    fn parse(text: &str) -> Option<ItemKind> {
        [
            ItemKind::Collection,
            ItemKind::Request,
            ItemKind::Automation,
        ]
        .into_iter()
        .find(|k| k.as_str() == text)
    }
}

/// Collection connue. Les dates sont en millisecondes Unix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct CollectionRow {
    pub id: String,
    pub path: String,
    pub name: String,
    pub color: Option<String>,
    pub archived: bool,
    pub tags: Vec<String>,
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub added_at: i64,
    #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
    pub last_opened_at: Option<i64>,
}

/// Élément favori ou récent : une collection (`item_id` vide) ou un élément d'une collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub kind: ItemKind,
    pub collection_id: String,
    #[serde(default)]
    pub item_id: String,
}

/// Ouvre un fichier de base, dossiers créés, lisible par l'utilisateur seul.
fn open_file(path: &Path) -> Result<Connection, CoreError> {
    let io = |e: std::io::Error| {
        CoreError::new("io")
            .arg("path", path.display().to_string())
            .arg("message", e.to_string())
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let conn = Connection::open(path).map_err(db_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(io)?;
    }
    Ok(conn)
}

fn version(conn: &Connection) -> Result<usize, CoreError> {
    let v: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(db_error)?;
    Ok(usize::try_from(v).unwrap_or(0))
}

/// Réglages de connexion puis migrations manquantes, chacune dans sa transaction.
fn init(mut conn: Connection, migrations: &[&str]) -> Result<Connection, CoreError> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
        .map_err(db_error)?;
    let current = version(&conn)?;
    if current > migrations.len() {
        return Err(CoreError::new("db-too-new")
            .arg("found", current)
            .arg("supported", migrations.len()));
    }
    for (index, sql) in migrations.iter().enumerate().skip(current) {
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch(sql).map_err(db_error)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(conn)
}

/// Base globale ouverte.
#[derive(Debug)]
pub struct Db {
    conn: Connection,
}

impl Db {
    /// Ouvre (ou crée) la base et applique les migrations manquantes. Le
    /// fichier n'est lisible que par l'utilisateur (0600 ; sous Windows, le
    /// dossier `%LOCALAPPDATA%` est déjà réservé à l'utilisateur).
    pub fn open(path: &Path) -> Result<Db, CoreError> {
        Ok(Db {
            conn: init(open_file(path)?, MIGRATIONS)?,
        })
    }

    /// Base en mémoire (tests).
    pub fn open_in_memory() -> Result<Db, CoreError> {
        Ok(Db {
            conn: init(Connection::open_in_memory().map_err(db_error)?, MIGRATIONS)?,
        })
    }

    /// Version du schéma.
    pub fn version(&self) -> Result<usize, CoreError> {
        version(&self.conn)
    }

    // --- Collections ---

    pub fn add_collection(&self, id: &str, path: &str, name: &str) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO collections (id, path, name, added_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, path, name, now()],
            )
            .map_err(db_error)
            .map(drop)
    }

    fn tags(&self, id: &str) -> Result<Vec<String>, CoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT tag FROM collection_tags WHERE collection_id = ?1 ORDER BY tag")
            .map_err(db_error)?;
        stmt.query_map([id], |r| r.get(0))
            .map_err(db_error)?
            .collect::<Result<_, _>>()
            .map_err(db_error)
    }

    fn query_collections(
        &self,
        filter: &str,
        args: impl rusqlite::Params,
    ) -> Result<Vec<CollectionRow>, CoreError> {
        let sql = format!(
            "SELECT id, path, name, color, archived, added_at, last_opened_at
             FROM collections {filter} ORDER BY name COLLATE NOCASE, id"
        );
        let mut stmt = self.conn.prepare(&sql).map_err(db_error)?;
        let rows: Vec<CollectionRow> = stmt
            .query_map(args, |r| {
                Ok(CollectionRow {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    name: r.get(2)?,
                    color: r.get(3)?,
                    archived: r.get(4)?,
                    tags: Vec::new(),
                    added_at: r.get(5)?,
                    last_opened_at: r.get(6)?,
                })
            })
            .map_err(db_error)?
            .collect::<Result<_, _>>()
            .map_err(db_error)?;
        rows.into_iter()
            .map(|mut row| {
                row.tags = self.tags(&row.id)?;
                Ok(row)
            })
            .collect()
    }

    /// Collections connues, par nom.
    pub fn collections(&self) -> Result<Vec<CollectionRow>, CoreError> {
        self.query_collections("", [])
    }

    pub fn collection(&self, id: &str) -> Result<Option<CollectionRow>, CoreError> {
        Ok(self
            .query_collections("WHERE id = ?1", [id])?
            .into_iter()
            .next())
    }

    pub fn collection_by_path(&self, path: &str) -> Result<Option<CollectionRow>, CoreError> {
        Ok(self
            .query_collections("WHERE path = ?1", [path])?
            .into_iter()
            .next())
    }

    /// Retire la collection et ses étiquettes, favoris et récents.
    pub fn remove_collection(&self, id: &str) -> Result<(), CoreError> {
        self.conn
            .execute("DELETE FROM collections WHERE id = ?1", [id])
            .map_err(db_error)
            .map(drop)
    }

    /// Remplace couleur, étiquettes et archivage.
    pub fn set_collection(
        &mut self,
        id: &str,
        color: Option<&str>,
        tags: &[String],
        archived: bool,
    ) -> Result<(), CoreError> {
        let tx = self.conn.transaction().map_err(db_error)?;
        tx.execute(
            "UPDATE collections SET color = ?2, archived = ?3 WHERE id = ?1",
            params![id, color, archived],
        )
        .map_err(db_error)?;
        tx.execute("DELETE FROM collection_tags WHERE collection_id = ?1", [id])
            .map_err(db_error)?;
        for tag in tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
            tx.execute(
                "INSERT OR IGNORE INTO collection_tags (collection_id, tag) VALUES (?1, ?2)",
                params![id, tag],
            )
            .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)
    }

    pub fn set_collection_path(&self, id: &str, path: &str) -> Result<(), CoreError> {
        self.conn
            .execute(
                "UPDATE collections SET path = ?2 WHERE id = ?1",
                params![id, path],
            )
            .map_err(db_error)
            .map(drop)
    }

    pub fn set_collection_name(&self, id: &str, name: &str) -> Result<(), CoreError> {
        self.conn
            .execute(
                "UPDATE collections SET name = ?2 WHERE id = ?1",
                params![id, name],
            )
            .map_err(db_error)
            .map(drop)
    }

    // --- Favoris ---

    /// Favoris, dans l'ordre choisi par l'utilisateur.
    pub fn favorites(&self) -> Result<Vec<ItemRef>, CoreError> {
        self.items(
            "SELECT kind, collection_id, item_id FROM favorites ORDER BY position",
            [],
        )
    }

    pub fn is_favorite(&self, item: &ItemRef) -> Result<bool, CoreError> {
        self.conn
            .query_row(
                "SELECT 1 FROM favorites WHERE kind = ?1 AND collection_id = ?2 AND item_id = ?3",
                params![item.kind.as_str(), item.collection_id, item.item_id],
                |_| Ok(()),
            )
            .optional()
            .map(|found| found.is_some())
            .map_err(db_error)
    }

    /// Ajoute (en fin de liste) ou retire un favori ; renvoie le nouvel état.
    pub fn toggle_favorite(&self, item: &ItemRef) -> Result<bool, CoreError> {
        let args = params![item.kind.as_str(), item.collection_id, item.item_id];
        let removed = self
            .conn
            .execute(
                "DELETE FROM favorites WHERE kind = ?1 AND collection_id = ?2 AND item_id = ?3",
                args,
            )
            .map_err(db_error)?;
        if removed > 0 {
            return Ok(false);
        }
        self.conn
            .execute(
                "INSERT INTO favorites (kind, collection_id, item_id, position)
                 VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position) + 1, 0) FROM favorites))",
                args,
            )
            .map_err(db_error)?;
        Ok(true)
    }

    /// Range les favoris dans l'ordre de `order` ; ceux qui n'y figurent pas suivent.
    pub fn reorder_favorites(&mut self, order: &[ItemRef]) -> Result<(), CoreError> {
        let mut all = self.favorites()?;
        all.sort_by_key(|f| order.iter().position(|o| o == f).unwrap_or(usize::MAX));
        let tx = self.conn.transaction().map_err(db_error)?;
        for (position, f) in all.iter().enumerate() {
            tx.execute(
                "UPDATE favorites SET position = ?4
                 WHERE kind = ?1 AND collection_id = ?2 AND item_id = ?3",
                params![f.kind.as_str(), f.collection_id, f.item_id, position as i64],
            )
            .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)
    }

    // --- Récents ---

    /// Note l'ouverture d'un élément (et de sa collection).
    pub fn push_recent(&mut self, item: &ItemRef) -> Result<(), CoreError> {
        let at = now();
        let tx = self.conn.transaction().map_err(db_error)?;
        tx.execute(
            "INSERT INTO recents (kind, collection_id, item_id, opened_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (kind, collection_id, item_id) DO UPDATE SET opened_at = excluded.opened_at",
            params![item.kind.as_str(), item.collection_id, item.item_id, at],
        )
        .map_err(db_error)?;
        tx.execute(
            "DELETE FROM recents WHERE kind = ?1 AND rowid NOT IN
             (SELECT rowid FROM recents WHERE kind = ?1 ORDER BY opened_at DESC, rowid DESC LIMIT ?2)",
            params![item.kind.as_str(), MAX_RECENTS as i64],
        )
        .map_err(db_error)?;
        tx.execute(
            "UPDATE collections SET last_opened_at = ?2 WHERE id = ?1",
            params![item.collection_id, at],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)
    }

    /// Derniers éléments ouverts, du plus récent au plus ancien.
    pub fn recents(&self) -> Result<Vec<ItemRef>, CoreError> {
        self.items(
            "SELECT kind, collection_id, item_id FROM recents ORDER BY opened_at DESC, rowid DESC",
            [],
        )
    }

    fn items(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<ItemRef>, CoreError> {
        let mut stmt = self.conn.prepare(sql).map_err(db_error)?;
        let rows: Vec<(String, String, String)> = stmt
            .query_map(args, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(db_error)?
            .collect::<Result<_, _>>()
            .map_err(db_error)?;
        Ok(rows
            .into_iter()
            .filter_map(|(kind, collection_id, item_id)| {
                Some(ItemRef {
                    kind: ItemKind::parse(&kind)?,
                    collection_id,
                    item_id,
                })
            })
            .collect())
    }

    // --- Variables globales (plan 14) ---

    /// Variables globales, par nom. Leur valeur vit dans la base globale, jamais
    /// dans une collection.
    pub fn globals(&self) -> Result<Vec<GlobalVariable>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT name, value, secret FROM globals ORDER BY name COLLATE NOCASE, name")
            .map_err(db_error)?;
        stmt.query_map([], |r| {
            Ok(GlobalVariable {
                name: r.get(0)?,
                value: r.get(1)?,
                secret: r.get::<_, i64>(2)? != 0,
            })
        })
        .map_err(db_error)?
        .collect::<Result<_, _>>()
        .map_err(db_error)
    }

    pub fn set_global(&self, name: &str, value: &str, secret: bool) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO globals (name, value, secret) VALUES (?1, ?2, ?3)
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value, secret = excluded.secret",
                params![name, value, secret],
            )
            .map_err(db_error)
            .map(drop)
    }

    pub fn delete_global(&self, name: &str) -> Result<(), CoreError> {
        self.conn
            .execute("DELETE FROM globals WHERE name = ?1", [name])
            .map_err(db_error)
            .map(drop)
    }

    // --- État de l'interface ---

    pub fn ui_state(&self, key: &str) -> Result<Option<String>, CoreError> {
        self.conn
            .query_row("SELECT value FROM ui_state WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db_error)
    }

    pub fn set_ui_state(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO ui_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(db_error)
            .map(drop)
    }
}

/// Fichier connu du cache d'index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedFile {
    pub path: String,
    pub mtime: u64,
    pub size: u64,
    /// Nœud sérialisé ; `None` pour un fichier lu qui n'est pas dans l'arbre.
    pub entry: Option<String>,
}

/// Base locale d'une collection (`.ufetch/local.db`).
#[derive(Debug)]
pub struct LocalDb {
    conn: Connection,
}

impl LocalDb {
    pub fn open(path: &Path) -> Result<LocalDb, CoreError> {
        Ok(LocalDb {
            conn: init(open_file(path)?, LOCAL_MIGRATIONS)?,
        })
    }

    pub fn open_in_memory() -> Result<LocalDb, CoreError> {
        Ok(LocalDb {
            conn: init(
                Connection::open_in_memory().map_err(db_error)?,
                LOCAL_MIGRATIONS,
            )?,
        })
    }

    /// Tout le cache d'index.
    pub fn cached_files(&self) -> Result<Vec<CachedFile>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, mtime, size, entry FROM index_cache")
            .map_err(db_error)?;
        stmt.query_map([], |r| {
            Ok(CachedFile {
                path: r.get(0)?,
                mtime: u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                size: u64::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                entry: r.get(3)?,
            })
        })
        .map_err(db_error)?
        .collect::<Result<_, _>>()
        .map_err(db_error)
    }

    /// Met à jour le cache en une transaction.
    pub fn update_cache(
        &mut self,
        upserts: &[CachedFile],
        removed: &[String],
    ) -> Result<(), CoreError> {
        let tx = self.conn.transaction().map_err(db_error)?;
        {
            let mut put = tx
                .prepare_cached(
                    "INSERT INTO index_cache (path, mtime, size, entry) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (path) DO UPDATE SET mtime = excluded.mtime,
                     size = excluded.size, entry = excluded.entry",
                )
                .map_err(db_error)?;
            for f in upserts {
                put.execute(params![
                    f.path,
                    i64::try_from(f.mtime).unwrap_or(i64::MAX),
                    i64::try_from(f.size).unwrap_or(i64::MAX),
                    f.entry
                ])
                .map_err(db_error)?;
            }
            let mut del = tx
                .prepare_cached("DELETE FROM index_cache WHERE path = ?1")
                .map_err(db_error)?;
            for path in removed {
                del.execute([path]).map_err(db_error)?;
            }
        }
        tx.commit().map_err(db_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection(kind: ItemKind, id: &str, item: &str) -> ItemRef {
        ItemRef {
            kind,
            collection_id: id.into(),
            item_id: item.into(),
        }
    }

    fn sample() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.add_collection("B", "/b", "beta").unwrap();
        db.add_collection("A", "/a", "Alpha").unwrap();
        db
    }

    #[test]
    fn migrates_an_empty_database_idempotently() {
        let dir = std::env::temp_dir().join(format!("uf-db-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("nested/global.db");
        let db = Db::open(&path).unwrap();
        assert_eq!(db.version().unwrap(), MIGRATIONS.len());
        db.add_collection("A", "/a", "a").unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        assert_eq!(db.version().unwrap(), MIGRATIONS.len());
        assert_eq!(db.collections().unwrap().len(), 1);
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_a_newer_schema() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert_eq!(init(conn, MIGRATIONS).unwrap_err().code, "db-too-new");
    }

    #[test]
    fn stores_collections_with_tags() {
        let mut db = sample();
        let names: Vec<_> = db
            .collections()
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["Alpha", "beta"]);
        db.set_collection(
            "A",
            Some("#ff0000"),
            &["web".into(), " api ".into(), "".into()],
            true,
        )
        .unwrap();
        let a = db.collection("A").unwrap().unwrap();
        assert_eq!(a.tags, ["api", "web"]);
        assert_eq!(a.color.as_deref(), Some("#ff0000"));
        assert!(a.archived);
        assert_eq!(
            db.add_collection("C", "/a", "dup").unwrap_err().code,
            "db-failed"
        );
        db.set_collection_path("A", "/moved").unwrap();
        assert_eq!(db.collection_by_path("/moved").unwrap().unwrap().id, "A");
        db.remove_collection("A").unwrap();
        assert!(db.collection("A").unwrap().is_none());
    }

    #[test]
    fn favorites_toggle_reorder_and_cascade() {
        let mut db = sample();
        let a = collection(ItemKind::Collection, "A", "");
        let b = collection(ItemKind::Collection, "B", "");
        let r = collection(ItemKind::Request, "A", "R1");
        for item in [&a, &b, &r] {
            assert!(db.toggle_favorite(item).unwrap());
        }
        assert_eq!(db.favorites().unwrap(), [a.clone(), b.clone(), r.clone()]);
        db.reorder_favorites(&[r.clone(), a.clone()]).unwrap();
        assert_eq!(db.favorites().unwrap(), [r.clone(), a.clone(), b.clone()]);
        assert!(!db.toggle_favorite(&b).unwrap());
        assert!(!db.is_favorite(&b).unwrap());
        db.remove_collection("A").unwrap();
        assert!(db.favorites().unwrap().is_empty());
    }

    #[test]
    fn recents_are_capped_and_update_last_opened() {
        let mut db = sample();
        for i in 0..MAX_RECENTS + 5 {
            db.push_recent(&collection(ItemKind::Request, "A", &i.to_string()))
                .unwrap();
        }
        db.push_recent(&collection(ItemKind::Collection, "B", ""))
            .unwrap();
        let recents = db.recents().unwrap();
        assert_eq!(recents.len(), MAX_RECENTS + 1);
        assert_eq!(recents[0].collection_id, "B");
        assert_eq!(recents[1].item_id, (MAX_RECENTS + 4).to_string());
        assert!(
            db.collection("B")
                .unwrap()
                .unwrap()
                .last_opened_at
                .is_some()
        );
    }

    #[test]
    fn local_index_cache() {
        let mut db = LocalDb::open_in_memory().unwrap();
        let file = |path: &str, mtime| CachedFile {
            path: path.into(),
            mtime,
            size: 3,
            entry: Some("{}".into()),
        };
        db.update_cache(&[file("a", 1), file("b", 1)], &[]).unwrap();
        db.update_cache(&[file("a", 2)], &["b".into()]).unwrap();
        assert_eq!(db.cached_files().unwrap(), [file("a", 2)]);
    }

    #[test]
    fn keeps_ui_state() {
        let db = sample();
        assert_eq!(db.ui_state("shell").unwrap(), None);
        db.set_ui_state("shell", "{}").unwrap();
        db.set_ui_state("shell", "{\"a\":1}").unwrap();
        assert_eq!(db.ui_state("shell").unwrap().as_deref(), Some("{\"a\":1}"));
    }

    #[test]
    fn globals_are_upserted_sorted_and_deleted() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.globals().unwrap().is_empty());
        db.set_global("z", "last", false).unwrap();
        db.set_global("a", "first", true).unwrap();
        db.set_global("z", "updated", true).unwrap();
        let globals = db.globals().unwrap();
        assert_eq!(
            globals,
            vec![
                GlobalVariable {
                    name: "a".into(),
                    value: "first".into(),
                    secret: true
                },
                GlobalVariable {
                    name: "z".into(),
                    value: "updated".into(),
                    secret: true
                }
            ]
        );
        db.delete_global("a").unwrap();
        assert_eq!(db.globals().unwrap().len(), 1);
    }
}
