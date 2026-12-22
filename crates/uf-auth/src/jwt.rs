//! JWT Bearer (RFC 7515/7518) et jetons ASAP.

use base64::Engine as _;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Map as JsonMap, Value, json};
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{required, text};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JwtConfig {
    pub algorithm: Algorithm,
    pub secret: Option<String>,
    /// Le secret est écrit en base64 (standard ou URL) : la clé est binaire.
    pub secret_base64: bool,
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
            secret_base64: text(map, "secretBase64").as_deref() == Some("true"),
            private_key: text(map, "privateKey"),
            payload: text(map, "payload").unwrap_or_else(|| "{}".into()),
            // Un préfixe vide est un choix : le jeton est alors envoyé seul.
            header_prefix: map
                .get("headerPrefix")
                .map(|_| text(map, "headerPrefix").unwrap_or_default()),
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
    secret_base64: bool,
    private_key: Option<&str>,
) -> Result<EncodingKey, CoreError> {
    let error = |message: String| CoreError::new("auth-jwt-key").arg("message", message);
    match config_algorithm {
        Algorithm::HS256 | Algorithm::HS384 | Algorithm::HS512 => {
            let secret = secret
                .ok_or_else(|| CoreError::new("auth-config-missing").arg("field", "secret"))?;
            if !secret_base64 {
                return Ok(EncodingKey::from_secret(secret.as_bytes()));
            }
            let lenient = GeneralPurposeConfig::new()
                .with_decode_padding_mode(DecodePaddingMode::Indifferent);
            GeneralPurpose::new(&URL_SAFE, lenient)
                .decode(secret.trim().replace('+', "-").replace('/', "_"))
                .map(|bytes| EncodingKey::from_secret(&bytes))
                .map_err(|e| error(e.to_string()))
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
        config.secret_base64,
        config.private_key.as_deref(),
    )?;
    encode(&Header::new(config.algorithm), &payload, &key)
        .map_err(|error| CoreError::new("auth-jwt-sign").arg("message", error.to_string()))
}

/// Valeur d'en-tête ou de requête à partir du jeton JWT.
pub fn authorization(config: &JwtConfig) -> Result<(String, String), CoreError> {
    let token = token(config)?;
    if config.add_to == "query" {
        return Ok(("access_token".into(), token));
    }
    let prefix = config.header_prefix.as_deref().unwrap_or("Bearer").trim();
    let value = if prefix.is_empty() {
        token
    } else {
        format!("{prefix} {token}")
    };
    Ok(("Authorization".into(), value))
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
    let key = encode_key(config.algorithm, None, false, Some(&config.private_key))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::DecodingKey;
    use jsonwebtoken::crypto::{sign, verify};

    fn vectors() -> Value {
        serde_json::from_str(include_str!("../tests/vectors/rfc7515.json")).unwrap()
    }

    fn part<'a>(vectors: &'a Value, algorithm: &str, name: &str) -> &'a str {
        vectors[algorithm][name].as_str().unwrap()
    }

    #[test]
    fn rfc7515_a1_hs256() {
        let all = vectors();
        let key = encode_key(Algorithm::HS256, Some(part(&all, "HS256", "k")), true, None).unwrap();
        let input = part(&all, "HS256", "input").as_bytes();
        assert_eq!(
            sign(input, &key, Algorithm::HS256).unwrap(),
            part(&all, "HS256", "signature")
        );
    }

    #[test]
    fn rfc7515_a2_rs256() {
        let all = vectors();
        let pem = Some(part(&all, "RS256", "pem"));
        let input = part(&all, "RS256", "input").as_bytes();
        let key = encode_key(Algorithm::RS256, None, false, pem).unwrap();
        assert_eq!(
            sign(input, &key, Algorithm::RS256).unwrap(),
            part(&all, "RS256", "signature")
        );
        // RSA-PSS est aléatoire : la clé publique de la RFC valide la signature.
        let public =
            DecodingKey::from_rsa_components(part(&all, "RS256", "n"), part(&all, "RS256", "e"))
                .unwrap();
        let key = encode_key(Algorithm::PS256, None, false, pem).unwrap();
        let signature = sign(input, &key, Algorithm::PS256).unwrap();
        assert!(verify(&signature, input, &public, Algorithm::PS256).unwrap());
    }

    #[test]
    fn rfc7515_a3_es256() {
        let all = vectors();
        let input = part(&all, "ES256", "input").as_bytes();
        let public =
            DecodingKey::from_ec_components(part(&all, "ES256", "x"), part(&all, "ES256", "y"))
                .unwrap();
        let key = encode_key(
            Algorithm::ES256,
            None,
            false,
            Some(part(&all, "ES256", "pem")),
        )
        .unwrap();
        // ECDSA est aléatoire : on vérifie la signature de la RFC et la nôtre.
        for signature in [
            part(&all, "ES256", "signature").to_owned(),
            sign(input, &key, Algorithm::ES256).unwrap(),
        ] {
            assert!(verify(&signature, input, &public, Algorithm::ES256).unwrap());
        }
    }

    #[test]
    fn the_prefix_is_optional_and_never_sent_in_the_url() {
        let mut config = JwtConfig {
            secret: Some("s".into()),
            payload: "{}".into(),
            ..JwtConfig::default()
        };
        assert!(authorization(&config).unwrap().1.starts_with("Bearer ey"));
        config.header_prefix = Some(String::new());
        assert!(authorization(&config).unwrap().1.starts_with("ey"));
        config.header_prefix = None;
        config.add_to = "query".into();
        let (name, value) = authorization(&config).unwrap();
        assert_eq!(name, "access_token");
        assert!(value.starts_with("ey"));
    }
}
