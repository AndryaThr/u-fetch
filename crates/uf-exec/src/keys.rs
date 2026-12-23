//! Lecture des certificats client : PEM (clé chiffrée ou non) et PKCS#12.

use std::path::Path;

use pkcs8::der::asn1::{AnyRef, OctetStringRef};
use pkcs8::der::{Decode, Encode};
use pkcs8::spki::AlgorithmIdentifierRef;
use pkcs8::{EncryptedPrivateKeyInfoRef, ObjectIdentifier, PrivateKeyInfoRef};
use uf_model::CoreError;

use crate::http::ClientCert;

pub(crate) fn failure(message: impl ToString) -> CoreError {
    CoreError::new("tls-client-cert-invalid").arg("message", message.to_string())
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, CoreError> {
    std::fs::read(path).map_err(|e| failure(format!("{} : {e}", path.display())))
}

/// Clé privée PEM (PKCS#8, chiffrée ou non, PKCS#1 ou SEC1) en DER PKCS#8.
pub(crate) fn pkcs8_key(pem: &[u8], passphrase: &str) -> Result<Vec<u8>, CoreError> {
    const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
    const EC: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
    let blocks = pem::parse_many(pem).map_err(failure)?;
    let block = blocks
        .iter()
        .find(|block| block.tag().ends_with("PRIVATE KEY"))
        .ok_or_else(|| failure("PRIVATE KEY"))?;
    let der = block.contents();
    if block.headers().get("DEK-Info").is_some() {
        return Err(CoreError::new("tls-client-key-legacy"));
    }
    let wrap = |oid, parameters| {
        PrivateKeyInfoRef::new(
            AlgorithmIdentifierRef {
                oid,
                parameters: Some(parameters),
            },
            OctetStringRef::new(der).map_err(failure)?,
        )
        .to_der()
        .map_err(failure)
    };
    match block.tag() {
        "ENCRYPTED PRIVATE KEY" => Ok(EncryptedPrivateKeyInfoRef::try_from(der)
            .map_err(failure)?
            .decrypt(passphrase)
            .map_err(failure)?
            .as_bytes()
            .to_vec()),
        "RSA PRIVATE KEY" => wrap(RSA, AnyRef::NULL),
        "EC PRIVATE KEY" => {
            let curve = sec1::EcPrivateKey::from_der(der)
                .map_err(failure)?
                .parameters
                .and_then(|p| p.named_curve())
                .ok_or_else(|| failure("EC PARAMETERS"))?;
            wrap(EC, AnyRef::from(&curve))
        }
        _ => Ok(der.to_vec()),
    }
}

/// Chaîne de certificats et clé PKCS#8, en DER.
pub(crate) fn chain(cert: &ClientCert) -> Result<(Vec<Vec<u8>>, Vec<u8>), CoreError> {
    let passphrase = cert.passphrase.as_deref().unwrap_or_default();
    if let Some(path) = &cert.pfx {
        let store = p12_keystore::KeyStore::from_pkcs12(
            &read(path)?,
            passphrase,
            p12_keystore::Pkcs12ImportPolicy::Strict,
        )
        .map_err(failure)?;
        let (_, entry) = store
            .private_key_chain()
            .ok_or_else(|| failure("PRIVATE KEY"))?;
        let certs = entry.certs().iter().map(|c| c.as_der().to_vec()).collect();
        return Ok((certs, entry.key().as_der().to_vec()));
    }
    let path = cert
        .cert
        .as_ref()
        .ok_or_else(|| failure("cert, key, pfx"))?;
    let certs = pem::parse_many(read(path)?)
        .map_err(failure)?
        .into_iter()
        .filter(|block| block.tag() == "CERTIFICATE")
        .map(|block| block.contents().to_vec())
        .collect();
    let key = cert.key.as_ref().unwrap_or(path);
    Ok((certs, pkcs8_key(&read(key)?, passphrase)?))
}
