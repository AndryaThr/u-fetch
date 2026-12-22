//! Authentification Hawk (MAC SHA-256).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use uf_model::CoreError;
use uf_model::node::Map;

use crate::{required, text};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HawkConfig {
    pub id: String,
    pub key: String,
    pub algorithm: String,
    pub ext: Option<String>,
    pub app: Option<String>,
    pub dlg: Option<String>,
}

impl HawkConfig {
    pub fn from_map(map: &Map) -> Result<Self, CoreError> {
        Ok(Self {
            id: required(map, "id")?,
            key: required(map, "key")?,
            algorithm: text(map, "algorithm").unwrap_or_else(|| "sha256".into()),
            ext: text(map, "ext"),
            app: text(map, "app"),
            dlg: text(map, "dlg"),
        })
    }
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("clé HMAC de toute taille");
    Mac::update(&mut mac, data);
    Mac::finalize(mac).into_bytes().to_vec()
}

/// En-tête `Authorization: Hawk ...`. Le hash de corps suit Hawk 4.
pub fn header(
    config: &HawkConfig,
    method: &str,
    url: &str,
    content_type: Option<&str>,
    body: &[u8],
    timestamp: u64,
    nonce: &str,
) -> Result<String, CoreError> {
    if !config.algorithm.eq_ignore_ascii_case("sha256") {
        return Err(
            CoreError::new("auth-hawk-algorithm").arg("algorithm", config.algorithm.clone())
        );
    }
    let parsed = url::Url::parse(url)
        .map_err(|error| CoreError::new("auth-url-invalid").arg("message", error.to_string()))?;
    let mut resource = parsed.path().to_owned();
    if let Some(query) = parsed.query() {
        resource.push('?');
        resource.push_str(query);
    }
    let host = parsed.host_str().unwrap_or_default();
    let port = parsed.port_or_known_default().unwrap_or(0);
    let hash = if body.is_empty() {
        String::new()
    } else {
        // Type seul, en minuscules, sans `charset` ni `boundary`.
        let media = content_type.unwrap_or("").split(';').next().unwrap_or("");
        let media = media.trim().to_ascii_lowercase();
        let payload = format!("hawk.1.payload\n{media}\n");
        let mut payload = payload.into_bytes();
        payload.extend_from_slice(body);
        payload.push(b'\n');
        STANDARD.encode(Sha256::digest(payload))
    };
    let mut normalized = format!(
        "hawk.1.header\n{timestamp}\n{nonce}\n{}\n{resource}\n{host}\n{port}\n{hash}\n{}\n",
        method.to_uppercase(),
        config
            .ext
            .as_deref()
            .unwrap_or("")
            .replace('\\', "\\\\")
            .replace('\n', "\\n")
    );
    // `dlg` n'a de sens qu'avec `app` : sans elle, Hawk ne le signe pas.
    if let Some(app) = &config.app {
        normalized.push_str(app);
        normalized.push('\n');
        normalized.push_str(config.dlg.as_deref().unwrap_or(""));
        normalized.push('\n');
    }
    let mac = STANDARD.encode(hmac(config.key.as_bytes(), normalized.as_bytes()));
    let mut header = format!(
        "Hawk id=\"{}\", ts=\"{}\", nonce=\"{}\", mac=\"{mac}\"",
        config.id, timestamp, nonce
    );
    if !hash.is_empty() {
        header.push_str(&format!(", hash=\"{hash}\""));
    }
    if let Some(ext) = &config.ext {
        header.push_str(&format!(
            ", ext=\"{}\"",
            ext.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    if let Some(app) = &config.app {
        header.push_str(&format!(", app=\"{app}\""));
        if let Some(dlg) = &config.dlg {
            header.push_str(&format!(", dlg=\"{dlg}\""));
        }
    }
    Ok(header)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exemples de la spécification (mozilla/hawk, API.md).
    fn specified(method: &str, content_type: Option<&str>, body: &[u8]) -> String {
        let config = HawkConfig {
            id: "dh37fgj492je".into(),
            key: "werxhqb98rpaxn39848xrunpaw3489ruxnpa98w4rxn".into(),
            algorithm: "sha256".into(),
            ext: Some("some-app-ext-data".into()),
            ..HawkConfig::default()
        };
        let url = "http://example.com:8000/resource/1?b=1&a=2";
        header(
            &config,
            method,
            url,
            content_type,
            body,
            1_353_832_234,
            "j4h3g2",
        )
        .unwrap()
    }

    #[test]
    fn official_request_vector() {
        let header = specified("GET", None, b"");
        assert!(
            header.contains("mac=\"6R4rV5iE+NPoym+WwjeHzjAGXUtLNIxmo1vpMofpLAE=\""),
            "{header}"
        );
        assert!(!header.contains("hash="));
    }

    #[test]
    fn official_payload_vector_ignores_content_type_parameters() {
        for content_type in ["text/plain", "Text/Plain; charset=utf-8"] {
            let header = specified("POST", Some(content_type), b"Thank you for flying Hawk");
            assert!(
                header.contains("hash=\"Yi9LfIIFRtBEPt74PVmbTF/xVAwPn7ub15ePICfgnuY=\"")
                    && header.contains("mac=\"aSe1DERmZuRl3pI36/9BdZmnErTw3sNzOOAUlfeKjVw=\""),
                "{header}"
            );
        }
    }
}
