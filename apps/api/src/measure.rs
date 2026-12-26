//! Mesure du site : pages vues, visiteurs estimés, téléchargements.
//!
//! Une page vue n'est jamais enregistrée seule : elle ajoute un à des totaux du
//! jour. Un visiteur n'est qu'une empreinte en mémoire, salée au hasard ; le sel
//! et les empreintes disparaissent à la fin du jour.

use std::collections::HashSet;
use std::net::IpAddr;

use axum::Extension;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::crypto;
use crate::db::{self, DAY};
use crate::error::{ApiError, ApiResult};
use crate::feedback::room;
use crate::limits::Route;
use crate::server::Body;
use crate::state::{Shared, lock};

/// Clés différentes gardées par jour et par mesure.
const KEYS: i64 = 500;
/// Visiteurs suivis par jour ; au-delà, l'estimation s'arrête.
const VISITORS: usize = 500_000;
const PAGE_MAX: usize = 200;

#[derive(Default)]
pub struct Visitors {
    day: i64,
    salt: [u8; 32],
    seen: HashSet<u64>,
}

impl std::fmt::Debug for Visitors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Visitors").finish_non_exhaustive()
    }
}

impl Visitors {
    fn print(&mut self, day: i64, parts: &[&str]) -> u64 {
        if self.day != day {
            *self = Self {
                day,
                salt: crypto::random(),
                seen: HashSet::new(),
            };
        }
        let mut hash = Sha256::new();
        hash.update(self.salt);
        for part in parts {
            hash.update(part.as_bytes());
            hash.update([0]);
        }
        let digest = hash.finalize();
        let mut word = [0; 8];
        word.copy_from_slice(&digest[..8]);
        u64::from_le_bytes(word)
    }

    /// Vrai pour le premier passage du jour.
    fn first(&mut self, day: i64, ip: IpAddr, agent: &str) -> bool {
        let print = self.print(day, &[&ip.to_string(), agent]);
        self.seen.len() < VISITORS && self.seen.insert(print)
    }
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

/// « Do Not Track » et « Global Privacy Control » : rien n'est compté.
fn opted_out(headers: &HeaderMap) -> bool {
    text(headers, "dnt") == "1" || text(headers, "sec-gpc") == "1"
}

fn is_robot(agent: &str) -> bool {
    let agent = agent.to_ascii_lowercase();
    agent.is_empty()
        || [
            "bot", "crawl", "spider", "slurp", "headless", "preview", "monitor", "scan",
        ]
        .iter()
        .any(|word| agent.contains(word))
}

/// Premier nom reconnu ; l'ordre compte, un navigateur cite souvent les autres.
fn family(agent: &str, known: &[(&str, &'static str)]) -> &'static str {
    known
        .iter()
        .find(|(word, _)| agent.contains(word))
        .map_or("other", |(_, name)| name)
}

fn browser(agent: &str) -> &'static str {
    family(
        agent,
        &[
            ("Edg", "Edge"),
            ("OPR/", "Opera"),
            ("Firefox/", "Firefox"),
            ("FxiOS/", "Firefox"),
            ("Chrome/", "Chrome"),
            ("CriOS/", "Chrome"),
            ("Safari/", "Safari"),
        ],
    )
}

fn system(agent: &str) -> &'static str {
    family(
        agent,
        &[
            ("Windows", "Windows"),
            ("Android", "Android"),
            ("iPhone", "iOS"),
            ("iPad", "iOS"),
            ("Mac OS X", "macOS"),
            ("CrOS", "ChromeOS"),
            ("Linux", "Linux"),
        ],
    )
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    page: String,
    #[serde(default)]
    referrer: String,
    #[serde(default)]
    language: String,
    /// Clic sur « Ouvrir l'application web », à la place d'une page vue.
    #[serde(default)]
    open: bool,
}

/// Chemin d'une page du site, sans paramètre ; ni l'application ni l'administration.
fn page(path: &str) -> Option<&str> {
    let safe = |c: char| c.is_ascii_alphanumeric() || "/-_.".contains(c);
    (path.starts_with('/')
        && path.len() <= PAGE_MAX
        && path.chars().all(safe)
        && !["/app/", "/admin/", "/api/"]
            .iter()
            .any(|own| path.starts_with(own)))
    .then_some(path)
}

/// Domaine d'origine seul ; le site lui-même ne compte pas.
fn referrer(domain: &str, origin: &str) -> Option<String> {
    let domain = domain.to_ascii_lowercase();
    let safe = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
    (!domain.is_empty()
        && domain.len() <= 100
        && domain.chars().all(safe)
        && !origin.ends_with(&format!("://{domain}")))
    .then_some(domain)
}

fn language(tag: &str) -> String {
    let primary = tag
        .split('-')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if (2..=3).contains(&primary.len()) && primary.chars().all(|c| c.is_ascii_lowercase()) {
        primary
    } else {
        "other".to_owned()
    }
}

pub async fn view(
    State(site): State<Shared>,
    Extension(ip): Extension<IpAddr>,
    headers: HeaderMap,
    Body(view): Body<View>,
) -> ApiResult<StatusCode> {
    let agent = text(&headers, "user-agent");
    if opted_out(&headers) || is_robot(agent) {
        return Ok(StatusCode::NO_CONTENT);
    }
    let path = page(&view.page).ok_or_else(ApiError::invalid)?;
    let day = site.now() / DAY;
    let mut counts = Vec::new();
    if view.open {
        counts.push(("open-app", String::new()));
    } else {
        counts.push(("views", String::new()));
        counts.push(("page", path.to_owned()));
        counts.push(("language", language(&view.language)));
        counts.push(("browser", browser(agent).to_owned()));
        counts.push(("system", system(agent).to_owned()));
        if let Some(domain) = referrer(&view.referrer, &site.config.origin) {
            counts.push(("referrer", domain));
        }
        if lock(&site.visitors).first(day, ip, agent) {
            counts.push(("visitors", String::new()));
        }
    }
    let max = site.config.max_bytes;
    site.db(move |conn| {
        room(conn, max)?;
        for (metric, key) in &counts {
            db::add(conn, day, metric, key, 1, KEYS)?;
        }
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Versions {
    releases: Vec<Release>,
}

#[derive(Debug, Deserialize)]
struct Release {
    version: String,
    files: Vec<File>,
}

#[derive(Debug, Clone, Deserialize)]
struct File {
    name: String,
    system: String,
    kind: String,
}

/// Fichier publié dans `versions.json`, relu à chaque demande : une version ajoutée
/// au site compte aussitôt.
async fn published(site: &Shared, version: &str, name: &str) -> ApiResult<File> {
    let text = tokio::fs::read(&site.config.versions)
        .await
        .map_err(ApiError::internal)?;
    let versions: Versions = serde_json::from_slice(&text).map_err(ApiError::internal)?;
    versions
        .releases
        .into_iter()
        .find(|release| release.version == version)
        .and_then(|release| release.files.into_iter().find(|file| file.name == name))
        .ok_or_else(ApiError::not_found)
}

pub async fn download(
    State(site): State<Shared>,
    Extension(ip): Extension<IpAddr>,
    Path((version, name)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let file = published(&site, &version, &name).await?;
    let safe = |c: char| c.is_ascii_alphanumeric() || "-_.+".contains(c);
    if !(version.chars().all(safe) && name.chars().all(safe)) {
        return Err(ApiError::internal(
            "nom de fichier inattendu dans versions.json",
        ));
    }
    let target = format!("/downloads/{version}/{name}");
    let agent = text(&headers, "user-agent");
    let range = text(&headers, "range");
    let resumed = !range.is_empty() && !range.starts_with("bytes=0-");
    let now = site.now();
    let day = now / DAY;
    let counted = method == Method::GET
        && !opted_out(&headers)
        && !is_robot(agent)
        && !resumed
        && {
            let print = lock(&site.visitors).print(day, &[&ip.to_string(), &target]);
            lock(&site.downloads).first(print, now)
        }
        // Trop de demandes : le fichier reste accessible, il n'est plus compté.
        && lock(&site.limits).check(Route::Download, ip, now).is_ok();
    if counted {
        let max = site.config.max_bytes;
        let written = site
            .db(move |conn| {
                room(conn, max)?;
                conn.prepare_cached(
                    "INSERT INTO downloads (at, version, file, system, kind)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?
                .execute((now, &version, &file.name, &file.system, &file.kind))?;
                for (metric, key) in [
                    ("downloads", ""),
                    ("download-version", version.as_str()),
                    ("download-system", file.system.as_str()),
                    ("download-kind", file.kind.as_str()),
                ] {
                    db::add(conn, day, metric, key, 1, KEYS)?;
                }
                Ok(())
            })
            .await;
        // Compter est secondaire : le téléchargement continue.
        let _ = written;
    }
    Ok((StatusCode::FOUND, [(header::LOCATION, target)]).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_become_families_only() {
        let edge = "Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537 Chrome/140 Safari/537 Edg/140";
        assert_eq!((browser(edge), system(edge)), ("Edge", "Windows"));
        let phone = "Mozilla/5.0 (iPhone; CPU iPhone OS 19 like Mac OS X) Version/19 Safari/604";
        assert_eq!((browser(phone), system(phone)), ("Safari", "iOS"));
        assert_eq!((browser("curl/8"), system("curl/8")), ("other", "other"));
        assert!(is_robot("Googlebot/2.1") && is_robot("") && !is_robot(edge));
    }

    #[test]
    fn pages_and_origins_are_reduced() {
        assert_eq!(page("/docs/requests/"), Some("/docs/requests/"));
        for refused in [
            "docs",
            "/app/",
            "/admin/x",
            "/a?token=1",
            "/<b>",
            "//evil.com/é",
        ] {
            assert_eq!(page(refused), None, "{refused}");
        }
        let origin = "https://u-fetch.example";
        assert_eq!(
            referrer("News.example", origin),
            Some("news.example".into())
        );
        assert_eq!(referrer("u-fetch.example", origin), None);
        assert_eq!(referrer("a/b", origin), None);
        assert_eq!(language("fr-FR"), "fr");
        assert_eq!(language("<script>"), "other");
    }

    #[test]
    fn a_visitor_counts_once_a_day_and_the_salt_changes() {
        let mut visitors = Visitors::default();
        let ip = IpAddr::from([203, 0, 113, 7]);
        assert!(visitors.first(1, ip, "a"));
        assert!(!visitors.first(1, ip, "a"));
        let salt = visitors.salt;
        assert!(visitors.first(2, ip, "a"));
        assert_ne!(salt, visitors.salt);
        assert_eq!(visitors.seen.len(), 1);
    }
}
