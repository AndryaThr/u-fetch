//! Réception d'un feedback : défi, contrôles, enregistrement.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use uf_model::feedback::{
    DETAIL_MAX, EMAIL_MAX, FeedbackChallenge, FeedbackKind, FeedbackPost, FeedbackReceipt,
    MESSAGE_MAX, MIN_FILL_MS, TECHNICAL_MAX, TITLE_MAX, proof_holds,
};

use crate::crypto;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::server::Body;
use crate::state::{CHALLENGE_LIFE, Shared, lock};

pub async fn challenge(State(site): State<Shared>) -> Json<FeedbackChallenge> {
    let head = format!(
        "{}.{}",
        site.now(),
        data_encoding::HEXLOWER.encode(&crypto::random::<16>())
    );
    let mac = crypto::sign(&site.config.secret, "challenge", &head);
    Json(FeedbackChallenge {
        challenge: format!("{head}.{mac}"),
    })
}

/// Le défi vient de ce serveur, est récent, résolu, et n'a pas déjà servi.
fn check_proof(site: &Shared, post: &FeedbackPost) -> ApiResult<()> {
    let refused = ApiError::new(StatusCode::BAD_REQUEST, "challenge");
    let (head, mac) = post.challenge.rsplit_once('.').ok_or(refused)?;
    if !crypto::same(mac, &crypto::sign(&site.config.secret, "challenge", head)) {
        return Err(refused);
    }
    let issued: i64 = head
        .split('.')
        .next()
        .and_then(|text| text.parse().ok())
        .ok_or(refused)?;
    let now = site.now();
    let digest = Sha256::digest(format!("{}.{}", post.challenge, post.answer));
    if !(0..CHALLENGE_LIFE).contains(&(now - issued)) || !proof_holds(&digest) {
        return Err(refused);
    }
    if !lock(&site.challenges).first(post.challenge.clone(), now) {
        return Err(refused);
    }
    Ok(())
}

/// Texte simple : sans caractère de contrôle, ni de ceux qui inversent le sens de
/// lecture et font passer un texte pour un autre.
fn clean(text: &str, max: usize, lines: bool) -> ApiResult<String> {
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| {
            (lines && matches!(c, '\n' | '\t'))
                || !(c.is_control()
                    || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        })
        .collect();
    let text = text.trim();
    if text.chars().count() > max {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "too-long"));
    }
    Ok(text.to_owned())
}

fn email(text: &str) -> ApiResult<String> {
    let text = clean(text, EMAIL_MAX, false)?;
    let valid = text.is_empty()
        || (!text.contains(char::is_whitespace)
            && text.split_once('@').is_some_and(|(name, host)| {
                !name.is_empty() && !host.contains('@') && host.contains('.') && host.len() > 2
            }));
    if valid {
        Ok(text)
    } else {
        Err(ApiError::new(StatusCode::BAD_REQUEST, "email"))
    }
}

pub async fn send(
    State(site): State<Shared>,
    Body(post): Body<FeedbackPost>,
) -> ApiResult<(StatusCode, Json<FeedbackReceipt>)> {
    if !post.website.is_empty() || post.elapsed < MIN_FILL_MS {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "robot"));
    }
    let draft = &post.draft;
    let bug = draft.kind == FeedbackKind::Bug;
    let detail = |text: &str| clean(if bug { text } else { "" }, DETAIL_MAX, true);
    let technical = draft.technical.clone().unwrap_or_default();
    let fields = [
        clean(&draft.title, TITLE_MAX, false)?,
        clean(&draft.message, MESSAGE_MAX, true)?,
        detail(&draft.steps)?,
        detail(&draft.expected)?,
        detail(&draft.actual)?,
        email(&draft.email)?,
        clean(&technical.version, TECHNICAL_MAX, false)?,
        clean(&technical.system, TECHNICAL_MAX, false)?,
        clean(&technical.language, TECHNICAL_MAX, false)?,
    ];
    if fields[0].is_empty() || fields[1].is_empty() {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "empty"));
    }
    check_proof(&site, &post)?;
    let (kind, source) = (draft.kind.as_str(), post.source.as_str());
    let now = site.now();
    let max = site.config.max_bytes;
    let ticket = site
        .db(move |conn| {
            room(conn, max)?;
            insert(conn, now, kind, source, &fields)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(FeedbackReceipt { ticket })))
}

/// Refuse un envoi public quand la base atteint son plafond.
pub fn room(conn: &Connection, max: u64) -> ApiResult<()> {
    if db::size(conn)? >= max {
        return Err(ApiError::unavailable("full", 86_400));
    }
    Ok(())
}

fn insert(
    conn: &Connection,
    now: i64,
    kind: &str,
    source: &str,
    fields: &[String; 9],
) -> ApiResult<String> {
    let words = |text: &str| {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let hash = crypto::sha256(&format!("{}\n{}", words(&fields[0]), words(&fields[1])));
    let known: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM feedback WHERE content_hash = ?1)",
        [&hash],
        |row| row.get(0),
    )?;
    if known {
        return Err(ApiError::new(StatusCode::CONFLICT, "already-received"));
    }
    let ticket = crypto::ticket();
    let [
        title,
        message,
        steps,
        expected,
        actual,
        email,
        version,
        system,
        language,
    ] = fields;
    conn.prepare_cached(
        "INSERT INTO feedback (ticket, created_at, kind, title, message, steps, expected, actual,
           email, source, version, system, language, content_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?
    .execute(rusqlite::params![
        ticket, now, kind, title, message, steps, expected, actual, email, source, version, system,
        language, hash
    ])?;
    Ok(ticket)
}
