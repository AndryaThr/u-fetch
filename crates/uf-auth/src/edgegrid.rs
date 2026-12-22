//! Akamai EdgeGrid v1 (EG1-HMAC-SHA256).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{required, text};

/// Taille maximale du corps haché, celle des clients officiels.
const MAX_BODY: usize = 131_072;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EdgeGridConfig {
    pub client_token: String,
    pub client_secret: String,
    pub access_token: String,
    pub base_url: Option<String>,
    pub headers_to_sign: Vec<String>,
}

impl EdgeGridConfig {
    pub fn from_map(map: &Map) -> Result<Self, CoreError> {
        Ok(Self {
            client_token: required(map, "clientToken")?,
            client_secret: required(map, "clientSecret")?,
            access_token: required(map, "accessToken")?,
            base_url: text(map, "baseUrl"),
            headers_to_sign: text(map, "headersToSign")
                .map(|names| {
                    names
                        .split([',', ' '])
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("clé HMAC de toute taille");
    Mac::update(&mut mac, data);
    Mac::finalize(mac).into_bytes().to_vec()
}

/// En-têtes signés, dans l'ordre configuré (il fait partie du contrat de l'API).
fn canonical_headers(headers: &[(String, String)], names: &[String]) -> String {
    let mut selected: Vec<(&str, &str)> = Vec::new();
    for name in names {
        if let Some((actual, value)) = headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .filter(|(_, value)| !value.trim().is_empty())
        {
            selected.push((actual, value));
        }
    }
    selected
        .into_iter()
        .map(|(name, value)| {
            let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("{}:{value}", name.to_ascii_lowercase())
        })
        .collect::<Vec<_>>()
        .join("\t")
}

/// En-tête `Authorization` EdgeGrid.
pub fn header(
    config: &EdgeGridConfig,
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    timestamp: u64,
    nonce: &str,
) -> Result<String, CoreError> {
    let body = &body[..body.len().min(MAX_BODY)];
    sign(config, method, url, headers, body, timestamp, nonce)
}

fn sign(
    config: &EdgeGridConfig,
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    timestamp: u64,
    nonce: &str,
) -> Result<String, CoreError> {
    let parsed = url::Url::parse(url)
        .map_err(|error| CoreError::new("auth-url-invalid").arg("message", error.to_string()))?;
    let when = OffsetDateTime::from_unix_timestamp(timestamp as i64)
        .map_err(|error| CoreError::new("auth-time").arg("message", error.to_string()))?;
    let stamp = format!(
        "{:04}{:02}{:02}T{:02}:{:02}:{:02}+0000",
        when.year(),
        u8::from(when.month()),
        when.day(),
        when.hour(),
        when.minute(),
        when.second()
    );
    let prefix = format!(
        "EG1-HMAC-SHA256 client_token={};access_token={};timestamp={stamp};nonce={nonce};",
        config.client_token, config.access_token
    );
    let mut relative = parsed.path().to_owned();
    if relative.is_empty() {
        relative.push('/');
    }
    if let Some(query) = parsed.query() {
        relative.push('?');
        relative.push_str(query);
    }
    let content_hash = if method.eq_ignore_ascii_case("POST") && !body.is_empty() {
        STANDARD.encode(Sha256::digest(body))
    } else {
        String::new()
    };
    let data = format!(
        "{}\t{}\t{}\t{relative}\t{}\t{content_hash}\t{prefix}",
        method.to_uppercase(),
        parsed.scheme(),
        match parsed.port() {
            Some(port) => format!("{}:{port}", parsed.host_str().unwrap_or_default()),
            None => parsed.host_str().unwrap_or_default().to_owned(),
        },
        canonical_headers(headers, &config.headers_to_sign)
    );
    let signing_key = STANDARD.encode(hmac(config.client_secret.as_bytes(), stamp.as_bytes()));
    let signature = STANDARD.encode(hmac(signing_key.as_bytes(), data.as_bytes()));
    Ok(format!("{prefix}signature={signature}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Vecteurs du client officiel d'Akamai.
    #[test]
    fn official_akamai_vectors() {
        let data: Value =
            serde_json::from_str(include_str!("../tests/vectors/edgegrid.json")).unwrap();
        let string = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let config = EdgeGridConfig {
            client_token: string(&data["client_token"]),
            client_secret: string(&data["client_secret"]),
            access_token: string(&data["access_token"]),
            base_url: None,
            headers_to_sign: data["headers_to_sign"]
                .as_array()
                .unwrap()
                .iter()
                .map(string)
                .collect(),
        };
        let max = data["max_body"].as_u64().unwrap() as usize;
        let base = string(&data["base_url"]);
        let mut checked = 0;
        for case in data["tests"].as_array().unwrap() {
            let name = string(&case["testName"]);
            // Signature publiée incohérente : « Post uses passed-max-body » a
            // la même requête et une autre signature, qui, elle, est vérifiée.
            if name == "POST inside limit" {
                continue;
            }
            let request = &case["request"];
            let headers: Vec<(String, String)> = request["headers"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|entry| entry.as_object().unwrap())
                .map(|(name, value)| (name.clone(), string(value)))
                .collect();
            let body = string(&request["data"]).into_bytes();
            let signed = sign(
                &config,
                &string(&request["method"]),
                &format!("{}{}", base.trim_end_matches('/'), string(&request["path"])),
                &headers,
                &body[..body.len().min(max)],
                1_395_430_461, // 20140321T19:34:21+0000
                &string(&data["nonce"]),
            )
            .unwrap();
            assert_eq!(signed, string(&case["expectedAuthorization"]), "{name}");
            checked += 1;
        }
        assert_eq!(checked, 12);
    }

    #[test]
    fn only_the_first_128_kib_are_hashed() {
        let config = EdgeGridConfig::default();
        let sign =
            |body: &[u8]| header(&config, "POST", "https://a.test/", &[], body, 0, "n").unwrap();
        assert_eq!(sign(&[b'd'; MAX_BODY]), sign(&[b'd'; MAX_BODY + 1]));
        assert_ne!(sign(&[b'd'; MAX_BODY]), sign(&[b'd'; MAX_BODY - 1]));
    }
}
