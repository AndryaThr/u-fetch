//! Cookies (plan 19) : jar RFC 6265 au-dessus de `cookie_store`, import/export Netscape.

use cookie_store::{Cookie, CookieStore, RawCookie};
use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use url::Url;

/// Vue d'un cookie pour le gestionnaire de l'UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CookieView {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub host_only: bool,
    /// `lax`, `strict` ou `none` ; absent en Netscape.
    pub same_site: Option<String>,
    /// Millisecondes Unix ; `None` pour un cookie de session.
    pub expires: Option<f64>,
}

/// Brouillon d'ajout depuis le gestionnaire.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CookieDraft {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub session: bool,
    pub expires: Option<f64>,
}

fn cookie_error(message: impl std::fmt::Display) -> CoreError {
    CoreError::new("cookie-invalid").arg("message", message.to_string())
}

/// Jar de cookies en mémoire, persisté dans la base locale par le desktop.
#[derive(Debug, Clone, Default)]
pub struct CookieJar {
    store: CookieStore,
}

fn view(cookie: &Cookie<'static>) -> CookieView {
    let (domain, host_only) = match &cookie.domain {
        cookie_store::CookieDomain::HostOnly(domain) => (domain.clone(), true),
        cookie_store::CookieDomain::Suffix(domain) => (domain.clone(), false),
        _ => (String::new(), false),
    };
    CookieView {
        name: cookie.name().to_owned(),
        value: cookie.value().to_owned(),
        domain,
        path: cookie.path.to_string(),
        secure: cookie.secure().unwrap_or(false),
        http_only: cookie.http_only().unwrap_or(false),
        host_only,
        same_site: cookie
            .same_site()
            .map(|same| format!("{same:?}").to_lowercase()),
        expires: match &cookie.expires {
            cookie_store::CookieExpiration::AtUtc(time) => {
                Some(time.unix_timestamp() as f64 * 1000.0)
            }
            cookie_store::CookieExpiration::SessionEnd => None,
        },
    }
}

impl CookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    /// En-tête `Cookie` à joindre à une requête vers `url`, s'il y a des cookies.
    pub fn header_for(&self, url: &str) -> Option<String> {
        let url = Url::parse(url).ok()?;
        let pairs: Vec<String> = self
            .store
            .get_request_values(&url)
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        }
    }

    /// Cookies non expirés envoyés à `url`.
    pub fn matching(&self, url: &str) -> Vec<CookieView> {
        let Ok(url) = Url::parse(url) else {
            return Vec::new();
        };
        self.store.matches(&url).into_iter().map(view).collect()
    }

    /// Ajoute les `Set-Cookie` d'une réponse (ou d'une redirection) au jar.
    pub fn ingest(&mut self, url: &str, set_cookies: &[String]) -> usize {
        let Ok(url) = Url::parse(url) else {
            return 0;
        };
        let mut count = 0;
        for header in set_cookies {
            let Ok(raw) = RawCookie::parse(header.clone()) else {
                continue;
            };
            if self.store.insert_raw(&raw, &url).is_ok() {
                count += 1;
            }
        }
        count
    }

    /// Cookies non expirés, filtrés sur le domaine si demandé.
    pub fn list(&self, domain: Option<&str>) -> Vec<CookieView> {
        let mut cookies: Vec<CookieView> = self
            .store
            .iter_unexpired()
            .map(view)
            .filter(|cookie| domain.is_none_or(|domain| cookie.domain == domain))
            .collect();
        cookies.sort_by(|a, b| {
            a.domain
                .cmp(&b.domain)
                .then(a.path.cmp(&b.path))
                .then(a.name.cmp(&b.name))
        });
        cookies
    }

    /// Ajoute ou remplace un cookie depuis le gestionnaire.
    pub fn set(&mut self, draft: &CookieDraft) -> Result<(), CoreError> {
        let name = draft.name.trim();
        if name.is_empty() {
            return Err(cookie_error("nom vide"));
        }
        let domain = draft.domain.trim().trim_start_matches('.');
        if domain.is_empty() {
            return Err(cookie_error("domaine vide"));
        }
        let path = if draft.path.trim().is_empty() {
            "/"
        } else {
            draft.path.trim()
        };
        let url = Url::parse(&format!(
            "{}://{domain}{path}",
            if draft.secure { "https" } else { "http" }
        ))
        .map_err(cookie_error)?;
        let mut builder =
            RawCookie::build((name.to_owned(), draft.value.clone())).path(path.to_owned());
        if !draft.session
            && let Some(expires) = draft.expires
            && let Ok(moment) = time::OffsetDateTime::from_unix_timestamp((expires / 1000.0) as i64)
        {
            builder = builder.expires(moment);
        }
        builder = builder
            .domain(domain.to_owned())
            .secure(draft.secure)
            .http_only(draft.http_only);
        self.store
            .insert_raw(&builder.build(), &url)
            .map_err(cookie_error)?;
        Ok(())
    }

    pub fn delete(&mut self, domain: &str, path: &str, name: &str) -> bool {
        self.store.remove(domain, path, name).is_some()
    }

    /// Vide tout le jar ou seulement un domaine.
    pub fn clear(&mut self, domain: Option<&str>) {
        match domain {
            None => self.store.clear(),
            Some(domain) => {
                let keys: Vec<(String, String, String)> = self
                    .list(Some(domain))
                    .into_iter()
                    .map(|cookie| (cookie.domain, cookie.path, cookie.name))
                    .collect();
                for (domain, path, name) in keys {
                    self.store.remove(&domain, &path, &name);
                }
            }
        }
    }

    /// Sérialise le jar pour la base locale.
    pub fn to_json(&self) -> Result<String, CoreError> {
        let mut out = Vec::new();
        cookie_store::serde::json::save_incl_expired_and_nonpersistent(&self.store, &mut out)
            .map_err(|error| {
                CoreError::new("cookie-store-failed").arg("message", error.to_string())
            })?;
        String::from_utf8(out).map_err(cookie_error)
    }

    /// Relit un jar sérialisé ; un JSON invalide donne un jar vide (les cookies sont un cache).
    pub fn from_json(text: &str) -> Self {
        let mut input = std::io::Cursor::new(text.as_bytes());
        Self {
            store: cookie_store::serde::json::load_all(&mut input).unwrap_or_default(),
        }
    }

    /// Format `cookies.txt` Netscape (attributs HttpOnly préfixés par `#HttpOnly_`).
    pub fn export_netscape(&self) -> String {
        let mut out = String::from("# Netscape HTTP Cookie File\n");
        for cookie in self.list(None) {
            let domain = if cookie.host_only || cookie.domain.starts_with('.') {
                cookie.domain.clone()
            } else {
                format!(".{}", cookie.domain)
            };
            let prefix = if cookie.http_only { "#HttpOnly_" } else { "" };
            let expires = cookie.expires.map_or(0, |millis| (millis / 1000.0) as i64);
            out.push_str(&format!(
                "{prefix}{domain}\t{}\t{}\t{}\t{expires}\t{}\t{}\n",
                if cookie.host_only { "FALSE" } else { "TRUE" },
                cookie.path,
                if cookie.secure { "TRUE" } else { "FALSE" },
                cookie.name,
                cookie.value,
            ));
        }
        out
    }

    /// Importe un `cookies.txt` Netscape ; renvoie le nombre de lignes acceptées.
    pub fn import_netscape(&mut self, text: &str) -> usize {
        let mut count = 0;
        for raw_line in text.lines() {
            let mut line = raw_line.trim_end_matches('\r');
            if line.is_empty() {
                continue;
            }
            let http_only = if let Some(rest) = line.strip_prefix("#HttpOnly_") {
                line = rest;
                true
            } else {
                false
            };
            if line.starts_with('#') {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.len() < 7 {
                continue;
            }
            let domain = columns[0];
            let include_subdomains = columns[1].eq_ignore_ascii_case("TRUE");
            let path = columns[2];
            let secure = columns[3].eq_ignore_ascii_case("TRUE");
            let expires = columns[4].parse::<i64>().unwrap_or(0);
            let name = columns[5];
            let value = columns[6];
            let host = domain.trim_start_matches('.');
            let url = match Url::parse(&format!(
                "{}://{host}{path}",
                if secure { "https" } else { "http" }
            )) {
                Ok(url) => url,
                Err(_) => continue,
            };
            let mut builder =
                RawCookie::build((name.to_owned(), value.to_owned())).path(path.to_owned());
            if include_subdomains || domain.starts_with('.') {
                builder = builder.domain(host.to_owned());
            }
            if secure {
                builder = builder.secure(true);
            }
            if http_only {
                builder = builder.http_only(true);
            }
            if expires > 0
                && let Ok(moment) = time::OffsetDateTime::from_unix_timestamp(expires)
            {
                builder = builder.expires(moment);
            }
            if self.store.insert_raw(&builder.build(), &url).is_ok() {
                count += 1;
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_is_sent_only_to_the_same_host() {
        let mut jar = CookieJar::new();
        jar.ingest(
            "http://127.0.0.1:8080/cookies/set",
            &["session=abc; Path=/".into()],
        );
        assert_eq!(
            jar.header_for("http://127.0.0.1:8080/cookies").as_deref(),
            Some("session=abc")
        );
        assert_eq!(jar.header_for("http://localhost:8080/cookies"), None);
        assert_eq!(
            jar.header_for("http://127.0.0.1:8080/other").as_deref(),
            Some("session=abc")
        );
    }

    #[test]
    fn netscape_roundtrip_keeps_attributes() {
        let mut jar = CookieJar::new();
        jar.ingest(
            "https://example.test/",
            &[
                "a=1; Path=/; Domain=example.test; Secure; HttpOnly; Max-Age=3600".into(),
                "b=2; Path=/sub; Max-Age=7200".into(),
            ],
        );
        let exported = jar.export_netscape();
        assert!(exported.contains("#HttpOnly_"), "{exported}");
        let mut imported = CookieJar::new();
        assert_eq!(imported.import_netscape(&exported), 2);
        assert_eq!(imported.list(None), jar.list(None));
    }

    #[test]
    fn json_roundtrip_and_remove() {
        let mut jar = CookieJar::new();
        jar.ingest("http://127.0.0.1:8080/x", &["a=1; Path=/".into()]);
        let json = jar.to_json().unwrap();
        let mut copy = CookieJar::from_json(&json);
        assert_eq!(copy.list(None).len(), 1);
        assert!(copy.delete("127.0.0.1", "/", "a"));
        assert!(copy.list(None).is_empty());
        copy.ingest("http://127.0.0.1:8080/x", &["a=1; Path=/".into()]);
        copy.clear(Some("other.test"));
        assert_eq!(copy.list(None).len(), 1);
        copy.clear(None);
        assert!(copy.list(None).is_empty());
    }
}
