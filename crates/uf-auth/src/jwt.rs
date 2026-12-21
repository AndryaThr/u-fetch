//! JWT Bearer (RFC 7515/7518) et jetons ASAP.

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{required, text};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JwtConfig {
    pub algorithm: Algorithm,
    pub secret: Option<String>,
    pub private_key: Option<String>,
    pub payload: String,
    pub header_prefix: Option<String>,
    pub add_to: String,
}

impl JwtConfig {
    pub fn from_map(map: &Map) -> Result<Self, CoreError> {
        let algorithm = parse_algorithm(&text(map, "algorithm").unwrap_or_else(|| "HS256".into()))?;
        Ok(Self {
            algorithm,
            secret: text(map, "secret"),
            private_key: text(map, "privateKey"),
            payload: text(map, "payload").unwrap_or_else(|| "{}".into()),
            header_prefix: text(map, "headerPrefix"),
            add_to: text(map, "addTo").unwrap_or_else(|| "header".into()),
        })
    }
}

pub fn parse_algorithm(name: &str) -> Result<Algorithm, CoreError> {
    Ok(match name.to_ascii_uppercase().as_str() {
        "HS256" => Algorithm::HS256,
        "HS384" => Algorithm::HS384,
        "HS512" => Algorithm::HS512,
        "RS256" => Algorithm::RS256,
        "RS384" => Algorithm::RS384,
        "RS512" => Algorithm::RS512,
        "ES256" => Algorithm::ES256,
        "ES384" => Algorithm::ES384,
        "PS256" => Algorithm::PS256,
        "PS384" => Algorithm::PS384,
        "PS512" => Algorithm::PS512,
        other => {
            return Err(CoreError::new("auth-jwt-algorithm").arg("algorithm", other.to_owned()));
        }
    })
}

fn encode_key(
    config_algorithm: Algorithm,
    secret: Option<&str>,
    private_key: Option<&str>,
) -> Result<EncodingKey, CoreError> {
    let error = |message: String| CoreError::new("auth-jwt-key").arg("message", message);
    match config_algorithm {
        Algorithm::HS256 | Algorithm::HS384 | Algorithm::HS512 => {
            let secret = secret
                .ok_or_else(|| CoreError::new("auth-config-missing").arg("field", "secret"))?;
            Ok(EncodingKey::from_secret(secret.as_bytes()))
        }
        Algorithm::ES256 | Algorithm::ES384 => {
            let pem = private_key
                .ok_or_else(|| CoreError::new("auth-config-missing").arg("field", "privateKey"))?;
            EncodingKey::from_ec_pem(pem.as_bytes()).map_err(|e| error(e.to_string()))
        }
        _ => {
            let pem = private_key
                .ok_or_else(|| CoreError::new("auth-config-missing").arg("field", "privateKey"))?;
            EncodingKey::from_rsa_pem(pem.as_bytes()).map_err(|e| error(e.to_string()))
        }
    }
}

/// Signe le contenu JSON `payload` (objet) avec l'algorithme configuré.
pub fn token(config: &JwtConfig) -> Result<String, CoreError> {
    let payload: Value = serde_json::from_str(&config.payload)
        .map_err(|error| CoreError::new("auth-jwt-payload").arg("message", error.to_string()))?;
    if !payload.is_object() {
        return Err(CoreError::new("auth-jwt-payload").arg("message", "objet JSON attendu"));
    }
    let key = encode_key(
        config.algorithm,
        config.secret.as_deref(),
        config.private_key.as_deref(),
    )?;
    encode(&Header::new(config.algorithm), &payload, &key)
        .map_err(|error| CoreError::new("auth-jwt-sign").arg("message", error.to_string()))
}

/// Valeur d'en-tête ou de requête à partir du jeton JWT.
pub fn authorization(config: &JwtConfig) -> Result<(String, String), CoreError> {
    let token = token(config)?;
    let prefix = config.header_prefix.as_deref().unwrap_or("Bearer").trim();
    let value = if prefix.is_empty() {
        token
    } else {
        format!("{prefix} {token}")
    };
    let name = if config.add_to == "query" {
        "access_token"
    } else {
        "Authorization"
    };
    Ok((name.to_owned(), value))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AsapConfig {
    pub issuer: String,
    pub audience: String,
    pub key_id: String,
    pub private_key: String,
    pub algorithm: Algorithm,
}

impl AsapConfig {
    pub fn from_map(map: &Map) -> Result<Self, CoreError> {
        Ok(Self {
            issuer: required(map, "issuer")?,
            audience: required(map, "audience")?,
            key_id: required(map, "keyId")?,
            private_key: required(map, "privateKey")?,
            algorithm: parse_algorithm(&text(map, "algorithm").unwrap_or_else(|| "RS256".into()))?,
        })
    }
}

/// Jeton `Bearer` ASAP, valable une heure, `kid` dans l'en-tête JWT.
pub fn asap_token(config: &AsapConfig, now_unix: u64) -> Result<String, CoreError> {
    let claims = json!({
        "iss": config.issuer,
        "aud": config.audience,
        "iat": now_unix,
        "exp": now_unix + 3600,
    });
    let key = encode_key(config.algorithm, None, Some(&config.private_key))?;
    let mut header = Header::new(config.algorithm);
    header.kid = Some(config.key_id.clone());
    encode(&header, &claims, &key)
        .map_err(|error| CoreError::new("auth-jwt-sign").arg("message", error.to_string()))
}

/// En-tête `Authorization: Bearer <jeton ASAP>`.
pub fn asap_header(config: &AsapConfig, now_unix: u64) -> Result<(String, String), CoreError> {
    Ok((
        "Authorization".into(),
        format!("Bearer {}", asap_token(config, now_unix)?),
    ))
}

// `Value` et `JsonMap` restent disponibles pour les appelants qui construisent
// un payload avant de le sérialiser.
#[allow(dead_code)]
fn empty_claim() -> Value {
    Value::Object(JsonMap::new())
}
