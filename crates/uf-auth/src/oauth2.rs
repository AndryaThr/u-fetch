//! OAuth 2.0 : URL d'autorisation, formulaires de jetons, PKCE et réponse de jeton.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{flag, required, text};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OAuth2Config {
    pub grant: String,
    pub auth_url: Option<String>,
    pub token_url: Option<String>,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scope: Option<String>,
    pub pkce: bool,
    pub audience: Option<String>,
    pub token_name: Option<String>,
    pub add_to: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub redirect_uri: Option<String>,
    pub device_url: Option<String>,
    pub refresh_token: Option<String>,
    pub access_token: Option<String>,
}

impl OAuth2Config {
    pub fn from_map(map: &Map) -> Result<Self, CoreError> {
        Ok(Self {
            grant: text(map, "grant").unwrap_or_else(|| "authorization_code".into()),
            auth_url: text(map, "authUrl"),
            token_url: text(map, "tokenUrl"),
            client_id: required(map, "clientId")?,
            client_secret: text(map, "clientSecret"),
            scope: text(map, "scope"),
            pkce: flag(map, "pkce"),
            audience: text(map, "audience"),
            token_name: text(map, "tokenName"),
            add_to: text(map, "addTo").unwrap_or_else(|| "header".into()),
            username: text(map, "username"),
            password: text(map, "password"),
            redirect_uri: text(map, "redirectUri"),
            device_url: text(map, "deviceUrl"),
            refresh_token: text(map, "refreshToken"),
            access_token: text(map, "accessToken"),
        })
    }

    pub fn is_implicit(&self) -> bool {
        self.grant == "implicit"
    }

    fn with_common(&self, form: &mut Vec<(String, String)>) {
        form.push(("client_id".into(), self.client_id.clone()));
        if let Some(secret) = &self.client_secret {
            form.push(("client_secret".into(), secret.clone()));
        }
    }

    /// URL à ouvrir dans le navigateur (code d'autorisation ou implicite).
    pub fn authorize_url(
        &self,
        state: &str,
        code_challenge: Option<&str>,
        redirect_uri: &str,
    ) -> Result<String, CoreError> {
        let base = self
            .auth_url
            .as_deref()
            .ok_or_else(|| CoreError::new("auth-config-missing").arg("field", "authUrl"))?;
        let mut url = url::Url::parse(base).map_err(|error| {
            CoreError::new("auth-url-invalid").arg("message", error.to_string())
        })?;
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("client_id", &self.client_id);
            query.append_pair(
                "response_type",
                if self.is_implicit() { "token" } else { "code" },
            );
            query.append_pair("redirect_uri", redirect_uri);
            query.append_pair("state", state);
            if let Some(scope) = &self.scope {
                query.append_pair("scope", scope);
            }
            if let Some(audience) = &self.audience {
                query.append_pair("audience", audience);
            }
            if let Some(challenge) = code_challenge {
                query.append_pair("code_challenge", challenge);
                query.append_pair("code_challenge_method", "S256");
            }
        }
        Ok(url.into())
    }

    /// Corps `application/x-www-form-urlencoded` de `/oauth/token`.
    pub fn token_form(
        &self,
        code: Option<&str>,
        code_verifier: Option<&str>,
        refresh_token: Option<&str>,
        device_code: Option<&str>,
    ) -> Result<Vec<(String, String)>, CoreError> {
        let mut form = Vec::new();
        form.push(("grant_type".into(), self.grant.clone()));
        self.with_common(&mut form);
        if let Some(redirect_uri) = &self.redirect_uri {
            form.push(("redirect_uri".into(), redirect_uri.clone()));
        }
        match self.grant.as_str() {
            "authorization_code" => {
                form.push(("code".into(), code.unwrap_or_default().to_owned()));
                if let Some(verifier) = code_verifier {
                    form.push(("code_verifier".into(), verifier.to_owned()));
                }
            }
            "refresh_token" => {
                form.push((
                    "refresh_token".into(),
                    refresh_token
                        .or(self.refresh_token.as_deref())
                        .unwrap_or_default()
                        .to_owned(),
                ));
            }
            "password" => {
                form.push(("username".into(), self.username.clone().unwrap_or_default()));
                form.push(("password".into(), self.password.clone().unwrap_or_default()));
            }
            "client_credentials" => {}
            "device_code" => {
                form.push((
                    "device_code".into(),
                    device_code.unwrap_or_default().to_owned(),
                ));
            }
            other => return Err(CoreError::new("auth-oauth2-grant").arg("grant", other.to_owned())),
        }
        if let Some(scope) = &self.scope {
            form.push(("scope".into(), scope.clone()));
        }
        if let Some(audience) = &self.audience {
            form.push(("audience".into(), audience.clone()));
        }
        Ok(form)
    }

    pub fn refresh_form(&self, refresh_token: &str) -> Vec<(String, String)> {
        let mut form = vec![
            ("grant_type".into(), "refresh_token".into()),
            ("refresh_token".into(), refresh_token.to_owned()),
        ];
        self.with_common(&mut form);
        if let Some(scope) = &self.scope {
            form.push(("scope".into(), scope.clone()));
        }
        form
    }

    pub fn device_form(&self) -> Vec<(String, String)> {
        let mut form = vec![("client_id".into(), self.client_id.clone())];
        if let Some(scope) = &self.scope {
            form.push(("scope".into(), scope.clone()));
        }
        form
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: String,
    pub expires_at: Option<u64>,
    pub scope: Option<String>,
}

pub fn parse_tokens(body: &[u8], now_ms: u64) -> Result<Tokens, CoreError> {
    let value: serde_json::Value = serde_json::from_slice(body)
        .map_err(|error| CoreError::new("auth-oauth2-token").arg("message", error.to_string()))?;
    let access_token = value
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::new("auth-oauth2-token").arg("message", "access_token absent"))?
        .to_owned();
    Ok(Tokens {
        access_token,
        refresh_token: value
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        token_type: value
            .get("token_type")
            .and_then(|v| v.as_str())
            .unwrap_or("Bearer")
            .to_owned(),
        expires_at: value
            .get("expires_in")
            .and_then(|v| v.as_u64())
            .map(|seconds| now_ms + seconds * 1000),
        scope: value
            .get("scope")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
    })
}

impl Tokens {
    // Conservé pour les appelants qui ne connaissent pas l'horloge courante.
    pub fn expires_soon(&self, now_ms: u64) -> bool {
        self.expires_at.is_some_and(|at| at <= now_ms + 30_000)
    }
}

/// `code_verifier` PKCE (RFC 7636) : 64 caractères URL-safe.
pub fn code_verifier() -> Result<String, CoreError> {
    Ok(URL_SAFE_NO_PAD.encode(crate::random_bytes::<48>()?))
}

/// Défi S256 de PKCE (RFC 7636, annexe B).
pub fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// `state` aléatoire à vérifier au retour du navigateur.
pub fn state() -> Result<String, CoreError> {
    Ok(URL_SAFE_NO_PAD.encode(crate::random_bytes::<16>()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc7636_vector() {
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn forms_and_token_response() {
        let map = uf_model::node::Map(vec![
            ("type".into(), uf_model::node::Node::string("oauth2")),
            (
                "grant".into(),
                uf_model::node::Node::string("authorization_code"),
            ),
            (
                "clientId".into(),
                uf_model::node::Node::string("public-client"),
            ),
            ("pkce".into(), uf_model::node::Node::plain("true")),
        ]);
        let config = OAuth2Config::from_map(&map).unwrap();
        let form = config
            .token_form(Some("code"), Some("verifier"), None, None)
            .unwrap();
        assert!(form.contains(&("code_verifier".into(), "verifier".into())));
        assert!(form.contains(&("grant_type".into(), "authorization_code".into())));
        let tokens = parse_tokens(
            br#"{"access_token":"a","refresh_token":"r","expires_in":60}"#,
            1000,
        )
        .unwrap();
        assert_eq!(tokens.expires_at, Some(61_000));
        assert!(!tokens.expires_soon(1000));
    }
}
