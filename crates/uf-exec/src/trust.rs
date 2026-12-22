//! Autorités de certification ajoutées à celles du système.
//!
//! libcurl remplace ses autorités par celles qu'on lui donne : on lui passe donc
//! la réunion des deux.

use std::path::PathBuf;
use std::sync::OnceLock;

use uf_model::CoreError;

/// PEM des autorités du système suivies de `files`.
pub(crate) fn bundle(files: &[PathBuf]) -> Result<Vec<u8>, CoreError> {
    static SYSTEM: OnceLock<String> = OnceLock::new();
    let system = SYSTEM.get_or_init(|| {
        let blocks: Vec<pem::Pem> = rustls_native_certs::load_native_certs()
            .certs
            .into_iter()
            .map(|der| pem::Pem::new("CERTIFICATE", der.to_vec()))
            .collect();
        pem::encode_many(&blocks)
    });
    let mut out = system.clone().into_bytes();
    for path in files {
        let invalid = |message: String| {
            CoreError::new("tls-ca-file")
                .arg("path", path.display().to_string())
                .arg("message", message)
        };
        let blocks: Vec<pem::Pem> = std::fs::read(path)
            .map_err(|e| invalid(e.to_string()))
            .and_then(|text| pem::parse_many(text).map_err(|e| invalid(e.to_string())))?
            .into_iter()
            .filter(|block| block.tag().ends_with("CERTIFICATE"))
            .collect();
        if blocks.is_empty() {
            return Err(invalid("CERTIFICATE".into()));
        }
        out.extend(pem::encode_many(&blocks).into_bytes());
    }
    Ok(out)
}
