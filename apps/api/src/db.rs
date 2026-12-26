//! Base SQLite : schéma versionné, copié avant chaque migration.
//!
//! Les dates sont en secondes UTC, les jours en jours depuis 1970 : aucun
//! calcul de calendrier côté serveur.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

pub const FILE: &str = "u-fetch.db";
pub const DAY: i64 = 86_400;

/// Une étape par version du schéma ; on en ajoute, on n'en change jamais.
const MIGRATIONS: &[&str] = &[include_str!("schema/1.sql")];

/// Mesures du site, réduites à des totaux par jour dès leur arrivée. La page de
/// confidentialité en publie la liste, et un test compare les deux.
pub const METRICS: &[&str] = &[
    "views",
    "visitors",
    "page",
    "referrer",
    "language",
    "browser",
    "system",
    "open-app",
    "downloads",
    "download-version",
    "download-system",
    "download-kind",
];

/// Ouvre la base du dossier `data`, la crée ou la migre.
pub fn open(data: &Path) -> Result<Connection, String> {
    let text = |error: &dyn std::fmt::Display| format!("{} : {error}", data.display());
    std::fs::create_dir_all(data).map_err(|e| text(&e))?;
    let conn = Connection::open(data.join(FILE)).map_err(|e| text(&e))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
         PRAGMA busy_timeout=5000; PRAGMA secure_delete=ON;",
    )
    .map_err(|e| text(&e))?;
    migrate(&conn, data).map_err(|e| text(&e))?;
    Ok(conn)
}

fn migrate(conn: &Connection, data: &Path) -> Result<(), String> {
    let version: usize = conn
        .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .map_err(|e| e.to_string())?
        .try_into()
        .map_err(|_| "version de schéma inconnue".to_owned())?;
    if version > MIGRATIONS.len() {
        return Err("la base vient d'une version plus récente du serveur".into());
    }
    if version == MIGRATIONS.len() {
        return Ok(());
    }
    if version > 0 {
        let copy = data.join(format!("before-{}.db", MIGRATIONS.len()));
        if copy.exists() {
            std::fs::remove_file(&copy).map_err(|e| e.to_string())?;
        }
        backup(conn, &copy)?;
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        conn.execute_batch(&format!(
            "BEGIN IMMEDIATE; {sql} PRAGMA user_version={}; COMMIT;",
            index + 1
        ))
        .map_err(|e| {
            let _ = conn.execute_batch("ROLLBACK");
            e.to_string()
        })?;
    }
    Ok(())
}

/// Copie cohérente de la base, serveur en marche ou non. Refuse d'écraser un fichier.
pub fn backup(conn: &Connection, target: &Path) -> Result<(), String> {
    if target.exists() {
        return Err(format!("{} existe déjà", target.display()));
    }
    let name: PathBuf = target.into();
    let name = name.to_str().ok_or("chemin illisible")?;
    conn.execute("VACUUM INTO ?1", [name])
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Octets occupés, sans les pages libérées par une suppression.
pub fn size(conn: &Connection) -> rusqlite::Result<u64> {
    conn.query_row(
        "SELECT (p.page_count - f.freelist_count) * s.page_size
         FROM pragma_page_count p, pragma_freelist_count f, pragma_page_size s",
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|value| value.unsigned_abs())
}

/// Ajoute `count` au total du jour. Au-delà de `cap` clés différentes dans la
/// journée, la clé devient `other` : un robot ne peut pas remplir la table.
pub fn add(
    conn: &Connection,
    day: i64,
    metric: &str,
    key: &str,
    count: i64,
    cap: i64,
) -> rusqlite::Result<()> {
    debug_assert!(METRICS.contains(&metric));
    let changed = conn
        .prepare_cached(
            "UPDATE daily SET count = count + ?4 WHERE day = ?1 AND metric = ?2 AND key = ?3",
        )?
        .execute((day, metric, key, count))?;
    if changed > 0 {
        return Ok(());
    }
    let known: i64 = conn
        .prepare_cached("SELECT count(*) FROM daily WHERE day = ?1 AND metric = ?2")?
        .query_row((day, metric), |row| row.get(0))?;
    let key = if known >= cap { "other" } else { key };
    conn.prepare_cached(
        "INSERT INTO daily (day, metric, key, count) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET count = count + excluded.count",
    )?
    .execute((day, metric, key, count))?;
    Ok(())
}
