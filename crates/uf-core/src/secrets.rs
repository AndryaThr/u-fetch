//! Secrets (plan 15, volet P1) : stockage hors collection, clé de trousseau et masquage.

use std::collections::HashMap;
use std::sync::Mutex;

use uf_model::CoreError;

/// Stockage des secrets personnels. L'implémentation de production vit côté
/// plateforme (`KeyringStore`) ; les tests utilisent `MemSecretStore`.
pub trait SecretStore: Send + Sync + std::fmt::Debug {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> Result<(), CoreError>;
    fn delete(&self, key: &str) -> Result<(), CoreError>;
}

/// Clé de trousseau d'un secret : `ufetch/{collectionId}/{scopeId}/{nom}`.
/// `scopeId` est l'id d'environnement, `collection` ou `global`.
pub fn secret_key(collection_id: &str, scope_id: &str, name: &str) -> String {
    format!("ufetch/{collection_id}/{scope_id}/{name}")
}

/// Remplace chaque valeur secrète par `••••`, les plus longues d'abord.
pub fn mask(text: &str, secrets: &[String]) -> String {
    let mut sorted: Vec<&String> = secrets.iter().filter(|s| !s.is_empty()).collect();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let mut out = text.to_owned();
    for secret in sorted {
        out = out.replace(secret.as_str(), "••••");
    }
    out
}

/// Secrets en mémoire (tests, ou repli si le trousseau est indisponible).
#[derive(Debug, Default)]
pub struct MemSecretStore {
    inner: Mutex<HashMap<String, String>>,
}

impl MemSecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn contains(&self, key: &str) -> bool {
        self.inner.lock().expect("verrou").contains_key(key)
    }
}

impl SecretStore for MemSecretStore {
    fn get(&self, key: &str) -> Option<String> {
        self.inner.lock().expect("verrou").get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.inner
            .lock()
            .expect("verrou")
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), CoreError> {
        self.inner.lock().expect("verrou").remove(key);
        Ok(())
    }
}

/// Trousseau de l'OS : Windows Credential Manager, Secret Service sur Linux.
#[derive(Debug, Default)]
pub struct KeyringStore;

impl KeyringStore {
    pub fn new() -> Self {
        Self
    }

    fn entry(key: &str) -> Result<keyring::Entry, CoreError> {
        keyring::Entry::new("u-fetch", key).map_err(store_error)
    }
}

fn store_error(error: keyring::Error) -> CoreError {
    if matches!(error, keyring::Error::NoDefaultStore) {
        CoreError::new("secret-store-unavailable")
    } else {
        CoreError::new("secret-store-failed").arg("message", error.to_string())
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> Option<String> {
        Self::entry(key).ok()?.get_password().ok()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), CoreError> {
        Self::entry(key)?.set_password(value).map_err(store_error)
    }

    fn delete(&self, key: &str) -> Result<(), CoreError> {
        match Self::entry(key)?.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(store_error(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrips_and_masks() {
        let store = MemSecretStore::new();
        let key = secret_key("C1", "env1", "apiKey");
        assert_eq!(key, "ufetch/C1/env1/apiKey");
        assert_eq!(store.get(&key), None);
        store.set(&key, "s3cret").unwrap();
        assert_eq!(store.get(&key).as_deref(), Some("s3cret"));
        assert!(store.contains(&key));
        store.delete(&key).unwrap();
        assert_eq!(store.get(&key), None);
        assert!(store.delete(&key).is_ok());

        let hidden = mask("token=s3cret&short=x", &["s3cret".into(), "x".into()]);
        assert!(!hidden.contains("s3cret"));
        assert!(!hidden.contains("=x"));
        assert!(hidden.contains("••••"));
        assert_eq!(mask("abc", &["abcd".into()]), "abc");
    }
}
