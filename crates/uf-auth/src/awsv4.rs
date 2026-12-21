//! Signature AWS Signature Version 4.

use std::collections::BTreeMap;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{required, text};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AwsV4Config {
    pub access_key: String,
    pub secret_key: String,
    pub session_token: Option<String>,
    pub region: String,
    pub service: String,
}

impl AwsV4Config {
    pub fn from_map(map: &Map) -> Result<Self, CoreError> {
        Ok(Self {
            access_key: required(map, "accessKey")?,
            secret_key: required(map, "secretKey")?,
            session_token: text(map, "sessionToken"),
            region: text(map, "region").unwrap_or_else(|| "us-east-1".into()),
            service: text(map, "service").unwrap_or_else(|| "execute-api".into()),
        })
    }
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("clé HMAC de toute taille");
    Mac::update(&mut mac, data);
    Mac::finalize(mac).into_bytes().to_vec()
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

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

fn canonical_query(query: &str) -> String {
    let mut pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes())
        .map(|(key, value)| (encode(&key), encode(&value)))
        .collect();
    pairs.sort();
    pairs
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn collapse(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// En-têtes à ajouter : `Authorization`, `x-amz-date`, `x-amz-content-sha256`
/// et, si présent, `x-amz-security-token`. `headers` sont ceux déjà prévus.
pub fn sign(
    config: &AwsV4Config,
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    timestamp: u64,
) -> Result<Vec<(String, String)>, CoreError> {
    let parsed = url::Url::parse(url)
        .map_err(|error| CoreError::new("auth-url-invalid").arg("message", error.to_string()))?;
    let when = OffsetDateTime::from_unix_timestamp(timestamp as i64)
        .map_err(|error| CoreError::new("auth-time").arg("message", error.to_string()))?;
    let amz_date = format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        when.year(),
        u8::from(when.month()),
        when.day(),
        when.hour(),
        when.minute(),
        when.second()
    );
    let date = &amz_date[..8];
    let payload_hash = sha256_hex(body);
    let mut signed: BTreeMap<String, String> = BTreeMap::new();
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "authorization"
                | "content-length"
                | "user-agent"
                | "accept"
                | "accept-encoding"
                | "connection"
        ) {
            continue;
        }
        signed.insert(lower, collapse(value));
    }
    let host = match parsed.port() {
        Some(port) => format!("{}:{port}", parsed.host_str().unwrap_or_default()),
        None => parsed.host_str().unwrap_or_default().to_owned(),
    };
    signed.insert("host".into(), host);
    if config.service == "s3" {
        signed.insert("x-amz-content-sha256".into(), payload_hash.clone());
    }
    signed.insert("x-amz-date".into(), amz_date.clone());
    if let Some(token) = &config.session_token {
        signed.insert("x-amz-security-token".into(), token.clone());
    }
    let signed_headers = signed.keys().cloned().collect::<Vec<_>>().join(";");
    let canonical_headers = signed
        .iter()
        .map(|(name, value)| format!("{name}:{value}\n"))
        .collect::<String>();
    let canonical_uri = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };
    let canonical_request = format!(
        "{}\n{canonical_uri}\n{}\n{canonical_headers}\n{signed_headers}\n{payload_hash}",
        method.to_uppercase(),
        canonical_query(parsed.query().unwrap_or_default())
    );
    let scope = format!("{date}/{}/{}/aws4_request", config.region, config.service);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );
    let mut key = hmac(
        format!("AWS4{}", config.secret_key).as_bytes(),
        date.as_bytes(),
    );
    key = hmac(&key, config.region.as_bytes());
    key = hmac(&key, config.service.as_bytes());
    key = hmac(&key, b"aws4_request");
    let signature = hex::encode(hmac(&key, string_to_sign.as_bytes()));
    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
        config.access_key
    );
    let mut out = vec![
        ("Authorization".into(), authorization),
        ("X-Amz-Date".into(), amz_date),
    ];
    if config.service == "s3" {
        out.push(("X-Amz-Content-Sha256".into(), payload_hash));
    }
    if let Some(token) = &config.session_token {
        out.push(("X-Amz-Security-Token".into(), token.clone()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vecteur classique de la documentation AWS : ListUsers IAM.
    #[test]
    fn aws_list_users_vector() {
        let config = AwsV4Config {
            access_key: "AKIDEXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
            session_token: None,
            region: "us-east-1".into(),
            service: "iam".into(),
        };
        let headers = vec![(
            "Content-Type".into(),
            "application/x-www-form-urlencoded; charset=utf-8".into(),
        )];
        let out = sign(
            &config,
            "GET",
            "https://iam.amazonaws.com/?Action=ListUsers&Version=2010-05-08",
            &headers,
            b"",
            1_440_938_160,
        )
        .unwrap();
        let auth = &out[0].1;
        assert!(
            auth.contains("Credential=AKIDEXAMPLE/20150830/us-east-1/iam/aws4_request"),
            "{auth}"
        );
        assert!(
            auth.ends_with(
                "Signature=5d672d79c15b13162d9279b0855cfba6789a8edb4c82c400e06b5924a6f2b5d7"
            ),
            "{auth}"
        );
    }
}
