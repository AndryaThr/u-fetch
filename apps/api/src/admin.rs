//! Tri des feedbacks : liste, statuts, note, suppression, export, journal.

use std::net::IpAddr;

use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use serde::{Deserialize, Serialize};
use uf_model::feedback::FeedbackKind;

use crate::error::{ApiError, ApiResult};
use crate::server::Body;
use crate::session::confirm;
use crate::state::Shared;

pub const STATUSES: [&str; 9] = [
    "new",
    "todo",
    "in-progress",
    "done",
    "rejected",
    "not-planned",
    "undecided",
    "maybe",
    "duplicate",
];
/// Statuts qui closent un feedback : l'e-mail est effacé 90 jours après.
const CLOSED: [&str; 4] = ["done", "rejected", "not-planned", "duplicate"];
const PAGE: i64 = 50;
/// Feedbacks touchés par une seule action.
const BATCH: usize = 500;
const NOTE_MAX: usize = 5_000;
const COLUMNS: &str = "ticket, created_at, kind, title, message, steps, expected, actual, email,
    source, version, system, language, status, duplicate_of, note, closed_at";

/// Ajoute une ligne au journal de l'administration, qui garde les 10 000 dernières.
pub fn record(conn: &Connection, now: i64, action: &str, detail: &str) -> ApiResult<()> {
    conn.execute(
        "INSERT INTO audit (at, action, detail) VALUES (?1, ?2, ?3)",
        (now, action, detail),
    )?;
    conn.execute(
        "DELETE FROM audit WHERE id <= (SELECT max(id) - 10000 FROM audit)",
        [],
    )?;
    Ok(())
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Filter {
    kind: String,
    status: String,
    version: String,
    system: String,
    /// Secondes UTC, `from` compris et `to` exclu.
    from: Option<i64>,
    to: Option<i64>,
    search: String,
    oldest: bool,
    page: i64,
}

impl Filter {
    /// Condition SQL et ses valeurs : aucun texte reçu n'entre dans la requête.
    fn sql(&self) -> (String, Vec<Value>) {
        let mut conditions = vec!["1".to_owned()];
        let mut values = Vec::new();
        for (column, value) in [
            ("kind", &self.kind),
            ("status", &self.status),
            ("version", &self.version),
            ("system", &self.system),
        ] {
            if !value.is_empty() {
                conditions.push(format!("{column} = ?"));
                values.push(Value::from(value.clone()));
            }
        }
        for (condition, value) in [("created_at >= ?", self.from), ("created_at < ?", self.to)] {
            if let Some(value) = value {
                conditions.push(condition.to_owned());
                values.push(value.into());
            }
        }
        let search = self.search.trim();
        if !search.is_empty() {
            let escaped = search
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let columns = [
                "ticket", "title", "message", "steps", "expected", "actual", "note",
            ];
            let any: Vec<_> = columns
                .iter()
                .map(|column| format!("{column} LIKE ? ESCAPE '\\'"))
                .collect();
            conditions.push(format!("({})", any.join(" OR ")));
            values.extend(columns.map(|_| Value::from(format!("%{escaped}%"))));
        }
        (conditions.join(" AND "), values)
    }

    fn order(&self) -> &'static str {
        if self.oldest {
            "created_at, id"
        } else {
            "created_at DESC, id DESC"
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    ticket: String,
    created_at: i64,
    kind: String,
    title: String,
    message: String,
    steps: String,
    expected: String,
    actual: String,
    email: String,
    source: String,
    version: String,
    system: String,
    language: String,
    status: String,
    duplicate_of: Option<String>,
    note: String,
    closed_at: Option<i64>,
}

fn item(row: &Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        ticket: row.get(0)?,
        created_at: row.get(1)?,
        kind: row.get(2)?,
        title: row.get(3)?,
        message: row.get(4)?,
        steps: row.get(5)?,
        expected: row.get(6)?,
        actual: row.get(7)?,
        email: row.get(8)?,
        source: row.get(9)?,
        version: row.get(10)?,
        system: row.get(11)?,
        language: row.get(12)?,
        status: row.get(13)?,
        duplicate_of: row.get(14)?,
        note: row.get(15)?,
        closed_at: row.get(16)?,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    ticket: String,
    created_at: i64,
    kind: String,
    title: String,
    status: String,
    version: String,
    system: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct List {
    total: i64,
    page_size: i64,
    items: Vec<Line>,
    /// Valeurs proposées par les filtres.
    versions: Vec<String>,
    systems: Vec<String>,
}

pub async fn list(
    State(site): State<Shared>,
    Query(filter): Query<Filter>,
) -> ApiResult<Json<List>> {
    site.db(move |conn| {
        let (condition, mut values) = filter.sql();
        let total = conn.query_row(
            &format!("SELECT count(*) FROM feedback WHERE {condition}"),
            params_from_iter(&values),
            |row| row.get(0),
        )?;
        values.push(PAGE.into());
        values.push((filter.page.clamp(0, 1_000_000) * PAGE).into());
        let items = conn
            .prepare(&format!(
                "SELECT ticket, created_at, kind, title, status, version, system
                 FROM feedback WHERE {condition} ORDER BY {} LIMIT ? OFFSET ?",
                filter.order()
            ))?
            .query_map(params_from_iter(&values), |row| {
                Ok(Line {
                    ticket: row.get(0)?,
                    created_at: row.get(1)?,
                    kind: row.get(2)?,
                    title: row.get(3)?,
                    status: row.get(4)?,
                    version: row.get(5)?,
                    system: row.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let distinct = |column: &str| -> ApiResult<Vec<String>> {
            Ok(conn
                .prepare(&format!(
                    "SELECT DISTINCT {column} FROM feedback WHERE {column} <> ''
                     ORDER BY {column} DESC LIMIT 200"
                ))?
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?)
        };
        Ok(Json(List {
            total,
            page_size: PAGE,
            items,
            versions: distinct("version")?,
            systems: distinct("system")?,
        }))
    })
    .await
}

#[derive(Debug, Serialize)]
pub struct Change {
    at: i64,
    status: String,
}

#[derive(Debug, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    item: Item,
    history: Vec<Change>,
    /// Feedbacks marqués doublons de celui-ci.
    duplicates: Vec<String>,
}

pub async fn detail(
    State(site): State<Shared>,
    Path(ticket): Path<String>,
) -> ApiResult<Json<Detail>> {
    site.db(move |conn| {
        let item = conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM feedback WHERE ticket = ?1"),
                [&ticket],
                item,
            )
            .optional()?
            .ok_or_else(ApiError::not_found)?;
        let history = conn
            .prepare(
                "SELECT h.at, h.status FROM feedback_history h JOIN feedback f ON f.id = h.feedback
                 WHERE f.ticket = ?1 ORDER BY h.id",
            )?
            .query_map([&ticket], |row| {
                Ok(Change {
                    at: row.get(0)?,
                    status: row.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let duplicates = conn
            .prepare("SELECT ticket FROM feedback WHERE duplicate_of = ?1 ORDER BY id LIMIT 200")?
            .query_map([&ticket], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(Json(Detail {
            item,
            history,
            duplicates,
        }))
    })
    .await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Update {
    tickets: Vec<String>,
    status: Option<String>,
    /// Numéro de l'original, demandé avec le statut `duplicate`.
    duplicate_of: Option<String>,
    note: Option<String>,
}

fn batch(tickets: &[String]) -> ApiResult<()> {
    if tickets.is_empty() || tickets.len() > BATCH {
        return Err(ApiError::invalid());
    }
    Ok(())
}

pub async fn update(
    State(site): State<Shared>,
    Body(update): Body<Update>,
) -> ApiResult<StatusCode> {
    batch(&update.tickets)?;
    let now = site.now();
    let duplicate = update.status.as_deref() == Some("duplicate");
    if update
        .status
        .as_deref()
        .is_some_and(|s| !STATUSES.contains(&s))
        || duplicate != update.duplicate_of.is_some()
        || update
            .note
            .as_ref()
            .is_some_and(|note| note.chars().count() > NOTE_MAX)
    {
        return Err(ApiError::invalid());
    }
    site.db(move |conn| {
        if let Some(original) = &update.duplicate_of {
            // Un doublon renvoie vers un original, jamais vers un autre doublon ni
            // vers lui-même.
            let status: Option<String> = conn
                .query_row(
                    "SELECT status FROM feedback WHERE ticket = ?1",
                    [original],
                    |row| row.get(0),
                )
                .optional()?;
            if update.tickets.contains(original) || status.is_none_or(|s| s == "duplicate") {
                return Err(ApiError::new(StatusCode::BAD_REQUEST, "original"));
            }
        }
        for ticket in &update.tickets {
            let (id, before): (i64, String) = conn
                .prepare_cached("SELECT id, status FROM feedback WHERE ticket = ?1")?
                .query_row([ticket], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()?
                .ok_or_else(ApiError::not_found)?;
            if let Some(note) = &update.note {
                conn.execute("UPDATE feedback SET note = ?2 WHERE id = ?1", (id, note))?;
            }
            let Some(status) = &update.status else {
                continue;
            };
            let closed = CLOSED.contains(&status.as_str());
            conn.execute(
                "UPDATE feedback SET status = ?2, duplicate_of = ?3,
                   closed_at = CASE WHEN ?4 THEN coalesce(closed_at, ?5) END
                 WHERE id = ?1",
                (id, status, &update.duplicate_of, closed, now),
            )?;
            if *status != before {
                conn.execute(
                    "INSERT INTO feedback_history (feedback, at, status) VALUES (?1, ?2, ?3)",
                    (id, now, status),
                )?;
            }
        }
        let what = update.status.as_deref().unwrap_or("note");
        record(
            conn,
            now,
            "update",
            &format!("{} × {what}", update.tickets.len()),
        )
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    tickets: Vec<String>,
    /// Demandé pour plus d'un feedback.
    #[serde(default)]
    password: String,
}

pub async fn delete(
    State(site): State<Shared>,
    Extension(ip): Extension<IpAddr>,
    Body(delete): Body<Delete>,
) -> ApiResult<StatusCode> {
    batch(&delete.tickets)?;
    if delete.tickets.len() > 1 {
        confirm(&site, ip, delete.password).await?;
    }
    let now = site.now();
    site.db(move |conn| {
        let mut deleted = 0;
        for ticket in &delete.tickets {
            deleted += conn.execute("DELETE FROM feedback WHERE ticket = ?1", [ticket])?;
        }
        record(conn, now, "delete", &deleted.to_string())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    filter: Filter,
    csv: bool,
    password: String,
}

/// Cellule CSV toujours entre guillemets. Un texte qui commencerait une formule
/// reçoit une apostrophe : le tableur l'affiche au lieu de l'exécuter.
fn cell(text: &str) -> String {
    let formula = text
        .trim_start_matches([' ', '\n'])
        .starts_with(['=', '+', '-', '@', '\t', '\r', '＝', '＋', '－', '＠']);
    let guard = if formula { "'" } else { "" };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

fn csv(conn: &Connection, condition: &str, order: &str, values: &[Value]) -> ApiResult<String> {
    let header: Vec<_> = COLUMNS.split(',').map(str::trim).collect();
    let mut out = format!("\u{feff}{}\r\n", header.join(","));
    let dated = COLUMNS
        .replace(
            "created_at",
            "strftime('%Y-%m-%dT%H:%M:%SZ', created_at, 'unixepoch')",
        )
        .replace(
            "closed_at",
            "strftime('%Y-%m-%dT%H:%M:%SZ', closed_at, 'unixepoch')",
        );
    let mut query = conn.prepare(&format!(
        "SELECT {dated} FROM feedback WHERE {condition} ORDER BY {order}"
    ))?;
    let mut rows = query.query(params_from_iter(values))?;
    while let Some(row) = rows.next()? {
        for index in 0..header.len() {
            let text: Option<String> = row.get(index)?;
            if index > 0 {
                out.push(',');
            }
            out.push_str(&cell(&text.unwrap_or_default()));
        }
        out.push_str("\r\n");
    }
    Ok(out)
}

pub async fn export(
    State(site): State<Shared>,
    Extension(ip): Extension<IpAddr>,
    Body(export): Body<Export>,
) -> ApiResult<Response> {
    confirm(&site, ip, export.password).await?;
    let now = site.now();
    let is_csv = export.csv;
    let text = site
        .db(move |conn| {
            let (condition, values) = export.filter.sql();
            let order = export.filter.order();
            record(conn, now, "export", if is_csv { "CSV" } else { "JSON" })?;
            if is_csv {
                return csv(conn, &condition, order, &values);
            }
            let items: Vec<Item> = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM feedback WHERE {condition} ORDER BY {order}"
                ))?
                .query_map(params_from_iter(&values), item)?
                .collect::<Result<_, _>>()?;
            serde_json::to_string_pretty(&items).map_err(ApiError::internal)
        })
        .await?;
    let (kind, name) = if is_csv {
        ("text/csv; charset=utf-8", "feedback.csv")
    } else {
        ("application/json", "feedback.json")
    };
    let name = format!("attachment; filename=\"{name}\"");
    Ok((
        [
            (header::CONTENT_TYPE, kind.to_owned()),
            (header::CONTENT_DISPOSITION, name),
        ],
        text,
    )
        .into_response())
}

#[derive(Debug, Serialize)]
pub struct Entry {
    at: i64,
    action: String,
    detail: String,
}

pub async fn audit(State(site): State<Shared>) -> ApiResult<Json<Vec<Entry>>> {
    site.db(|conn| {
        Ok(Json(
            conn.prepare("SELECT at, action, detail FROM audit ORDER BY id DESC LIMIT 200")?
                .query_map([], |row| {
                    Ok(Entry {
                        at: row.get(0)?,
                        action: row.get(1)?,
                        detail: row.get(2)?,
                    })
                })?
                .collect::<Result<_, _>>()?,
        ))
    })
    .await
}

/// Types et statuts possibles, pour que le tableau de bord montre aussi les zéros.
pub fn kinds() -> impl Iterator<Item = &'static str> {
    FeedbackKind::ALL.into_iter().map(FeedbackKind::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_never_starts_a_formula() {
        assert_eq!(cell("bonjour \"toi\""), "\"bonjour \"\"toi\"\"\"");
        for text in ["=1+1", "+1", "-1", "@SUM(A1)", "\t=1", " =1", "\n=1"] {
            assert!(cell(text).starts_with("\"'"), "{text:?}");
        }
    }

    #[test]
    fn a_search_is_a_value_and_its_wildcards_are_escaped() {
        let filter = Filter {
            search: "100%_' OR 1".into(),
            ..Filter::default()
        };
        let (condition, values) = filter.sql();
        assert!(!condition.contains("OR 1"));
        assert_eq!(values[0], Value::from("%100\\%\\_' OR 1%".to_owned()));
    }
}
