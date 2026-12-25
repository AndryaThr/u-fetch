//! Secrets (plan 15, volet P1) : stockage hors collection, clé de trousseau et masquage.

use std::collections::HashMap;
use std::sync::Mutex;

use uf_model::CoreError;
pub use uf_vars::mask;

/// Stockage des secrets personnels. L'implémentation de production vit côté
/// plateforme (`KeyringStore`) ; les tests utilisent `MemSecretStore`.
pub trait SecretStore: Send + Sync + std::fmt::Debug {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> Result<(), CoreError>;
    fn delete(&self, key: &str) -> Result<(), CoreError>;
}

/// Jeton de 256 bits, à présenter par un client.
pub fn random_token() -> Result<String, CoreError> {
    let bytes = uf_auth::random_bytes::<32>()?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Clé de trousseau d'un secret : `ufetch/{collectionId}/{scopeId}/{nom}`.
/// `scopeId` est l'id d'environnement, `collection` ou `global`.
pub fn secret_key(collection_id: &str, scope_id: &str, name: &str) -> String {
    format!("ufetch/{collection_id}/{scope_id}/{name}")
}

/// Vrai si `text` ressemble à un secret : préfixe d'un fournisseur connu, jeton
/// JWT, clé privée, identifiants dans une URL, ou longue suite aléatoire.
pub fn resembles_secret(text: &str) -> bool {
    const PREFIXES: [&str; 17] = [
        "ghp_",
        "gho_",
        "ghs_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "xoxp-",
        "xapp-",
        "sk-",
        "sk_live_",
        "rk_live_",
        "AIza",
        "AKIA",
        "ASIA",
        "npm_",
        "pypi-",
        "AGE-SECRET-KEY-",
    ];
    if text.contains("-----BEGIN ") && text.contains("PRIVATE KEY") {
        return true;
    }
    text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';'))
        .filter(|word| !word.contains("{{"))
        .any(|word| {
            let known = PREFIXES
                .iter()
                .any(|p| word.strip_prefix(p).is_some_and(|rest| rest.len() >= 12));
            let jwt = word.starts_with("eyJ") && word.matches('.').count() == 2;
            let in_url = word.split_once("://").is_some_and(|(_, rest)| {
                let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
                authority
                    .rsplit_once('@')
                    .and_then(|(user, _)| user.split_once(':'))
                    .is_some_and(|(_, password)| !password.is_empty())
            });
            known || jwt || in_url || random(word)
        })
}

/// Longue suite de lettres et de chiffres trop variée pour être un mot. Un
/// identifiant d'élément (ULID) ou un UUID n'en est pas une.
fn random(word: &str) -> bool {
    let token = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-');
    let lower = word.chars().any(|c| c.is_ascii_lowercase());
    let upper = word.chars().any(|c| c.is_ascii_uppercase());
    let digit = word.chars().any(|c| c.is_ascii_digit());
    if word.len() < 24 || !word.chars().all(token) || !(lower && upper && digit) {
        return false;
    }
    let mut counts = [0u32; 128];
    word.bytes().for_each(|b| counts[usize::from(b)] += 1);
    let len = word.len() as f64;
    let entropy: f64 = counts
        .iter()
        .filter(|&&n| n > 0)
        .map(|&n| {
            let p = f64::from(n) / len;
            -p * p.log2()
        })
        .sum();
    entropy > 3.9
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

#[cfg(not(target_os = "wasi"))]
/// Trousseau de l'OS : Windows Credential Manager, Secret Service sur Linux.
#[derive(Debug, Default)]
pub struct KeyringStore;

#[cfg(not(target_os = "wasi"))]
impl KeyringStore {
    pub fn new() -> Self {
        Self
    }

    fn entry(key: &str) -> Result<keyring::Entry, CoreError> {
        keyring::Entry::new("u-fetch", key).map_err(store_error)
    }
}

#[cfg(not(target_os = "wasi"))]
fn store_error(error: keyring::Error) -> CoreError {
    if matches!(error, keyring::Error::NoDefaultStore) {
        CoreError::new("secret-store-unavailable")
    } else {
        CoreError::new("secret-store-failed").arg("message", error.to_string())
    }
}

#[cfg(not(target_os = "wasi"))]
impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> Option<String> {
        // L'identité age peut venir de l'environnement, comme une surcharge de variable.
        if key == crate::team::IDENTITY_KEY
            && let Ok(identity) = std::env::var(crate::team::IDENTITY_ENV)
            && !identity.trim().is_empty()
        {
            return Some(identity);
        }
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
    fn secrets_are_told_from_ordinary_values() {
        let github = format!("ghp_{}", "a1B2".repeat(9));
        let url = format!("https://user:{}@example.test/", "pass");
        for text in [
            &github,
            &url,
            "eyJhbGciOi.eyJzdWIi.c2ln",
            "x9Kq2LmZ8vRt4WnB7yPc3HsD",
        ] {
            assert!(resembles_secret(text), "{text}");
        }
        for text in [
            "staging",
            "https://example.test/users?page=1",
            "{{token}}",
            "01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "123e4567-e89b-12d3-a456-426614174000",
            "Une phrase tout à fait ordinaire, avec 3 chiffres.",
        ] {
            assert!(!resembles_secret(text), "{text}");
        }
    }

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
