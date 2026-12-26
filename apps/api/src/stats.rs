//! Tableau de bord : totaux d'une période, comparés à la précédente.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Query, State};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::admin::{STATUSES, kinds};
use crate::db::DAY;
use crate::error::{ApiError, ApiResult};
use crate::state::Shared;

/// Plus longue période affichée, en jours.
const PERIOD_MAX: i64 = 800;
const TOP: i64 = 20;
const PAGE: i64 = 50;
const SERIES: [&str; 3] = ["views", "visitors", "downloads"];
/// Répartitions, lues dans les totaux par jour.
const SPLITS: [&str; 8] = [
    "page",
    "referrer",
    "language",
    "browser",
    "system",
    "download-version",
    "download-system",
    "download-kind",
];

/// Jours depuis 1970, tous deux compris.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Period {
    from: i64,
    to: i64,
}

impl Period {
    fn checked(self) -> ApiResult<Self> {
        let known = (0..=1_000_000).contains(&self.from) && self.to >= self.from;
        if known && self.to - self.from < PERIOD_MAX {
            Ok(self)
        } else {
            Err(ApiError::invalid())
        }
    }

    fn previous(self) -> Self {
        let length = self.to - self.from + 1;
        Self {
            from: self.from - length,
            to: self.from - 1,
        }
    }

    fn seconds(self) -> (i64, i64) {
        (self.from * DAY, (self.to + 1) * DAY)
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    views: i64,
    visitors: i64,
    downloads: i64,
    open_app: i64,
    feedback: i64,
}

#[derive(Debug, Serialize)]
pub struct Share {
    key: String,
    count: i64,
}

#[derive(Debug, Serialize)]
pub struct Dashboard {
    current: Totals,
    previous: Totals,
    /// Une valeur par jour de la période, zéros compris.
    days: BTreeMap<&'static str, Vec<i64>>,
    /// Feedbacks reçus par semaine : `[premier jour, nombre]`.
    weeks: Vec<(i64, i64)>,
    splits: BTreeMap<&'static str, Vec<Share>>,
}

fn totals(conn: &Connection, period: Period) -> ApiResult<Totals> {
    let sum = |metric: &str| -> ApiResult<i64> {
        Ok(conn
            .prepare_cached(
                "SELECT coalesce(sum(count), 0) FROM daily
                 WHERE metric = ?1 AND day BETWEEN ?2 AND ?3",
            )?
            .query_row((metric, period.from, period.to), |row| row.get(0))?)
    };
    Ok(Totals {
        views: sum("views")?,
        visitors: sum("visitors")?,
        downloads: sum("downloads")?,
        open_app: sum("open-app")?,
        feedback: conn.query_row(
            "SELECT count(*) FROM feedback WHERE created_at >= ?1 AND created_at < ?2",
            period.seconds(),
            |row| row.get(0),
        )?,
    })
}

fn series(conn: &Connection, metric: &str, period: Period) -> ApiResult<Vec<i64>> {
    let length = usize::try_from(period.to - period.from + 1).map_err(ApiError::internal)?;
    let mut days = vec![0; length];
    let mut query = conn.prepare_cached(
        "SELECT day - ?2, sum(count) FROM daily
         WHERE metric = ?1 AND day BETWEEN ?2 AND ?3 GROUP BY day",
    )?;
    let mut rows = query.query((metric, period.from, period.to))?;
    while let Some(row) = rows.next()? {
        if let Some(day) = usize::try_from(row.get::<_, i64>(0)?)
            .ok()
            .and_then(|index| days.get_mut(index))
        {
            *day = row.get(1)?;
        }
    }
    Ok(days)
}

fn shares(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> ApiResult<Vec<Share>> {
    Ok(conn
        .prepare_cached(sql)?
        .query_map(params, |row| {
            Ok(Share {
                key: row.get(0)?,
                count: row.get(1)?,
            })
        })?
        .collect::<Result<_, _>>()?)
}

/// Feedbacks par type ou statut, zéros compris. Une question par valeur : chacune se
/// répond dans l'index `(colonne, created_at)`, sans lire les feedbacks.
fn feedback(
    conn: &Connection,
    column: &str,
    known: impl Iterator<Item = &'static str>,
    period: Period,
) -> ApiResult<Vec<Share>> {
    let (from, to) = period.seconds();
    let mut query = conn.prepare_cached(&format!(
        "SELECT count(*) FROM feedback
         WHERE {column} = ?1 AND created_at >= ?2 AND created_at < ?3"
    ))?;
    known
        .map(|key| {
            Ok(Share {
                key: key.to_owned(),
                count: query.query_row((key, from, to), |row| row.get(0))?,
            })
        })
        .collect()
}

pub async fn dashboard(
    State(site): State<Shared>,
    Query(period): Query<Period>,
) -> ApiResult<Json<Dashboard>> {
    let period = period.checked()?;
    site.db(move |conn| {
        let mut splits = BTreeMap::new();
        for metric in SPLITS {
            let rows = shares(
                conn,
                "SELECT key, sum(count) AS total FROM daily
                 WHERE metric = ?1 AND day BETWEEN ?2 AND ?3
                 GROUP BY key ORDER BY total DESC, key LIMIT ?4",
                (metric, period.from, period.to, TOP),
            )?;
            splits.insert(metric, rows);
        }
        splits.insert("feedback-kind", feedback(conn, "kind", kinds(), period)?);
        splits.insert(
            "feedback-status",
            feedback(conn, "status", STATUSES.into_iter(), period)?,
        );
        let mut days = BTreeMap::new();
        for metric in SERIES {
            days.insert(metric, series(conn, metric, period)?);
        }
        // Le 1er janvier 1970 est un jeudi : le lundi d'un jour `d` est `d - (d + 3) % 7`.
        let monday = |day: i64| day - (day + 3) % 7;
        let (from, to) = period.seconds();
        let received: BTreeMap<i64, i64> = conn
            .prepare_cached(
                "SELECT created_at / 86400 - (created_at / 86400 + 3) % 7 AS week, count(*)
                 FROM feedback WHERE created_at >= ?1 AND created_at < ?2 GROUP BY week",
            )?
            .query_map((from, to), |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let weeks = (monday(period.from)..=period.to)
            .step_by(7)
            .map(|week| (week, received.get(&week).copied().unwrap_or(0)))
            .collect();
        Ok(Json(Dashboard {
            current: totals(conn, period)?,
            previous: totals(conn, period.previous())?,
            days,
            weeks,
            splits,
        }))
    })
    .await
}

#[derive(Debug, Deserialize)]
pub struct Paged {
    from: i64,
    to: i64,
    #[serde(default)]
    page: i64,
}

#[derive(Debug, Serialize)]
pub struct Download {
    at: i64,
    version: String,
    file: String,
    system: String,
    kind: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Downloads {
    total: i64,
    page_size: i64,
    items: Vec<Download>,
}

pub async fn downloads(
    State(site): State<Shared>,
    Query(query): Query<Paged>,
) -> ApiResult<Json<Downloads>> {
    let period = Period {
        from: query.from,
        to: query.to,
    }
    .checked()?;
    site.db(move |conn| {
        let (from, to) = period.seconds();
        let total = conn.query_row(
            "SELECT count(*) FROM downloads WHERE at >= ?1 AND at < ?2",
            (from, to),
            |row| row.get(0),
        )?;
        let items = conn
            .prepare_cached(
                "SELECT at, version, file, system, kind FROM downloads
                 WHERE at >= ?1 AND at < ?2 ORDER BY at DESC, id DESC LIMIT ?3 OFFSET ?4",
            )?
            .query_map(
                (from, to, PAGE, query.page.clamp(0, 1_000_000) * PAGE),
                |row| {
                    Ok(Download {
                        at: row.get(0)?,
                        version: row.get(1)?,
                        file: row.get(2)?,
                        system: row.get(3)?,
                        kind: row.get(4)?,
                    })
                },
            )?
            .collect::<Result<_, _>>()?;
        Ok(Json(Downloads {
            total,
            page_size: PAGE,
            items,
        }))
    })
    .await
}
