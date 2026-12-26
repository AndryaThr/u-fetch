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
    // 2 : collections dont les scripts sont approuvés (plan 26). L'approbation
    // vaut pour un dossier : déplacée, la collection doit être réapprouvée.
    "CREATE TABLE trusted_collections (
        collection_id TEXT PRIMARY KEY REFERENCES collections(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        approved_at INTEGER NOT NULL
    );",
    // 3 : planifications (plan 57) : registre local des tâches planifiées.
    "CREATE TABLE schedules (
        id TEXT PRIMARY KEY,
        target TEXT NOT NULL,
        collection TEXT NOT NULL,
        kind TEXT NOT NULL,
        spec TEXT NOT NULL,
        environment TEXT,
        profile TEXT,
        enabled INTEGER NOT NULL DEFAULT 1,
        created_at INTEGER NOT NULL,
        last_run INTEGER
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
    // 2 : historique des envois et recherche plein texte (plan 18).
    "CREATE TABLE history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        exec_id INTEGER NOT NULL,
        collection_id TEXT NOT NULL,
        item_id TEXT NOT NULL DEFAULT '',
        sent_at INTEGER NOT NULL,
        method TEXT NOT NULL,
        url TEXT NOT NULL,
        host TEXT NOT NULL,
        status INTEGER,
        duration_ms REAL NOT NULL DEFAULT 0,
        size REAL NOT NULL DEFAULT 0,
        request BLOB NOT NULL,
        response_meta BLOB,
        response_body BLOB,
        body_truncated INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX history_sent_at ON history(sent_at);
    CREATE INDEX history_status ON history(status);
    CREATE INDEX history_method ON history(method);
    CREATE INDEX history_host ON history(host);
    CREATE VIRTUAL TABLE history_fts USING fts5(
        url, request_text, response_text, tokenize = 'unicode61'
    );",
    // 3 : jar de cookies par collection (plan 19), une ligne JSON unique.
    "CREATE TABLE cookies (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        data TEXT NOT NULL
    );",
    // 4 : résultats des tests de scripts enregistrés avec l'historique (plan 27).
    "ALTER TABLE history ADD COLUMN tests TEXT;",
    // 5 : jetons OAuth 2 chiffrés (plan 28) ; jamais de jeton en clair.
    "CREATE TABLE oauth_tokens (
        collection_id TEXT NOT NULL,
        auth_key TEXT NOT NULL,
        access_token BLOB NOT NULL,
        refresh_token BLOB,
        expires_at INTEGER,
        scope TEXT,
        PRIMARY KEY (collection_id, auth_key)
    );",
    // 6 : exécution du runner à laquelle appartient l'envoi (plan 30).
    "ALTER TABLE history ADD COLUMN run_id TEXT;
    CREATE INDEX history_run_id ON history(run_id);",
    // 7 : rapports d'automatisations (plan 31), secrets déjà masqués.
    "CREATE TABLE automation_runs (
        run_id TEXT PRIMARY KEY,
        automation_id TEXT NOT NULL,
        started_at REAL NOT NULL,
        report TEXT NOT NULL
    );
    CREATE INDEX automation_runs_order ON automation_runs(automation_id, started_at);",
    // 8 : pagination interrompue à reprendre (plan 33), sans secret.
    "CREATE TABLE automation_state (
        automation_id TEXT PRIMARY KEY,
        state TEXT NOT NULL
    );",
    // 9 : chemins ignorés de la comparaison de réponses, par requête (plan 39).
    "CREATE TABLE response_diff_ignores (
        item_id TEXT NOT NULL,
        path TEXT NOT NULL,
        PRIMARY KEY (item_id, path)
    );",
    // 10 : exécutions du mode watch (plan 40), résultat JSON sans secret.
    "CREATE TABLE watch_runs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        target TEXT NOT NULL,
        started_at REAL NOT NULL,
        record TEXT NOT NULL
    );
    CREATE INDEX watch_runs_order ON watch_runs(target, started_at);",
    // 11 : sessions temps réel et leurs messages (plan 41), secrets déjà masqués.
    "CREATE TABLE rt_sessions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        item_id TEXT NOT NULL,
        protocol TEXT NOT NULL,
        url TEXT NOT NULL,
        started_at REAL NOT NULL,
        ended_at REAL,
        state TEXT NOT NULL DEFAULT 'connecting',
        handshake TEXT,
        sent INTEGER NOT NULL DEFAULT 0,
        received INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX rt_sessions_order ON rt_sessions(item_id, started_at);
    CREATE TABLE rt_messages (
        session_id INTEGER NOT NULL REFERENCES rt_sessions(id) ON DELETE CASCADE,
        seq INTEGER NOT NULL,
        event TEXT NOT NULL,
        PRIMARY KEY (session_id, seq)
    ) WITHOUT ROWID;",
    // 12 : appels des agents (plan 52), paramètres masqués, et leurs envois.
    "ALTER TABLE history ADD COLUMN origin TEXT;
    CREATE TABLE agent_calls (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        client TEXT NOT NULL,
        tool TEXT NOT NULL,
        params TEXT NOT NULL,
        error TEXT
    );",
];

/// Rapports conservés par automatisation.
pub const MAX_AUTOMATION_RUNS: usize = 20;

/// Appels d'agents conservés par collection.
pub const MAX_AGENT_CALLS: usize = 1000;

/// Résultats conservés par cible du mode watch.
pub const MAX_WATCH_RUNS: usize = 50;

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

/// Sous WASI, SQLite verrouille une base par un dossier `<base>.lock`. Une page fermée en
/// pleine écriture le laisse, et la base ne s'ouvrirait plus jamais. Un seul cœur tourne
/// par navigateur : à la première ouverture d'une base, ce dossier est forcément un reste.
#[cfg(target_os = "wasi")]
fn drop_stale_lock(path: &Path) {
    use std::collections::HashSet;
    use std::sync::Mutex;
    static OPENED: Mutex<Option<HashSet<std::path::PathBuf>>> = Mutex::new(None);
    // Le dossier existe déjà ; le fichier, pas toujours.
    let path = match (path.parent().map(Path::canonicalize), path.file_name()) {
        (Some(Ok(dir)), Some(name)) => dir.join(name),
        _ => path.to_owned(),
    };
    let mut opened = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    if opened.get_or_insert_default().insert(path.clone()) {
        let mut lock = path.into_os_string();
        lock.push(".lock");
        // Absent le plus souvent.
        let _ = std::fs::remove_dir(lock);
    }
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
    #[cfg(target_os = "wasi")]
    drop_stale_lock(path);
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

    /// Vrai si les scripts de la collection sont approuvés pour ce dossier.
    pub fn is_trusted(&self, collection_id: &str, path: &str) -> Result<bool, CoreError> {
        self.conn
            .query_row(
                "SELECT 1 FROM trusted_collections WHERE collection_id = ?1 AND path = ?2",
                params![collection_id, path],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(db_error)
    }

    /// Approuve (ou retire l'approbation) des scripts d'une collection.
    pub fn set_trusted(
        &self,
        collection_id: &str,
        path: &str,
        trusted: bool,
    ) -> Result<(), CoreError> {
        if trusted {
            self.conn
                .execute(
                    "INSERT INTO trusted_collections (collection_id, path, approved_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(collection_id) DO UPDATE SET path = ?2, approved_at = ?3",
                    params![collection_id, path, now()],
                )
                .map_err(db_error)?;
        } else {
            self.conn
                .execute(
                    "DELETE FROM trusted_collections WHERE collection_id = ?1",
                    params![collection_id],
                )
                .map_err(db_error)?;
        }
        Ok(())
    }

    pub fn ui_state(&self, key: &str) -> Result<Option<String>, CoreError> {
        self.conn
            .query_row("SELECT value FROM ui_state WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db_error)
    }

    /// Planifications enregistrées (plan 57).
    pub fn schedules(&self) -> Result<Vec<ScheduleRow>, CoreError> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT id, target, collection, kind, spec, environment, profile, enabled, created_at, last_run
                 FROM schedules ORDER BY created_at, id",
            )
            .map_err(db_error)?;
        statement
            .query_map([], |row| {
                Ok(ScheduleRow {
                    id: row.get(0)?,
                    target: row.get(1)?,
                    collection: row.get(2)?,
                    kind: row.get(3)?,
                    spec: row.get(4)?,
                    environment: row.get(5)?,
                    profile: row.get(6)?,
                    enabled: row.get::<_, i64>(7)? != 0,
                    created_at: row.get(8)?,
                    last_run: row.get(9)?,
                })
            })
            .and_then(Iterator::collect)
            .map_err(db_error)
    }

    pub fn schedule(&self, id: &str) -> Result<Option<ScheduleRow>, CoreError> {
        Ok(self.schedules()?.into_iter().find(|row| row.id == id))
    }

    pub fn add_schedule(&self, row: &ScheduleRow) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO schedules (id, target, collection, kind, spec, environment, profile, enabled, created_at, last_run)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    row.id,
                    row.target,
                    row.collection,
                    row.kind,
                    row.spec,
                    row.environment,
                    row.profile,
                    i64::from(row.enabled),
                    row.created_at,
                    row.last_run
                ],
            )
            .map_err(db_error)
            .map(drop)
    }

    pub fn set_schedule_enabled(&self, id: &str, enabled: bool) -> Result<bool, CoreError> {
        Ok(self
            .conn
            .execute(
                "UPDATE schedules SET enabled = ?2 WHERE id = ?1",
                params![id, i64::from(enabled)],
            )
            .map_err(db_error)?
            > 0)
    }

    pub fn remove_schedule(&self, id: &str) -> Result<bool, CoreError> {
        Ok(self
            .conn
            .execute("DELETE FROM schedules WHERE id = ?1", params![id])
            .map_err(db_error)?
            > 0)
    }

    pub fn touch_schedule(&self, id: &str, at: i64) -> Result<(), CoreError> {
        self.conn
            .execute(
                "UPDATE schedules SET last_run = ?2 WHERE id = ?1",
                params![id, at],
            )
            .map_err(db_error)
            .map(drop)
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

/// Planification locale (plan 57).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScheduleRow {
    pub id: String,
    /// Cible : collection, dossier ou automatisation.
    pub target: String,
    /// Racine de la collection.
    pub collection: String,
    /// `cron` ou `every`.
    pub kind: String,
    /// Expression cron ou durée en secondes.
    pub spec: String,
    pub environment: Option<String>,
    pub profile: Option<String>,
    pub enabled: bool,
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub created_at: i64,
    #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
    pub last_run: Option<i64>,
}

/// Ligne résumée de l'historique (plan 18).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryRow {
    pub id: f64,
    pub exec_id: f64,
    pub collection_id: String,
    pub item_id: String,
    pub sent_at: f64,
    pub method: String,
    pub url: String,
    pub host: String,
    pub status: Option<f64>,
    pub duration_ms: f64,
    pub size: f64,
    pub body_truncated: bool,
    /// Exécution du runner (plan 30) ; absent pour un envoi manuel.
    pub run_id: Option<String>,
    /// `mcp:<client>` pour l'envoi d'un agent ; absent pour l'utilisateur.
    pub origin: Option<String>,
}

/// Appel d'un outil par un agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AgentCall {
    /// Millisecondes Unix.
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub at: i64,
    pub client: String,
    pub tool: String,
    /// Paramètres en JSON, secrets déjà masqués.
    pub params: String,
    /// Code de l'erreur rendue à l'agent.
    pub error: Option<String>,
}

/// Nouvel envoi à ajouter à l'historique ; les blobs sont déjà encodés (zstd).
#[derive(Debug, Clone, Default)]
pub struct NewHistory {
    pub exec_id: i64,
    pub collection_id: String,
    pub item_id: String,
    pub sent_at: i64,
    pub method: String,
    pub url: String,
    pub host: String,
    pub status: Option<i64>,
    pub duration_ms: f64,
    pub size: f64,
    pub request: Vec<u8>,
    pub response_meta: Option<Vec<u8>>,
    pub response_body: Option<Vec<u8>>,
    pub body_truncated: bool,
    pub request_text: String,
    pub response_text: String,
    /// Tests de scripts, JSON (`[{ name, passed, error, line, skipped }]`).
    pub tests: Option<String>,
    /// Exécution du runner (plan 30) ; absent pour un envoi manuel.
    pub run_id: Option<String>,
    pub origin: Option<String>,
}

/// Filtres de recherche de l'historique.
#[derive(Debug, Clone, Default)]
pub struct HistoryFilter {
    pub text: Option<String>,
    pub status: Option<u16>,
    pub method: Option<String>,
    pub host: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub collection: Option<String>,
    /// N'garder que les envois d'une exécution du runner (plan 30).
    pub run: Option<String>,
    /// Envois d'un seul élément.
    pub item: Option<String>,
}

/// Entrée complète avec les blobs stockés.
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub row: HistoryRow,
    pub request: Vec<u8>,
    pub response_meta: Option<Vec<u8>>,
    pub response_body: Option<Vec<u8>>,
    pub tests: Option<String>,
}

/// Session temps réel archivée.
#[derive(Debug, Clone, PartialEq)]
pub struct RtSessionRow {
    pub id: f64,
    pub protocol: String,
    pub url: String,
    pub started_at: f64,
    pub ended_at: Option<f64>,
    pub state: String,
    /// JSON.
    pub handshake: Option<String>,
    pub sent: u32,
    pub received: u32,
}

fn history_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryRow> {
    Ok(HistoryRow {
        id: row.get::<_, i64>(0)? as f64,
        exec_id: row.get::<_, i64>(1)? as f64,
        collection_id: row.get(2)?,
        item_id: row.get(3)?,
        sent_at: row.get::<_, i64>(4)? as f64,
        method: row.get(5)?,
        url: row.get(6)?,
        host: row.get(7)?,
        status: row.get::<_, Option<i64>>(8)?.map(|value| value as f64),
        duration_ms: row.get(9)?,
        size: row.get(10)?,
        body_truncated: row.get::<_, i64>(11)? != 0,
        run_id: row.get(12)?,
        origin: row.get(13)?,
    })
}

const HISTORY_COLUMNS: &str = "h.id, h.exec_id, h.collection_id, h.item_id, h.sent_at, h.method, h.url, h.host, h.status, h.duration_ms, h.size, h.body_truncated, h.run_id, h.origin";

/// Échappe une requête utilisateur en termes FTS5 entre guillemets avec préfixe.
fn fts_query(text: &str) -> String {
    text.split_whitespace()
        .map(|term| format!("\"{}\"*", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" AND ")
}

impl LocalDb {
    /// Enregistre le rapport (JSON) d'une automatisation et oublie les plus anciens.
    pub fn automation_run_insert(
        &self,
        run_id: &str,
        automation_id: &str,
        started_at: f64,
        report: &str,
    ) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO automation_runs (run_id, automation_id, started_at, report)
                 VALUES (?1, ?2, ?3, ?4)",
                params![run_id, automation_id, started_at, report],
            )
            .map_err(db_error)?;
        self.conn
            .execute(
                "DELETE FROM automation_runs WHERE automation_id = ?1 AND run_id NOT IN (
                     SELECT run_id FROM automation_runs WHERE automation_id = ?1
                     ORDER BY started_at DESC LIMIT ?2)",
                params![automation_id, MAX_AUTOMATION_RUNS as i64],
            )
            .map_err(db_error)?;
        Ok(())
    }

    /// Rapports (JSON) d'une automatisation, du plus récent au plus ancien.
    pub fn automation_runs(&self, automation_id: &str) -> Result<Vec<String>, CoreError> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT report FROM automation_runs WHERE automation_id = ?1
                 ORDER BY started_at DESC",
            )
            .map_err(db_error)?;
        statement
            .query_map([automation_id], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(db_error)
    }

    /// Retient où reprendre une automatisation (JSON) ; `None` l'oublie.
    pub fn set_automation_state(
        &self,
        automation_id: &str,
        state: Option<&str>,
    ) -> Result<(), CoreError> {
        match state {
            Some(state) => self.conn.execute(
                "INSERT INTO automation_state (automation_id, state) VALUES (?1, ?2)
                 ON CONFLICT (automation_id) DO UPDATE SET state = excluded.state",
                params![automation_id, state],
            ),
            None => self.conn.execute(
                "DELETE FROM automation_state WHERE automation_id = ?1",
                [automation_id],
            ),
        }
        .map(drop)
        .map_err(db_error)
    }

    /// Enregistre le résultat (JSON) d'une exécution du mode watch et oublie
    /// les plus anciens.
    pub fn watch_run_insert(
        &self,
        target: &str,
        started_at: f64,
        record: &str,
    ) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO watch_runs (target, started_at, record) VALUES (?1, ?2, ?3)",
                params![target, started_at, record],
            )
            .map_err(db_error)?;
        self.conn
            .execute(
                "DELETE FROM watch_runs WHERE target = ?1 AND id NOT IN (
                     SELECT id FROM watch_runs WHERE target = ?1
                     ORDER BY started_at DESC, id DESC LIMIT ?2)",
                params![target, MAX_WATCH_RUNS as i64],
            )
            .map_err(db_error)?;
        Ok(())
    }

    /// Résultats (JSON) d'une cible du mode watch, du plus récent au plus
    /// ancien.
    pub fn watch_runs(&self, target: &str, limit: usize) -> Result<Vec<String>, CoreError> {
        let limit = limit.clamp(1, MAX_WATCH_RUNS) as i64;
        let mut statement = self
            .conn
            .prepare(
                "SELECT record FROM watch_runs WHERE target = ?1
                 ORDER BY started_at DESC, id DESC LIMIT ?2",
            )
            .map_err(db_error)?;
        statement
            .query_map(params![target, limit], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(db_error)
    }

    /// Commence l'archive d'une session temps réel ; rend son identifiant.
    pub fn rt_session_insert(
        &self,
        item_id: &str,
        protocol: &str,
        url: &str,
        started_at: f64,
    ) -> Result<f64, CoreError> {
        self.conn
            .execute(
                "INSERT INTO rt_sessions (item_id, protocol, url, started_at) VALUES (?1, ?2, ?3, ?4)",
                params![item_id, protocol, url, started_at],
            )
            .map_err(db_error)?;
        Ok(self.conn.last_insert_rowid() as f64)
    }

    /// Met à jour l'état d'une session ; un `handshake` absent garde l'ancien.
    pub fn rt_session_update(
        &self,
        id: f64,
        state: &str,
        handshake: Option<&str>,
        ended_at: Option<f64>,
        (sent, received): (u32, u32),
    ) -> Result<(), CoreError> {
        self.conn
            .execute(
                "UPDATE rt_sessions SET state = ?2, handshake = COALESCE(?3, handshake),
                     ended_at = ?4, sent = ?5, received = ?6 WHERE id = ?1",
                params![id as i64, state, handshake, ended_at, sent, received],
            )
            .map_err(db_error)?;
        Ok(())
    }

    /// Ajoute des messages (numéro, JSON) en une seule transaction.
    pub fn rt_messages_insert(
        &self,
        id: f64,
        events: impl IntoIterator<Item = (u32, String)>,
    ) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction().map_err(db_error)?;
        {
            let mut insert = tx
                .prepare_cached(
                    "INSERT INTO rt_messages (session_id, seq, event) VALUES (?1, ?2, ?3)",
                )
                .map_err(db_error)?;
            for (seq, event) in events {
                insert
                    .execute(params![id as i64, seq, event])
                    .map_err(db_error)?;
            }
        }
        tx.commit().map_err(db_error)
    }

    /// Sessions d'une requête, de la plus récente à la plus ancienne.
    pub fn rt_sessions(&self, item_id: &str) -> Result<Vec<RtSessionRow>, CoreError> {
        self.rt_select("item_id = ?1 ORDER BY started_at DESC, id DESC", [item_id])
    }

    pub fn rt_session(&self, id: f64) -> Result<Option<RtSessionRow>, CoreError> {
        Ok(self.rt_select("id = ?1", [id as i64])?.pop())
    }

    fn rt_select(
        &self,
        filter: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<RtSessionRow>, CoreError> {
        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT id, protocol, url, started_at, ended_at, state, handshake, sent, received
                 FROM rt_sessions WHERE {filter}"
            ))
            .map_err(db_error)?;
        statement
            .query_map(params, |row| {
                Ok(RtSessionRow {
                    id: row.get::<_, i64>(0)? as f64,
                    protocol: row.get(1)?,
                    url: row.get(2)?,
                    started_at: row.get(3)?,
                    ended_at: row.get(4)?,
                    state: row.get(5)?,
                    handshake: row.get(6)?,
                    sent: row.get(7)?,
                    received: row.get(8)?,
                })
            })
            .and_then(Iterator::collect)
            .map_err(db_error)
    }

    /// Messages (JSON) d'une session après le numéro `after`.
    pub fn rt_messages(&self, id: f64, after: u32, limit: u32) -> Result<Vec<String>, CoreError> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT event FROM rt_messages WHERE session_id = ?1 AND seq > ?2
                 ORDER BY seq LIMIT ?3",
            )
            .map_err(db_error)?;
        statement
            .query_map(params![id as i64, after, limit], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(db_error)
    }

    pub fn rt_session_delete(&self, id: f64) -> Result<(), CoreError> {
        self.conn
            .execute("DELETE FROM rt_sessions WHERE id = ?1", [id as i64])
            .map_err(db_error)?;
        Ok(())
    }

    /// Oublie les sessions commencées avant `before`, puis les plus anciennes
    /// au-delà de `max`.
    pub fn rt_prune(&self, before: Option<f64>, max: usize) -> Result<(), CoreError> {
        self.conn
            .execute(
                "DELETE FROM rt_sessions WHERE started_at < ?1 OR id NOT IN (
                     SELECT id FROM rt_sessions ORDER BY started_at DESC, id DESC LIMIT ?2)",
                params![before.unwrap_or(f64::MIN), max as i64],
            )
            .map_err(db_error)?;
        Ok(())
    }

    pub fn automation_state(&self, automation_id: &str) -> Result<Option<String>, CoreError> {
        self.conn
            .query_row(
                "SELECT state FROM automation_state WHERE automation_id = ?1",
                [automation_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error)
    }

    /// Note l'appel d'un agent ; les plus anciens partent.
    pub fn agent_call_insert(&self, call: &AgentCall) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO agent_calls (at, client, tool, params, error) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![call.at, call.client, call.tool, call.params, call.error],
            )
            .map_err(db_error)?;
        self.conn
            .execute(
                "DELETE FROM agent_calls WHERE id <= (SELECT MAX(id) FROM agent_calls) - ?1",
                [MAX_AGENT_CALLS as i64],
            )
            .map_err(db_error)?;
        Ok(())
    }

    /// Derniers appels des agents, du plus récent au plus ancien.
    pub fn agent_calls(&self, limit: u32) -> Result<Vec<AgentCall>, CoreError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT at, client, tool, params, error FROM agent_calls ORDER BY id DESC LIMIT ?1",
            )
            .map_err(db_error)?;
        let rows = stmt
            .query_map([limit], |row| {
                Ok(AgentCall {
                    at: row.get(0)?,
                    client: row.get(1)?,
                    tool: row.get(2)?,
                    params: row.get(3)?,
                    error: row.get(4)?,
                })
            })
            .map_err(db_error)?;
        rows.collect::<Result<_, _>>().map_err(db_error)
    }

    /// Ajoute un envoi à l'historique et à l'index plein texte.
    pub fn history_insert(&self, entry: &NewHistory) -> Result<f64, CoreError> {
        let tx = self.conn.unchecked_transaction().map_err(db_error)?;
        tx.execute(
                "INSERT INTO history (exec_id, collection_id, item_id, sent_at, method, url, host, status, duration_ms, size, request, response_meta, response_body, body_truncated, tests, run_id, origin)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    entry.exec_id,
                    entry.collection_id,
                    entry.item_id,
                    entry.sent_at,
                    entry.method,
                    entry.url,
                    entry.host,
                    entry.status,
                    entry.duration_ms,
                    entry.size,
                    entry.request,
                    entry.response_meta,
                    entry.response_body,
                    i64::from(entry.body_truncated),
                    entry.tests,
                    entry.run_id,
                    entry.origin,
                ],
            )
            .map_err(db_error)?;
        let id = tx.last_insert_rowid();
        tx.execute(
                "INSERT INTO history_fts (rowid, url, request_text, response_text) VALUES (?1, ?2, ?3, ?4)",
                params![id, entry.url, entry.request_text, entry.response_text],
            )
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(id as f64)
    }

    /// Recherche : FTS5 pour le texte, filtres exacts pour le reste, du plus récent au plus ancien.
    pub fn history_query(
        &self,
        filter: &HistoryFilter,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<HistoryRow>, CoreError> {
        let mut conditions: Vec<String> = Vec::new();
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        let mut add = |condition: &str, value: rusqlite::types::Value| {
            values.push(value);
            conditions.push(condition.replace('?', &format!("?{}", values.len())));
        };
        if let Some(status) = filter.status {
            add("h.status = ?", (status as i64).into());
        }
        if let Some(method) = &filter.method {
            add("h.method = ?", method.to_ascii_uppercase().into());
        }
        if let Some(host) = &filter.host {
            add("h.host = ?", host.clone().into());
        }
        if let Some(from) = filter.from {
            add("h.sent_at >= ?", from.into());
        }
        if let Some(to) = filter.to {
            add("h.sent_at <= ?", to.into());
        }
        if let Some(collection) = &filter.collection {
            add("h.collection_id = ?", collection.clone().into());
        }
        if let Some(run) = &filter.run {
            add("h.run_id = ?", run.clone().into());
        }
        if let Some(item) = &filter.item {
            add("h.item_id = ?", item.clone().into());
        }
        if let Some(text) = filter
            .text
            .as_deref()
            .filter(|text| !text.trim().is_empty())
        {
            add(
                "h.id IN (SELECT rowid FROM history_fts WHERE history_fts MATCH ?)",
                fts_query(text).into(),
            );
        }
        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };
        let limit_at = values.len() + 1;
        let offset_at = values.len() + 2;
        values.push(i64::from(limit).into());
        values.push(i64::from(offset).into());
        let sql = format!(
            "SELECT {HISTORY_COLUMNS} FROM history h {where_clause} ORDER BY h.sent_at DESC, h.id DESC LIMIT ?{limit_at} OFFSET ?{offset_at}"
        );
        let mut stmt = self.conn.prepare(&sql).map_err(db_error)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), history_row)
            .map_err(db_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_error)
    }

    /// Entrée complète par identifiant.
    pub fn history_get(&self, id: f64) -> Result<Option<HistoryEntry>, CoreError> {
        let sql = format!(
            "SELECT {HISTORY_COLUMNS}, h.request, h.response_meta, h.response_body, h.tests FROM history h WHERE h.id = ?1"
        );
        let mut stmt = self.conn.prepare(&sql).map_err(db_error)?;
        let mut rows = stmt
            .query_map(params![id as i64], |row| {
                Ok(HistoryEntry {
                    row: history_row(row)?,
                    request: row.get(14)?,
                    response_meta: row.get(15)?,
                    response_body: row.get(16)?,
                    tests: row.get(17)?,
                })
            })
            .map_err(db_error)?;
        rows.next().transpose().map_err(db_error)
    }

    /// Vide l'historique et son index FTS.
    pub fn history_clear(&self) -> Result<usize, CoreError> {
        let count = self
            .conn
            .execute("DELETE FROM history", [])
            .map_err(db_error)?;
        self.conn
            .execute("DELETE FROM history_fts", [])
            .map_err(db_error)?;
        Ok(count)
    }

    /// Supprime les entrées plus anciennes que `before` puis au-delà de `max_entries`.
    pub fn history_prune(
        &self,
        before: Option<i64>,
        max_entries: usize,
    ) -> Result<usize, CoreError> {
        let tx = self.conn.unchecked_transaction().map_err(db_error)?;
        let mut removed = 0usize;
        if let Some(before) = before {
            tx.execute(
                "DELETE FROM history_fts WHERE rowid IN (SELECT id FROM history WHERE sent_at < ?1)",
                [before],
            )
            .map_err(db_error)?;
            removed += tx
                .execute("DELETE FROM history WHERE sent_at < ?1", [before])
                .map_err(db_error)?;
        }
        let total: i64 = tx
            .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))
            .map_err(db_error)?;
        let excess = usize::try_from(total)
            .unwrap_or(0)
            .saturating_sub(max_entries);
        if excess > 0 {
            tx.execute(
                "DELETE FROM history_fts WHERE rowid IN (SELECT id FROM history ORDER BY sent_at ASC, id ASC LIMIT ?1)",
                [excess as i64],
            )
            .map_err(db_error)?;
            removed += tx
                .execute(
                    "DELETE FROM history WHERE id IN (SELECT id FROM history ORDER BY sent_at ASC, id ASC LIMIT ?1)",
                    [excess as i64],
                )
                .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
        Ok(removed)
    }

    /// Supprime une entrée par identifiant.
    pub fn history_delete(&self, id: f64) -> Result<bool, CoreError> {
        let tx = self.conn.unchecked_transaction().map_err(db_error)?;
        tx.execute(
            "DELETE FROM history_fts WHERE rowid = ?1",
            params![id as i64],
        )
        .map_err(db_error)?;
        let removed = tx
            .execute("DELETE FROM history WHERE id = ?1", params![id as i64])
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(removed > 0)
    }
}

/// Jetons OAuth 2 stockés pour une collection (blobs chiffrés AES-GCM).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthTokenRow {
    pub collection_id: String,
    pub auth_key: String,
    pub access_token: Vec<u8>,
    pub refresh_token: Option<Vec<u8>>,
    pub expires_at: Option<i64>,
    pub scope: Option<String>,
}

impl LocalDb {
    pub fn oauth_token_get(
        &self,
        collection_id: &str,
        auth_key: &str,
    ) -> Result<Option<OAuthTokenRow>, CoreError> {
        self.conn
            .query_row(
                "SELECT collection_id, auth_key, access_token, refresh_token, expires_at, scope
                 FROM oauth_tokens WHERE collection_id = ?1 AND auth_key = ?2",
                params![collection_id, auth_key],
                oauth_row,
            )
            .optional()
            .map_err(db_error)
    }

    pub fn oauth_tokens_list(&self, collection_id: &str) -> Result<Vec<OAuthTokenRow>, CoreError> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT collection_id, auth_key, access_token, refresh_token, expires_at, scope
                 FROM oauth_tokens WHERE collection_id = ?1 ORDER BY auth_key",
            )
            .map_err(db_error)?;
        let rows = statement
            .query_map(params![collection_id], oauth_row)
            .map_err(db_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_error)
    }

    pub fn oauth_token_set(&self, token: &OAuthTokenRow) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO oauth_tokens
                 (collection_id, auth_key, access_token, refresh_token, expires_at, scope)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(collection_id, auth_key) DO UPDATE SET
                   access_token = excluded.access_token,
                   refresh_token = excluded.refresh_token,
                   expires_at = excluded.expires_at,
                   scope = excluded.scope",
                params![
                    token.collection_id,
                    token.auth_key,
                    token.access_token,
                    token.refresh_token,
                    token.expires_at,
                    token.scope,
                ],
            )
            .map_err(db_error)?;
        Ok(())
    }

    pub fn oauth_token_delete(
        &self,
        collection_id: &str,
        auth_key: &str,
    ) -> Result<bool, CoreError> {
        let changed = self
            .conn
            .execute(
                "DELETE FROM oauth_tokens WHERE collection_id = ?1 AND auth_key = ?2",
                params![collection_id, auth_key],
            )
            .map_err(db_error)?;
        Ok(changed > 0)
    }
}

fn oauth_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<OAuthTokenRow> {
    Ok(OAuthTokenRow {
        collection_id: row.get(0)?,
        auth_key: row.get(1)?,
        access_token: row.get(2)?,
        refresh_token: row.get(3)?,
        expires_at: row.get(4)?,
        scope: row.get(5)?,
    })
}

impl LocalDb {
    /// Jar de cookies sérialisé (plan 19), s'il existe.
    pub fn cookies_load(&self) -> Result<Option<String>, CoreError> {
        self.conn
            .query_row("SELECT data FROM cookies WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(db_error)
    }

    /// Remplace le jar de cookies sérialisé.
    pub fn cookies_save(&self, json: &str) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT INTO cookies (id, data) VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET data = excluded.data",
                [json],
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
        let conn = init(open_file(path)?, LOCAL_MIGRATIONS)?;
        // Chaque envoi écrit ici : en WAL, sans attendre le disque à chaque
        // transaction, la base reste cohérente ; une coupure de courant ne
        // perdrait que les dernières lignes d'historique.
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(db_error)?;
        Ok(LocalDb { conn })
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

    /// Chemins ignorés de la comparaison de réponses de la requête `item_id`.
    pub fn response_diff_ignores(&self, item_id: &str) -> Result<Vec<String>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM response_diff_ignores WHERE item_id = ?1 ORDER BY path")
            .map_err(db_error)?;
        stmt.query_map([item_id], |row| row.get(0))
            .map_err(db_error)?
            .collect::<Result<Vec<String>, _>>()
            .map_err(db_error)
    }

    /// Ajoute un chemin ignoré (sans doublon).
    pub fn response_diff_ignore_add(&self, item_id: &str, path: &str) -> Result<(), CoreError> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO response_diff_ignores (item_id, path) VALUES (?1, ?2)",
                params![item_id, path],
            )
            .map_err(db_error)
            .map(drop)
    }

    /// Retire un chemin ignoré ; vrai s'il existait.
    pub fn response_diff_ignore_remove(
        &self,
        item_id: &str,
        path: &str,
    ) -> Result<bool, CoreError> {
        let rows = self
            .conn
            .execute(
                "DELETE FROM response_diff_ignores WHERE item_id = ?1 AND path = ?2",
                params![item_id, path],
            )
            .map_err(db_error)?;
        Ok(rows > 0)
    }

    /// Remplace toute la liste des chemins ignorés d'une requête.
    pub fn response_diff_ignores_set(
        &self,
        item_id: &str,
        paths: &[String],
    ) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction().map_err(db_error)?;
        tx.execute(
            "DELETE FROM response_diff_ignores WHERE item_id = ?1",
            [item_id],
        )
        .map_err(db_error)?;
        {
            let mut insert = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO response_diff_ignores (item_id, path) VALUES (?1, ?2)",
                )
                .map_err(db_error)?;
            for path in paths {
                insert.execute(params![item_id, path]).map_err(db_error)?;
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
    fn keeps_the_latest_automation_runs() {
        let db = LocalDb::open_in_memory().unwrap();
        for i in 0..MAX_AUTOMATION_RUNS + 3 {
            db.automation_run_insert(&format!("R{i}"), "A", i as f64, &i.to_string())
                .unwrap();
        }
        db.automation_run_insert("X", "B", 0.0, "b").unwrap();
        let runs = db.automation_runs("A").unwrap();
        assert_eq!(runs.len(), MAX_AUTOMATION_RUNS);
        assert_eq!(runs[0], (MAX_AUTOMATION_RUNS + 2).to_string());
        assert_eq!(db.automation_runs("B").unwrap(), ["b"]);
    }

    #[test]
    fn keeps_the_latest_watch_runs_per_target() {
        let db = LocalDb::open_in_memory().unwrap();
        for i in 0..MAX_WATCH_RUNS + 3 {
            db.watch_run_insert("request:a", i as f64, &format!("r{i}"))
                .unwrap();
        }
        db.watch_run_insert("request:b", 0.0, "b").unwrap();
        let runs = db.watch_runs("request:a", 1000).unwrap();
        assert_eq!(runs.len(), MAX_WATCH_RUNS);
        assert_eq!(runs[0], format!("r{}", MAX_WATCH_RUNS + 2));
        assert_eq!(
            db.watch_runs("request:a", 2).unwrap(),
            [
                format!("r{}", MAX_WATCH_RUNS + 2),
                format!("r{}", MAX_WATCH_RUNS + 1)
            ]
        );
        assert_eq!(db.watch_runs("request:b", 5).unwrap(), ["b"]);
    }

    #[test]
    fn keeps_one_automation_state() {
        let db = LocalDb::open_in_memory().unwrap();
        for state in ["1", "2"] {
            db.set_automation_state("A", Some(state)).unwrap();
        }
        assert_eq!(db.automation_state("A").unwrap().as_deref(), Some("2"));
        db.set_automation_state("A", None).unwrap();
        assert_eq!(db.automation_state("A").unwrap(), None);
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
    fn response_diff_ignores_are_kept_per_item() {
        let db = LocalDb::open_in_memory().unwrap();
        assert!(db.response_diff_ignores("A").unwrap().is_empty());
        db.response_diff_ignore_add("A", "$.timestamp").unwrap();
        db.response_diff_ignore_add("A", "$..id").unwrap();
        db.response_diff_ignore_add("A", "$.timestamp").unwrap();
        db.response_diff_ignore_add("B", "$.other").unwrap();
        assert_eq!(
            db.response_diff_ignores("A").unwrap(),
            ["$..id", "$.timestamp"]
        );
        assert!(db.response_diff_ignore_remove("A", "$.timestamp").unwrap());
        assert!(!db.response_diff_ignore_remove("A", "$.absent").unwrap());
        db.response_diff_ignores_set("A", &["$.a".into(), "$.b".into(), "$.a".into()])
            .unwrap();
        assert_eq!(db.response_diff_ignores("A").unwrap(), ["$.a", "$.b"]);
        assert_eq!(db.response_diff_ignores("B").unwrap(), ["$.other"]);
        db.response_diff_ignores_set("A", &[]).unwrap();
        assert!(db.response_diff_ignores("A").unwrap().is_empty());
        assert_eq!(db.response_diff_ignores("B").unwrap(), ["$.other"]);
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
