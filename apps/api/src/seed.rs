//! Données d'exemple du développement et des tests ; absentes d'une construction
//! publiée (`debug_assertions`).

use rusqlite::Connection;

use crate::admin::STATUSES;
use crate::crypto;
use crate::db::{self, DAY};
use crate::error::ApiResult;

pub const EMAIL: &str = "dev@localhost";
pub const PASSWORD: &str = "mot-de-passe-local";
const DAYS: i64 = 395;

/// Suite pseudo-aléatoire : les mêmes données à chaque fois.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, max: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % (max as u64)).unwrap_or(0)
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        let last = items.len() - 1;
        // Les premiers sortent plus souvent, comme de vraies pages.
        items[self.roll(items.len()).min(self.roll(items.len())).min(last)]
    }
}

pub fn fill(conn: &Connection, now: i64, feedback: usize, views: i64) -> ApiResult<()> {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let titles = [
        "Le panneau de réponse se ferme",
        "Ajouter un raccourci pour dupliquer",
        "Import OpenAPI très lent",
        "Merci pour le mode hors ligne",
        "Couleur illisible en thème sombre",
    ];
    for index in 0..feedback {
        let kind = dice.pick(&["bug", "improvement", "remark", "other"]);
        let status = dice.pick(&STATUSES[..8]);
        let at = now - i64::try_from(dice.roll((DAYS * DAY) as usize)).unwrap_or(0);
        let title = format!("{} ({})", dice.pick(&titles), index + 1);
        let closed = ["done", "rejected", "not-planned"]
            .contains(&status)
            .then_some(at);
        conn.prepare_cached(
            "INSERT INTO feedback (ticket, created_at, kind, title, message, steps, email, source,
               version, system, language, status, closed_at, content_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )?
        .execute(rusqlite::params![
            crypto::ticket(),
            at,
            kind,
            title,
            "Texte d'exemple du développement, sur plusieurs mots.\nEt une seconde ligne.",
            if kind == "bug" {
                "1. Ouvrir\n2. Cliquer"
            } else {
                ""
            },
            if index % 3 == 0 {
                "personne@example.com"
            } else {
                ""
            },
            dice.pick(&["desktop", "web", "site"]),
            dice.pick(&["0.1.0", "0.2.0", "0.3.0"]),
            dice.pick(&["Windows x86_64", "macOS aarch64", "Linux x86_64"]),
            dice.pick(&["en", "fr", "es"]),
            status,
            closed,
            crypto::token(),
        ])?;
    }
    let pages = [
        "/",
        "/docs/",
        "/downloads/",
        "/docs/getting-started/",
        "/fr/",
        "/docs/requests/",
        "/es/",
        "/fr/docs/requests/",
        "/legal/privacy/",
    ];
    let today = now / DAY;
    for day in today - DAYS + 1..=today {
        let share = views / DAYS + i64::try_from(dice.roll(20)).unwrap_or(0);
        let add = |metric: &str, key: &str, count: i64| db::add(conn, day, metric, key, count, 500);
        add("views", "", share)?;
        add("visitors", "", share / 3)?;
        add("open-app", "", share / 9)?;
        for (metric, keys) in [
            ("page", &pages[..]),
            (
                "referrer",
                &["github.com", "news.ycombinator.com", "duckduckgo.com"],
            ),
            ("language", &["en", "fr", "es", "de"]),
            ("browser", &["Chrome", "Firefox", "Safari", "Edge"]),
            ("system", &["Windows", "macOS", "Linux", "Android"]),
        ] {
            let mut left = share;
            for (index, key) in keys.iter().enumerate() {
                let count = if index + 1 == keys.len() {
                    left
                } else {
                    left / 2
                };
                add(metric, key, count)?;
                left -= count;
            }
        }
        for _ in 0..dice.roll(8) {
            let (system, kind) = [
                ("windows", "installer"),
                ("macos", "dmg"),
                ("linux", "appimage"),
                ("windows", "portable"),
            ][dice.roll(4)];
            let version = dice.pick(&["0.3.0", "0.2.0", "0.1.0"]);
            let at = (day * DAY + i64::try_from(dice.roll(DAY as usize)).unwrap_or(0)).min(now);
            conn.execute(
                "INSERT INTO downloads (at, version, file, system, kind) VALUES (?1, ?2, ?3, ?4, ?5)",
                (at, version, format!("u-fetch-{version}-{system}"), system, kind),
            )?;
            for (metric, key) in [
                ("downloads", ""),
                ("download-version", version),
                ("download-system", system),
                ("download-kind", kind),
            ] {
                db::add(conn, day, metric, key, 1, 500)?;
            }
        }
    }
    Ok(())
}
