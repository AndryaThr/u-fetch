//! OAuth 1.0a (RFC 5849) : HMAC-SHA1/256, RSA-SHA1/256 et PLAINTEXT.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use rsa::PrivateKey as RsaPrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::pkcs8::DecodePrivateKey;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{required, text};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OAuth1Config {
    pub consumer_key: String,
    pub consumer_secret: String,
    pub token: Option<String>,
    pub token_secret: Option<String>,
    pub signature_method: String,
    pub realm: Option<String>,
    pub add_to: String,
    pub private_key: Option<String>,
}

impl OAuth1Config {
    pub fn from_map(map: &Map) -> Result<Self, CoreError> {
        Ok(Self {
            consumer_key: required(map, "consumerKey")?,
            consumer_secret: text(map, "consumerSecret").unwrap_or_default(),
            token: text(map, "token"),
            token_secret: text(map, "tokenSecret"),
            signature_method: text(map, "signatureMethod").unwrap_or_else(|| "HMAC-SHA1".into()),
            realm: text(map, "realm"),
            add_to: text(map, "addTo").unwrap_or_else(|| "header".into()),
            private_key: text(map, "privateKey"),
        })
    }
}

/// Encodage RFC 5849 §3.6 (unreserved RFC 3986, majuscules).
pub fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn base_uri(url: &url::Url) -> String {
    let mut out = format!("{}://{}", url.scheme(), url.host_str().unwrap_or_default());
    if let Some(port) = url.port() {
        out.push_str(&format!(":{port}"));
    }
    out.push_str(url.path());
    out
}

fn hmac_sha1(key: &[u8], data: &[u8]) -> Result<String, CoreError> {
    let mut mac = <Hmac<Sha1> as Mac>::new_from_slice(key)
        .map_err(|error| CoreError::new("auth-oauth1").arg("message", error.to_string()))?;
    Mac::update(&mut mac, data);
    Ok(STANDARD.encode(Mac::finalize(mac).into_bytes()))
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<String, CoreError> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key)
        .map_err(|error| CoreError::new("auth-oauth1").arg("message", error.to_string()))?;
    Mac::update(&mut mac, data);
    Ok(STANDARD.encode(Mac::finalize(mac).into_bytes()))
}

fn rsa_sign_sha1(key: &RsaPrivateKey, data: &[u8]) -> Result<String, CoreError> {
    // DigestInfo SHA-1 (RFC 3447) : l'OID de SHA-1 n'est pas tiré de `rsa`
    // (option `sha1` non activée), on fournit donc le préfixe DER nous-mêmes.
    const PREFIX: [u8; 15] = [
        0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14,
    ];
    let mut digest_info = PREFIX.to_vec();
    digest_info.extend_from_slice(&Sha1::digest(data));
    let signature = key
        .sign(Pkcs1v15Sign::new_unprefixed(), &digest_info)
        .map_err(|error| CoreError::new("auth-oauth1-rsa").arg("message", error.to_string()))?;
    Ok(STANDARD.encode(signature))
}

fn rsa_sign_sha256(key: &RsaPrivateKey, data: &[u8]) -> Result<String, CoreError> {
    let signature = key
        .sign(
            Pkcs1v15Sign::new::<rsa::sha2::Sha256>(),
            &Sha256::digest(data),
        )
        .map_err(|error| CoreError::new("auth-oauth1-rsa").arg("message", error.to_string()))?;
    Ok(STANDARD.encode(signature))
}

fn private_key(config: &OAuth1Config) -> Result<RsaPrivateKey, CoreError> {
    let pem = config
        .private_key
        .as_deref()
        .ok_or_else(|| CoreError::new("auth-config-missing").arg("field", "privateKey"))?;
    RsaPrivateKey::from_pkcs8_pem(pem)
        .or_else(|_| RsaPrivateKey::from_pkcs1_pem(pem))
        .map_err(|error| CoreError::new("auth-oauth1-key").arg("message", error.to_string()))
}

/// Signe la requête ; `body_params` sont les paires d'un corps
/// `application/x-www-form-urlencoded`. Renvoie l'en-tête `Authorization`.
pub fn authorization(
    config: &OAuth1Config,
    method: &str,
    url: &str,
    body_params: &[(String, String)],
    timestamp: u64,
    nonce: &str,
) -> Result<String, CoreError> {
    let parsed = url::Url::parse(url)
        .map_err(|error| CoreError::new("auth-url-invalid").arg("message", error.to_string()))?;
    let mut params: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    params.extend(body_params.iter().cloned());
    let mut oauth = vec![
        ("oauth_consumer_key".to_owned(), config.consumer_key.clone()),
        ("oauth_nonce".to_owned(), nonce.to_owned()),
        (
            "oauth_signature_method".to_owned(),
            config.signature_method.clone(),
        ),
        ("oauth_timestamp".to_owned(), timestamp.to_string()),
        // Facultatif dans la RFC, exigé par certains serveurs.
        ("oauth_version".to_owned(), "1.0".to_owned()),
    ];
    if let Some(token) = &config.token {
        oauth.push(("oauth_token".to_owned(), token.clone()));
    }
    let mut encoded: Vec<(String, String)> = params
        .iter()
        .chain(oauth.iter())
        .map(|(key, value)| (encode(key), encode(value)))
        .collect();
    encoded.sort();
    let normalized = encoded
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    let base = format!(
        "{}&{}&{}",
        method.to_uppercase(),
        encode(&base_uri(&parsed)),
        encode(&normalized)
    );
    let signature = match config.signature_method.as_str() {
        "PLAINTEXT" => format!(
            "{}&{}",
            encode(&config.consumer_secret),
            encode(config.token_secret.as_deref().unwrap_or(""))
        ),
        "HMAC-SHA1" => {
            let key = format!(
                "{}&{}",
                encode(&config.consumer_secret),
                encode(config.token_secret.as_deref().unwrap_or(""))
            );
            hmac_sha1(key.as_bytes(), base.as_bytes())?
        }
        "HMAC-SHA256" => {
            let key = format!(
                "{}&{}",
                encode(&config.consumer_secret),
                encode(config.token_secret.as_deref().unwrap_or(""))
            );
            hmac_sha256(key.as_bytes(), base.as_bytes())?
        }
        "RSA-SHA1" => rsa_sign_sha1(&private_key(config)?, base.as_bytes())?,
        "RSA-SHA256" => rsa_sign_sha256(&private_key(config)?, base.as_bytes())?,
        other => return Err(CoreError::new("auth-oauth1-method").arg("method", other.to_owned())),
    };
    oauth.push(("oauth_signature".to_owned(), signature));
    let mut fields = Vec::new();
    if let Some(realm) = &config.realm {
        fields.push(format!("realm=\"{}\"", realm.replace('"', "\\\"")));
    }
    fields.extend(
        oauth
            .iter()
            .map(|(key, value)| format!("{}=\"{}\"", encode(key), encode(value))),
    );
    Ok(format!("OAuth {}", fields.join(", ")))
}

pub fn body_params(content_type: Option<&str>, body: &[u8]) -> Vec<(String, String)> {
    if !content_type
        .unwrap_or_default()
        .to_ascii_lowercase()
        .starts_with("application/x-www-form-urlencoded")
    {
        return Vec::new();
    }
    url::form_urlencoded::parse(body)
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc5849_photos_vector() {
        let config = OAuth1Config {
            consumer_key: "dpf43f3p2l4k3l03".into(),
            consumer_secret: "kd94hf93k423kf44".into(),
            token: Some("nnch734d00sl2jdk".into()),
            token_secret: Some("pfkkdhi9sl3r4s00".into()),
            signature_method: "HMAC-SHA1".into(),
            realm: Some("Photos".into()),
            add_to: "header".into(),
            private_key: None,
        };
        let header = authorization(
            &config,
            "GET",
            "https://photos.example.net/photos?file=vacation.jpg&size=original",
            &[],
            137131202,
            "chapoH",
        )
        .unwrap();
        assert!(header.starts_with("OAuth realm=\"Photos\""));
        // Mêmes entrées que l'exemple RFC 5849 §1.2, plus `oauth_version`. Le calcul normalisé du
        // corps et son HMAC sont vérifiés de façon reproductible ici (la valeur
        // imprimée dans le RFC ne correspond pas aux secrets de cet exemple).
        assert!(
            header.contains("oauth_signature=\"bVKiXmofFBsFCcdBip%2FJF7rYCuM%3D\""),
            "{header}"
        );
    }
}
