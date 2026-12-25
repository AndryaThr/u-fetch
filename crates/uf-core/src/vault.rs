//! Coffre chiffré par une phrase de passe (plan 66) : les secrets d'un
//! navigateur, qui n'a pas de trousseau.
//!
//! Le fichier est chiffré en AES-256-GCM, avec une clé dérivée de la phrase par
//! Argon2id. La clé n'est qu'en mémoire, et s'oublie après [`IDLE`] sans usage.
//! Les noms des secrets ne sont lisibles qu'ouvert ; fermé, on sait seulement si
//! un nom donné y est, pour ne pas demander la phrase sans raison.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uf_model::CoreError;
use uf_store::storage::{FsStorage, Storage as _};

use crate::secrets::SecretStore;

/// Sans lecture ni écriture pendant ce temps, le coffre se referme.
pub const IDLE: Duration = Duration::from_secs(15 * 60);
/// Après un refus, la question n'est pas reposée aussitôt pour chaque secret.
const PATIENCE: Duration = Duration::from_secs(30);

/// Coût d'Argon2id pour un nouveau coffre : 64 Mio, 3 passes.
const MEMORY_KIB: u32 = 64 * 1024;
const PASSES: u32 = 3;

/// Ce que l'on demande à l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Choisir la phrase d'un nouveau coffre.
    Create,
    Unlock {
        /// La phrase précédente n'était pas la bonne.
        refused: bool,
    },
}

/// Demande la phrase de passe ; `None` : l'utilisateur renonce.
pub type AskPassphrase = Box<dyn Fn(Ask) -> Option<String> + Send + Sync>;

/// Fichier du coffre.
#[derive(Debug, Serialize, Deserialize)]
struct Sealed {
    version: u8,
    memory_kib: u32,
    passes: u32,
    salt: String,
    nonce: String,
    data: String,
    /// Empreintes salées des noms.
    names: BTreeSet<String>,
}

struct Opened {
    key: Key<Aes256Gcm>,
    salt: Vec<u8>,
    memory_kib: u32,
    passes: u32,
    values: BTreeMap<String, String>,
    used: Instant,
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.key.fill(0);
    }
}

#[derive(Default)]
struct State {
    opened: Option<Opened>,
    refused: Option<Instant>,
}

pub struct Vault {
    path: PathBuf,
    ask: AskPassphrase,
    idle: Duration,
    state: Mutex<State>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

fn failed(message: impl ToString) -> CoreError {
    CoreError::new("secret-store-failed").arg("message", message.to_string())
}

fn random<const N: usize>() -> [u8; N] {
    use aes_gcm::aead::OsRng;
    use aes_gcm::aead::rand_core::RngCore as _;
    let mut out = [0; N];
    OsRng.fill_bytes(&mut out);
    out
}

fn derive(
    passphrase: &str,
    salt: &[u8],
    memory_kib: u32,
    passes: u32,
) -> Result<Key<Aes256Gcm>, CoreError> {
    let params = Params::new(memory_kib, passes, 1, Some(32)).map_err(failed)?;
    let mut key = Key::<Aes256Gcm>::default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(failed)?;
    Ok(key)
}

fn print_of(salt: &[u8], name: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(salt);
    hash.update(name.as_bytes());
    STANDARD.encode(&hash.finalize()[..12])
}

impl Vault {
    pub fn new(path: PathBuf, ask: AskPassphrase) -> Self {
        Self {
            path,
            ask,
            idle: IDLE,
            state: Mutex::default(),
        }
    }

    fn sealed(&self) -> Result<Option<Sealed>, CoreError> {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(failed),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }

    /// Oublie la clé.
    pub fn lock(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .opened = None;
    }

    /// Donne le coffre ouvert à `run`, en demandant la phrase s'il le faut. Une
    /// seule question à la fois : les autres threads attendent sa réponse.
    fn with<T>(
        &self,
        wanted: Option<&str>,
        run: impl FnOnce(&mut Opened) -> Result<T, CoreError>,
    ) -> Result<Option<T>, CoreError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if (state.opened.as_ref()).is_some_and(|opened| opened.used.elapsed() > self.idle) {
            state.opened = None;
        }
        if state.opened.is_none() {
            let sealed = self.sealed()?;
            if let Some(name) = wanted {
                let Some(sealed) = &sealed else {
                    return Ok(None);
                };
                let salt = STANDARD.decode(&sealed.salt).map_err(failed)?;
                let held = sealed.names.contains(&print_of(&salt, name));
                if !held || (state.refused).is_some_and(|at| at.elapsed() < PATIENCE) {
                    return Ok(None);
                }
            }
            match self.open(sealed)? {
                Some(opened) => {
                    state.opened = Some(opened);
                    state.refused = None;
                }
                None => {
                    state.refused = Some(Instant::now());
                    return Ok(None);
                }
            }
        }
        let Some(opened) = state.opened.as_mut() else {
            return Ok(None);
        };
        opened.used = Instant::now();
        run(opened).map(Some)
    }

    fn open(&self, sealed: Option<Sealed>) -> Result<Option<Opened>, CoreError> {
        let Some(sealed) = sealed else {
            let Some(passphrase) = (self.ask)(Ask::Create).filter(|text| !text.is_empty()) else {
                return Ok(None);
            };
            let salt = random::<16>().to_vec();
            return Ok(Some(Opened {
                key: derive(&passphrase, &salt, MEMORY_KIB, PASSES)?,
                salt,
                memory_kib: MEMORY_KIB,
                passes: PASSES,
                values: BTreeMap::new(),
                used: Instant::now(),
            }));
        };
        let salt = STANDARD.decode(&sealed.salt).map_err(failed)?;
        let nonce = STANDARD.decode(&sealed.nonce).map_err(failed)?;
        let data = STANDARD.decode(&sealed.data).map_err(failed)?;
        if nonce.len() != 12 {
            return Err(failed("nonce"));
        }
        let mut refused = false;
        loop {
            let Some(passphrase) = (self.ask)(Ask::Unlock { refused }) else {
                return Ok(None);
            };
            let key = derive(&passphrase, &salt, sealed.memory_kib, sealed.passes)?;
            let clear = Aes256Gcm::new(&key).decrypt(Nonce::from_slice(&nonce), &data[..]);
            if let Ok(clear) = clear {
                return Ok(Some(Opened {
                    key,
                    salt,
                    memory_kib: sealed.memory_kib,
                    passes: sealed.passes,
                    values: serde_json::from_slice(&clear).map_err(failed)?,
                    used: Instant::now(),
                }));
            }
            refused = true;
        }
    }

    fn save(&self, opened: &Opened) -> Result<(), CoreError> {
        let nonce = random::<12>();
        let clear = serde_json::to_vec(&opened.values).map_err(failed)?;
        let data = Aes256Gcm::new(&opened.key)
            .encrypt(Nonce::from_slice(&nonce), &clear[..])
            .map_err(failed)?;
        let sealed = Sealed {
            version: 1,
            memory_kib: opened.memory_kib,
            passes: opened.passes,
            salt: STANDARD.encode(&opened.salt),
            nonce: STANDARD.encode(nonce),
            data: STANDARD.encode(data),
            names: (opened.values.keys())
                .map(|name| print_of(&opened.salt, name))
                .collect(),
        };
        let bytes = serde_json::to_vec(&sealed).map_err(failed)?;
        let (Some(dir), Some(name)) = (self.path.parent(), self.path.file_name()) else {
            return Err(failed("path"));
        };
        // Écrit à côté puis renommé : une coupure laisse l'ancien coffre.
        FsStorage::new(dir)
            .write(&name.to_string_lossy(), &bytes)
            .map_err(failed)
    }
}

impl SecretStore for Vault {
    fn get(&self, key: &str) -> Option<String> {
        self.with(Some(key), |opened| Ok(opened.values.get(key).cloned()))
            .ok()
            .flatten()
            .flatten()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.with(None, |opened| {
            let before = opened.values.insert(key.to_owned(), value.to_owned());
            self.save(opened).inspect_err(|_| {
                // Pas écrit : ne pas faire croire qu'il est gardé.
                match before {
                    Some(before) => opened.values.insert(key.to_owned(), before),
                    None => opened.values.remove(key),
                };
            })
        })?
        .ok_or_else(|| CoreError::new("secret-vault-locked"))
    }

    fn delete(&self, key: &str) -> Result<(), CoreError> {
        let held = self.with(Some(key), |opened| {
            opened.values.remove(key);
            self.save(opened)
        })?;
        match held {
            Some(()) => Ok(()),
            // Absent, ou phrase refusée : le secret y est encore.
            None if self.holds(key)? => Err(CoreError::new("secret-vault-locked")),
            None => Ok(()),
        }
    }
}

impl Vault {
    fn holds(&self, key: &str) -> Result<bool, CoreError> {
        let Some(sealed) = self.sealed()? else {
            return Ok(false);
        };
        let salt = STANDARD.decode(&sealed.salt).map_err(failed)?;
        Ok(sealed.names.contains(&print_of(&salt, key)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    type Asked = Arc<Mutex<Vec<Ask>>>;

    fn vault(dir: &std::path::Path, answers: &[Option<&str>]) -> (Vault, Asked) {
        let asked = Asked::default();
        let mut left: Vec<Option<String>> =
            answers.iter().map(|a| a.map(str::to_owned)).rev().collect();
        let (log, left) = (asked.clone(), {
            left.shrink_to_fit();
            Mutex::new(left)
        });
        let ask = move |ask| {
            log.lock().unwrap().push(ask);
            left.lock().unwrap().pop().expect("question de trop")
        };
        (Vault::new(dir.join("vault.json"), Box::new(ask)), asked)
    }

    #[test]
    fn secrets_come_back_with_the_passphrase_only() {
        let dir = tempfile::tempdir().unwrap();
        let (first, asked) = vault(dir.path(), &[Some("phrase")]);
        assert_eq!(first.get("absent"), None, "pas de coffre : pas de question");
        first.set("api/token", "s3cret-value").unwrap();
        first.set("api/other", "x").unwrap();
        first.delete("api/other").unwrap();
        assert_eq!(first.get("api/token").as_deref(), Some("s3cret-value"));
        assert_eq!(*asked.lock().unwrap(), [Ask::Create]);

        let text = std::fs::read_to_string(dir.path().join("vault.json")).unwrap();
        assert!(!text.contains("s3cret") && !text.contains("api/token"));

        let (second, asked) = vault(dir.path(), &[Some("fausse"), Some("phrase")]);
        assert_eq!(
            second.get("api/other"),
            None,
            "nom inconnu : pas de question"
        );
        assert_eq!(second.get("api/token").as_deref(), Some("s3cret-value"));
        let unlock = |refused| Ask::Unlock { refused };
        assert_eq!(*asked.lock().unwrap(), [unlock(false), unlock(true)]);
    }

    #[test]
    fn it_locks_after_a_while_and_does_not_insist() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, asked) = vault(dir.path(), &[Some("phrase"), None, None]);
        vault.set("a", "1").unwrap();
        vault.idle = Duration::ZERO;
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(vault.get("a"), None, "refermé, et l'utilisateur renonce");
        assert_eq!(vault.get("a"), None);
        assert_eq!(asked.lock().unwrap().len(), 2, "pas de seconde question");
        let error = vault.set("b", "2").unwrap_err();
        assert_eq!(error.code, "secret-vault-locked");
        assert_eq!(vault.delete("a").unwrap_err().code, "secret-vault-locked");
    }
}
