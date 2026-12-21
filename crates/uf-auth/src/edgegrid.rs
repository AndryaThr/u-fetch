//! Akamai EdgeGrid v1 (EG1-HMAC-SHA256).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{required, text};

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
    selected.sort_by_key(|(name, _)| name.to_ascii_lowercase());
    let mut out = String::new();
    for (name, value) in selected {
        out.push_str(&name.to_ascii_lowercase());
        out.push(':');
        let collapsed = value
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        out.push_str(&collapsed);
        out.push('\t');
    }
    out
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
