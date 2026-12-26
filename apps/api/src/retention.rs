//! Durées de conservation annoncées dans la page de confidentialité.

use std::path::Path;
use std::time::{Duration, SystemTime};

use rusqlite::Connection;

use crate::db::DAY;
use crate::error::ApiResult;
use crate::state::Shared;

/// E-mail, après la clôture.
pub const EMAIL_DAYS: i64 = 90;
/// Feedback entier : 24 mois.
pub const FEEDBACK_DAYS: i64 = 730;
/// Date de chaque téléchargement : 13 mois ; les totaux par jour restent.
pub const DETAIL_DAYS: i64 = 395;
/// Copies de la base, celles d'avant une migration comprises.
pub const COPY_DAYS: u64 = 30;

pub fn clean(conn: &Connection, now: i64) -> ApiResult<()> {
    conn.execute(
        "UPDATE feedback SET email = '' WHERE email <> '' AND closed_at <= ?1",
        [now - EMAIL_DAYS * DAY],
    )?;
    conn.execute(
        "DELETE FROM feedback WHERE created_at <= ?1",
        [now - FEEDBACK_DAYS * DAY],
    )?;
    conn.execute(
        "DELETE FROM downloads WHERE at <= ?1",
        [now - DETAIL_DAYS * DAY],
    )?;
    conn.execute(
        "DELETE FROM audit WHERE at <= ?1",
        [now - DETAIL_DAYS * DAY],
    )?;
    Ok(())
}

/// Supprime les copies `before-<n>.db` trop anciennes : elles gardent ce que `clean` efface.
fn forget_copies(data: &Path, now: SystemTime) -> std::io::Result<()> {
    let limit = Duration::from_secs(COPY_DAYS * DAY.unsigned_abs());
    for entry in std::fs::read_dir(data)? {
        let entry = entry?;
        let name = entry.file_name();
        let copy = name
            .to_str()
            .is_some_and(|name| name.starts_with("before-") && name.ends_with(".db"));
        let old = now
            .duration_since(entry.metadata()?.modified()?)
            .is_ok_and(|age| age >= limit);
        if copy && old {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Passe au démarrage puis chaque heure : un serveur souvent relancé nettoie aussi.
pub async fn every_hour(site: Shared) {
    let mut timer = tokio::time::interval(Duration::from_secs(3_600));
    loop {
        timer.tick().await;
        let now = site.now();
        // L'erreur est déjà dans le journal ; le prochain passage réessaie.
        let _ = site.db(move |conn| clean(conn, now)).await;
        if let Err(error) = forget_copies(&site.config.data, SystemTime::now()) {
            eprintln!("copies anciennes : {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_copies_go_and_the_base_stays() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let days = |count: u64| now - Duration::from_secs(count * 86_400);
        for (name, at) in [
            ("before-2.db", days(31)),
            ("before-3.db", days(2)),
            ("u-fetch.db", days(400)),
        ] {
            let file = std::fs::File::create(dir.path().join(name)).unwrap();
            file.set_modified(at).unwrap();
        }
        forget_copies(dir.path(), now).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["before-3.db", "u-fetch.db"]);
    }
}
