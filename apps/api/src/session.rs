//! Connexion de l'administrateur et sessions.

use std::net::IpAddr;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::sync::SemaphorePermit;

use crate::admin::record;
use crate::crypto;
use crate::error::{ApiError, ApiResult};
use crate::server::{Body, same_origin};
use crate::state::{Shared, lock};

const COOKIE: &str = "u-fetch-admin";
const IDLE: i64 = 30 * 60;
const LIFE: i64 = 12 * 3_600;

/// Mot de passe que personne ne connaît : sert de comparaison quand l'e-mail est
/// inconnu, pour que la réponse prenne le même temps.
static DECOY: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| crypto::hash_password(&crypto::token()));

#[derive(Debug, Clone)]
pub struct Session {
    token_hash: String,
    csrf: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    email: String,
    password: String,
    #[serde(default)]
    code: String,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login").finish_non_exhaustive()
    }
}

#[derive(Debug, Serialize)]
pub struct Opened {
    /// À renvoyer dans `X-CSRF` avec chaque modification.
    csrf: String,
}

fn refused() -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, "login")
}

/// Un essai à la fois, de l'attente à l'échec compté : une rafale de demandes
/// simultanées n'obtient pas plus d'essais qu'une suite.
async fn turn(site: &Shared, ip: IpAddr) -> ApiResult<SemaphorePermit<'_>> {
    lock(&site.logins)
        .check(ip, site.now())
        .map_err(ApiError::wait)?;
    let permit = site.hashing.acquire().await.map_err(ApiError::internal)?;
    lock(&site.logins)
        .check(ip, site.now())
        .map_err(ApiError::wait)?;
    Ok(permit)
}

async fn matches(password: String, hash: String) -> ApiResult<bool> {
    tokio::task::spawn_blocking(move || crypto::verify_password(&password, &hash))
        .await
        .map_err(ApiError::internal)
}

struct Account {
    email: String,
    password_hash: String,
    totp_salt: Option<String>,
    totp_step: i64,
}

fn account(conn: &Connection) -> ApiResult<Option<Account>> {
    Ok(conn
        .query_row(
            "SELECT email, password_hash, totp_salt, totp_step FROM admin",
            [],
            |row| {
                Ok(Account {
                    email: row.get(0)?,
                    password_hash: row.get(1)?,
                    totp_salt: row.get(2)?,
                    totp_step: row.get(3)?,
                })
            },
        )
        .optional()?)
}

pub async fn login(
    State(site): State<Shared>,
    Extension(ip): Extension<IpAddr>,
    headers: HeaderMap,
    Body(login): Body<Login>,
) -> ApiResult<Response> {
    if !headers.contains_key(header::ORIGIN) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "origin"));
    }
    let _turn = turn(&site, ip).await?;
    let account = site.db(account).await?;
    let known = account
        .as_ref()
        .is_some_and(|a| crypto::same(&a.email.to_lowercase(), &login.email.trim().to_lowercase()));
    let hash = match &account {
        Some(account) if known => account.password_hash.clone(),
        _ => DECOY.clone(),
    };
    let password = matches(login.password, hash).await?;
    let now = site.now();
    let secret = site.config.secret.clone();
    let code = login.code.trim().to_lowercase();
    // Toujours le même chemin jusqu'ici : ni la durée ni la réponse ne disent si
    // c'est l'e-mail, le mot de passe ou le code qui est faux.
    let opened = site
        .db(move |conn| {
            let accepted = known && password && second_factor(conn, &secret, &code, now)?;
            if !accepted {
                record(conn, now, "login-failed", "")?;
                return Ok(None);
            }
            record(conn, now, "login", "")?;
            conn.execute("DELETE FROM sessions WHERE created_at <= ?1", [now - LIFE])?;
            let (token, csrf) = (crypto::token(), crypto::token());
            conn.execute(
                "INSERT INTO sessions (token_hash, csrf, created_at, seen_at) VALUES (?1, ?2, ?3, ?3)",
                (crypto::sha256(&token), &csrf, now),
            )?;
            Ok(Some((token, csrf)))
        })
        .await?;
    let Some((token, csrf)) = opened else {
        lock(&site.logins).failed(ip, now);
        return Err(refused());
    };
    lock(&site.logins).succeeded(ip);
    Ok((
        [(header::SET_COOKIE, cookie(&token, LIFE))],
        Json(Opened { csrf }),
    )
        .into_response())
}

/// Code de l'application d'authentification, ou code de secours, employé une fois.
fn second_factor(conn: &Connection, secret: &str, code: &str, now: i64) -> ApiResult<bool> {
    let Some(Account {
        totp_salt,
        totp_step,
        ..
    }) = account(conn)?
    else {
        return Ok(false);
    };
    let Some(salt) = totp_salt else {
        return Ok(true);
    };
    let key = crypto::totp_key(secret, &salt);
    if let Some(step) = crypto::totp_step(&key, code, now, totp_step) {
        conn.execute("UPDATE admin SET totp_step = ?1", [step])?;
        return Ok(true);
    }
    let used = conn.execute(
        "DELETE FROM recovery WHERE code_hash = ?1",
        [crypto::sha256(code)],
    )?;
    if used == 1 {
        record(conn, now, "recovery-code", "")?;
    }
    Ok(used == 1)
}

fn cookie(token: &str, life: i64) -> String {
    format!("{COOKIE}={token}; Path=/api/admin; Max-Age={life}; Secure; HttpOnly; SameSite=Strict")
}

fn token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|text| text.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

/// Garde de toutes les routes d'administration, sauf la connexion.
pub async fn required(
    State(site): State<Shared>,
    mut request: Request,
    next: Next,
) -> ApiResult<Response> {
    let closed = ApiError::new(StatusCode::UNAUTHORIZED, "session");
    let hash = crypto::sha256(token(request.headers()).ok_or(closed)?);
    let now = site.now();
    let session = site
        .db(move |conn| {
            let csrf: Option<String> = conn
                .prepare_cached(
                    "UPDATE sessions SET seen_at = ?2
                     WHERE token_hash = ?1 AND created_at > ?3 AND seen_at > ?4 RETURNING csrf",
                )?
                .query_row((&hash, now, now - LIFE, now - IDLE), |row| row.get(0))
                .optional()?;
            Ok(csrf.map(|csrf| Session {
                token_hash: hash,
                csrf,
            }))
        })
        .await?
        .ok_or(closed)?;
    if request.method() != Method::GET && request.method() != Method::HEAD {
        let headers = request.headers();
        let sent = headers
            .get("x-csrf")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        if !headers.contains_key(header::ORIGIN)
            || !same_origin(&site, headers)
            || !crypto::same(sent, &session.csrf)
        {
            return Err(ApiError::new(StatusCode::FORBIDDEN, "origin"));
        }
    }
    request.extensions_mut().insert(session);
    Ok(next.run(request).await)
}

pub async fn current(Extension(session): Extension<Session>) -> Json<Opened> {
    Json(Opened { csrf: session.csrf })
}

pub async fn logout(
    State(site): State<Shared>,
    Extension(session): Extension<Session>,
) -> ApiResult<Response> {
    close(&site, Some(session.token_hash), "logout").await
}

pub async fn logout_all(State(site): State<Shared>) -> ApiResult<Response> {
    close(&site, None, "logout-all").await
}

async fn close(site: &Shared, only: Option<String>, action: &'static str) -> ApiResult<Response> {
    let now = site.now();
    site.db(move |conn| {
        conn.execute(
            "DELETE FROM sessions WHERE ?1 IS NULL OR token_hash = ?1",
            [only],
        )?;
        record(conn, now, action, "")
    })
    .await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, cookie("", 0))],
    )
        .into_response())
}

/// Mot de passe redemandé avant un export ou une suppression en masse ; mêmes
/// attentes qu'à la connexion après des échecs.
pub async fn confirm(site: &Shared, ip: IpAddr, password: String) -> ApiResult<()> {
    let _turn = turn(site, ip).await?;
    let hash = site
        .db(account)
        .await?
        .map_or_else(|| DECOY.clone(), |account| account.password_hash);
    if matches(password, hash).await? {
        return Ok(());
    }
    lock(&site.logins).failed(ip, site.now());
    Err(ApiError::new(StatusCode::FORBIDDEN, "password"))
}
