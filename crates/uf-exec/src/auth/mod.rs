//! Authentification de base (plan 16) : schémas appliqués APRÈS les variables.

use uf_model::CoreError;
use uf_model::collection::AuthConfig;

use crate::http::{Header, ResolvedRequest};

pub mod apikey;
pub mod basic;
pub mod bearer;
pub mod digest;

/// Authentification à négocier par libcurl (Digest, NTLM ou Negotiate).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DigestAuth {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub kind: CurlAuthKind,
}

/// Schéma négocié par libcurl.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CurlAuthKind {
    #[default]
    Digest,
    Ntlm,
    Negotiate,
}

/// Provenance de l'authentification (pour les diagnostics et l'UI).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthContext {
    pub item_id: Option<String>,
    pub path: Option<String>,
}

/// Un schéma d'authentification capable de modifier la requête résolue.
pub trait AuthScheme {
    fn apply(&self, req: &mut ResolvedRequest, ctx: &AuthContext) -> Result<(), CoreError>;
}

/// Applique la configuration effective (jamais `inherit` : déjà résolue).
pub fn apply_auth(
    req: &mut ResolvedRequest,
    config: &AuthConfig,
    ctx: &AuthContext,
) -> Result<(), CoreError> {
    match config {
        AuthConfig::None | AuthConfig::Inherit | AuthConfig::Other(_) => Ok(()),
        // Appliqué par `uf-core`, qui tient les plugins ; jamais ignoré ici.
        AuthConfig::Plugin { plugin, .. } => {
            Err(CoreError::new("plugin-not-found").arg("plugin", plugin.as_str()))
        }
        AuthConfig::ApiKey { key, value, place } => apikey::ApiKeyScheme {
            key: key.clone(),
            value: value.clone(),
            place: *place,
        }
        .apply(req, ctx),
        AuthConfig::Bearer { token, prefix } => bearer::BearerScheme {
            token: token.clone(),
            prefix: prefix.clone(),
        }
        .apply(req, ctx),
        AuthConfig::Basic { username, password } => basic::BasicScheme {
            username: username.clone(),
            password: password.clone(),
        }
        .apply(req, ctx),
        AuthConfig::Digest { username, password } => digest::DigestScheme {
            username: username.clone(),
            password: password.clone(),
        }
        .apply(req, ctx),
        AuthConfig::OAuth2(map) => advanced::oauth2(req, map),
        AuthConfig::OAuth1(map) => advanced::oauth1(req, map),
        AuthConfig::AwsV4(map) => advanced::awsv4(req, map),
        AuthConfig::Ntlm(map) => advanced::ntlm(req, map),
        AuthConfig::Negotiate(_) => {
            req.digest = Some(DigestAuth {
                username: String::new(),
                password: String::new(),
                kind: CurlAuthKind::Negotiate,
            });
            Ok(())
        }
        AuthConfig::Hawk(map) => advanced::hawk(req, map),
        AuthConfig::EdgeGrid(map) => advanced::edgegrid(req, map),
        AuthConfig::Asap(map) => advanced::asap(req, map),
        AuthConfig::Jwt(map) => advanced::jwt(req, map),
    }
}

mod advanced;

/// Remplace un en-tête (casse ignorée) ou l'ajoute.
pub(crate) fn set_header(req: &mut ResolvedRequest, name: &str, value: String) {
    if let Some(header) = req
        .headers
        .iter_mut()
        .find(|header| header.name.eq_ignore_ascii_case(name))
    {
        header.value = value;
    } else {
        req.headers.push(Header::new(name, value));
    }
}

pub(crate) fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Ajoute `nom=valeur` à la requête de l'URL, avant le fragment.
pub(crate) fn append_query(req: &mut ResolvedRequest, name: &str, value: &str) {
    let (before_hash, hash) = match req.url.find('#') {
        Some(at) => (&req.url[..at], &req.url[at..]),
        None => (req.url.as_str(), ""),
    };
    let separator = if !before_hash.contains('?') {
        "?"
    } else if before_hash.ends_with('?') || before_hash.ends_with('&') {
        ""
    } else {
        "&"
    };
    let pair = format!(
        "{}{}={}{}",
        separator,
        encode_component(name),
        encode_component(value),
        hash
    );
    req.url = format!("{before_hash}{pair}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_query_components() {
        assert_eq!(encode_component("a b"), "a%20b");
        assert_eq!(encode_component("é&"), "%C3%A9%26");
        assert_eq!(encode_component("x.y-z_"), "x.y-z_");
    }
}
