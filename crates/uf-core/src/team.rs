//! Secrets d'équipe `age` (plan 15, lot P2).
//!
//! Clé privée X25519 dans le trousseau de l'utilisateur ; fichiers
//! `environments/{env}.secrets.age` chiffrés pour les destinataires du
//! manifeste. Le clair n'est jamais écrit sur disque.
#![allow(deprecated)]

use std::collections::BTreeMap;
use std::io::{Read, Write};

use age::secrecy::ExposeSecret;
use age::x25519;
use age::{Decryptor, Encryptor};
use serde::Serialize;
use uf_model::CoreError;
use uf_model::collection::{Manifest, Recipient};
use uf_model::node::{Map, Node};
use uf_store::collection::{read_file, save};
use uf_store::file::{Item, ItemFile};
use uf_store::storage::Storage;
use uf_store::yaml::{self, Document};

use crate::secrets::SecretStore;

/// Clé de trousseau de l'identité `age` de l'utilisateur.
pub const IDENTITY_KEY: &str = "ufetch/identity/x25519";

/// Identité `AGE-SECRET-KEY-1…` fournie par l'environnement, prioritaire sur le
/// trousseau (même rôle que `UFETCH_VAR_*`, pour les scripts et la CI).
pub const IDENTITY_ENV: &str = "UFETCH_AGE_IDENTITY";

fn failure(code: &str, message: impl std::fmt::Display) -> CoreError {
    CoreError::new(code).arg("message", message.to_string())
}

fn identity_of(secret: &str) -> Result<x25519::Identity, CoreError> {
    secret
        .parse::<x25519::Identity>()
        .map_err(|error: &str| failure("secret-identity-invalid", error))
}

/// Identité de l'utilisateur, générée une seule fois puis conservée au trousseau.
pub fn identity_secret(secrets: &dyn SecretStore) -> Result<String, CoreError> {
    if let Some(existing) = secrets.get(IDENTITY_KEY) {
        return Ok(existing);
    }
    #[allow(deprecated)]
    let identity = x25519::Identity::generate();
    let text = identity.to_string().expose_secret().to_owned();
    secrets.set(IDENTITY_KEY, &text)?;
    Ok(text)
}

/// Clé publique `age1…` de l'utilisateur (à communiquer aux collègues).
pub fn public_key(secrets: &dyn SecretStore) -> Result<String, CoreError> {
    let secret = identity_secret(secrets)?;
    Ok(identity_of(&secret)?.to_public().to_string())
}

/// Chiffre `plaintext` pour tous les destinataires (clés publiques `age1…`).
pub fn encrypt(recipient_keys: &[String], plaintext: &[u8]) -> Result<Vec<u8>, CoreError> {
    if recipient_keys.is_empty() {
        return Err(CoreError::new("secret-team-no-recipient"));
    }
    let recipients = recipient_keys
        .iter()
        .map(|key| {
            key.trim()
                .parse::<x25519::Recipient>()
                .map_err(|_| CoreError::new("secret-recipient-invalid").arg("key", key.as_str()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let encryptor = Encryptor::with_recipients(recipients.iter().map(|r| r as &dyn age::Recipient))
        .map_err(|error| failure("secret-team-encrypt", error))?;
    let mut encrypted = Vec::new();
    let mut writer = encryptor
        .wrap_output(&mut encrypted)
        .map_err(|error| failure("secret-team-encrypt", error))?;
    writer
        .write_all(plaintext)
        .map_err(|error| failure("secret-team-encrypt", error))?;
    writer
        .finish()
        .map_err(|error| failure("secret-team-encrypt", error))?;
    Ok(encrypted)
}

/// Déchiffre avec l'identité de l'utilisateur ; erreur si la clé n'est pas destinataire.
pub fn decrypt(identity_secret: &str, ciphertext: &[u8]) -> Result<Vec<u8>, CoreError> {
    let identity = identity_of(identity_secret)?;
    let decryptor =
        Decryptor::new(ciphertext).map_err(|error| failure("secret-team-decrypt", error))?;
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|error| failure("secret-team-decrypt", error))?;
    let mut plaintext = Vec::new();
    reader
        .read_to_end(&mut plaintext)
        .map_err(|error| failure("secret-team-decrypt", error))?;
    Ok(plaintext)
}

/// Chemin du fichier chiffré d'un environnement : `environments/dev.yaml` →
/// `environments/dev.secrets.age`.
pub fn team_secret_path(environment_path: &str) -> String {
    match environment_path.strip_suffix(".yaml") {
        Some(stem) => format!("{stem}.secrets.age"),
        None => format!("{environment_path}.secrets.age"),
    }
}

/// Encode une table de secrets en YAML clair (ordre par nom).
pub fn encode_map(values: &BTreeMap<String, String>) -> String {
    let node = Node::Map(Map(values
        .iter()
        .map(|(name, value)| (name.clone(), Node::string(value.clone())))
        .collect()));
    yaml::emit(&Document {
        header: String::new(),
        root: node,
    })
}

/// Décode le YAML clair `{ <variable>: <valeur> }`.
pub fn decode_map(plaintext: &[u8]) -> Result<BTreeMap<String, String>, CoreError> {
    let text = std::str::from_utf8(plaintext)
        .map_err(|_| CoreError::new("secret-team-invalid").arg("message", "UTF-8"))?;
    let document = yaml::parse(text)?;
    let Node::Map(map) = document.root else {
        return Err(CoreError::new("secret-team-invalid").arg("message", "mapping"));
    };
    let mut out = BTreeMap::new();
    for (name, node) in map.0 {
        let Node::Scalar(scalar) = node else {
            return Err(CoreError::new("secret-team-invalid").arg("message", name.as_str()));
        };
        out.insert(name, scalar.text);
    }
    Ok(out)
}

fn manifest_file(storage: &dyn Storage) -> Result<ItemFile, CoreError> {
    let file = read_file(storage, "ufetch.yaml")?;
    if !matches!(file.item, Item::Manifest(_)) {
        return Err(CoreError::new("item-unknown").arg("path", "ufetch.yaml"));
    }
    Ok(file)
}

/// Manifeste de la collection.
pub fn manifest(storage: &dyn Storage) -> Result<Manifest, CoreError> {
    match manifest_file(storage)?.item {
        Item::Manifest(manifest) => Ok(manifest),
        _ => unreachable!(),
    }
}

/// Clés publiques des destinataires du manifeste.
pub fn recipient_keys(manifest: &Manifest) -> Vec<String> {
    manifest
        .recipients
        .iter()
        .map(|recipient| recipient.public_key.clone())
        .collect()
}

/// Lit et déchiffre les secrets d'équipe d'un environnement ; `None` si absent.
pub fn read_team_map(
    storage: &dyn Storage,
    environment_path: &str,
    secrets: &dyn SecretStore,
) -> Result<Option<BTreeMap<String, String>>, CoreError> {
    let path = team_secret_path(environment_path);
    if !storage.exists(&path) {
        return Ok(None);
    }
    let ciphertext = storage.read(&path).map_err(|error| {
        CoreError::new("io")
            .arg("path", path.as_str())
            .arg("message", error.to_string())
    })?;
    let identity = identity_secret(secrets)?;
    let plaintext = decrypt(&identity, &ciphertext)?;
    Ok(Some(decode_map(&plaintext)?))
}

fn write_team_map(
    storage: &dyn Storage,
    environment_path: &str,
    values: &BTreeMap<String, String>,
    recipient_keys: &[String],
) -> Result<(), CoreError> {
    let path = team_secret_path(environment_path);
    let ciphertext = encrypt(recipient_keys, encode_map(values).as_bytes())?;
    storage.write(&path, &ciphertext).map_err(|error| {
        CoreError::new("io")
            .arg("path", path.as_str())
            .arg("message", error.to_string())
    })
}

/// Retire le fichier chiffré d'un environnement s'il existe.
fn remove_team_file(storage: &dyn Storage, environment_path: &str) -> Result<(), CoreError> {
    let path = team_secret_path(environment_path);
    if storage.exists(&path) {
        storage.remove(&path).map_err(|error| {
            CoreError::new("io")
                .arg("path", path.as_str())
                .arg("message", error.to_string())
        })?;
    }
    Ok(())
}

/// Remplace toute la table des secrets d'équipe d'un environnement (édition).
/// Une table vide retire le fichier chiffré.
pub fn replace_team_map(
    storage: &dyn Storage,
    environment_path: &str,
    values: &BTreeMap<String, String>,
) -> Result<(), CoreError> {
    let manifest = manifest(storage)?;
    if values.is_empty() {
        return remove_team_file(storage, environment_path);
    }
    let keys = recipient_keys(&manifest);
    write_team_map(storage, environment_path, values, &keys)
}

/// Chiffre (ou remplace) les secrets d'équipe d'un environnement.
pub fn set_team_secret(
    storage: &dyn Storage,
    secrets: &dyn SecretStore,
    environment_path: &str,
    name: &str,
    value: Option<&str>,
) -> Result<(), CoreError> {
    let mut values = read_team_map(storage, environment_path, secrets)?.unwrap_or_default();
    match value {
        Some(value) => {
            values.insert(name.to_owned(), value.to_owned());
        }
        None => {
            values.remove(name);
        }
    }
    replace_team_map(storage, environment_path, &values)
}

/// Re-chiffre tous les `.secrets.age` pour les nouveaux destinataires.
///
/// Tout est déchiffré et re-chiffré en mémoire avant la première écriture : un
/// fichier illisible par l'identité locale n'en modifie donc aucun.
pub fn reencrypt_all(
    storage: &dyn Storage,
    secrets: &dyn SecretStore,
    recipient_keys: &[String],
) -> Result<usize, CoreError> {
    if recipient_keys.is_empty() {
        return Err(CoreError::new("secret-team-no-recipient"));
    }
    let identity = identity_secret(secrets)?;
    let mut paths = storage.list("environments").unwrap_or_default();
    paths.retain(|path| path.ends_with(".secrets.age"));
    let mut rewritten = Vec::with_capacity(paths.len());
    for path in paths {
        let ciphertext = storage.read(&path).map_err(|error| {
            CoreError::new("io")
                .arg("path", path.as_str())
                .arg("message", error.to_string())
        })?;
        let plaintext = decrypt(&identity, &ciphertext)?;
        let ciphertext = encrypt(recipient_keys, &plaintext)?;
        rewritten.push((path, ciphertext));
    }
    let count = rewritten.len();
    for (path, ciphertext) in rewritten {
        storage.write(&path, &ciphertext).map_err(|error| {
            CoreError::new("io")
                .arg("path", path.as_str())
                .arg("message", error.to_string())
        })?;
    }
    Ok(count)
}

/// Destinataire affiché dans l'UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RecipientView {
    pub name: String,
    pub public_key: String,
}

/// État des secrets d'équipe : identité publique, destinataires, fichiers chiffrés.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TeamState {
    pub public_key: String,
    pub recipients: Vec<RecipientView>,
    pub files: Vec<String>,
}

/// Résumé affichable des secrets d'équipe (génère l'identité si nécessaire).
pub fn state(storage: &dyn Storage, secrets: &dyn SecretStore) -> Result<TeamState, CoreError> {
    let manifest = manifest(storage)?;
    let public_key = public_key(secrets)?;
    let recipients = manifest
        .recipients
        .iter()
        .map(|recipient| RecipientView {
            name: recipient.name.clone(),
            public_key: recipient.public_key.clone(),
        })
        .collect();
    let mut files: Vec<String> = storage
        .list("environments")
        .unwrap_or_default()
        .into_iter()
        .filter(|path| path.ends_with(".secrets.age"))
        .collect();
    files.sort();
    Ok(TeamState {
        public_key,
        recipients,
        files,
    })
}

/// Ajoute un destinataire au manifeste puis re-chiffre tous les fichiers d'équipe.
pub fn add_recipient(
    storage: &dyn Storage,
    secrets: &dyn SecretStore,
    name: &str,
    public_key: &str,
) -> Result<(), CoreError> {
    let file = manifest_file(storage)?;
    if let Some(error) = file.read_only.clone() {
        return Err(error);
    }
    let Item::Manifest(mut manifest) = file.item else {
        unreachable!();
    };
    let public_key = public_key.trim();
    if manifest
        .recipients
        .iter()
        .any(|recipient| recipient.public_key == public_key)
    {
        return Ok(());
    }
    // Valide la clé avant de toucher aux fichiers.
    public_key
        .parse::<x25519::Recipient>()
        .map_err(|_| CoreError::new("secret-recipient-invalid").arg("key", public_key))?;
    let mut keys = recipient_keys(&manifest);
    keys.push(public_key.to_owned());
    reencrypt_all(storage, secrets, &keys)?;
    manifest.recipients.push(Recipient {
        name: name.trim().to_owned(),
        public_key: public_key.to_owned(),
        extra: Map::new(),
    });
    save(
        storage,
        "ufetch.yaml",
        &ItemFile {
            header: file.header,
            item: Item::Manifest(manifest),
            read_only: None,
        },
    )?;
    Ok(())
}

/// Retire un destinataire (par nom ou clé publique), puis re-chiffre.
pub fn remove_recipient(
    storage: &dyn Storage,
    secrets: &dyn SecretStore,
    name_or_key: &str,
) -> Result<(), CoreError> {
    let file = manifest_file(storage)?;
    if let Some(error) = file.read_only.clone() {
        return Err(error);
    }
    let Item::Manifest(mut manifest) = file.item else {
        unreachable!();
    };
    manifest
        .recipients
        .retain(|recipient| recipient.name != name_or_key && recipient.public_key != name_or_key);
    let keys = recipient_keys(&manifest);
    reencrypt_all(storage, secrets, &keys)?;
    save(
        storage,
        "ufetch.yaml",
        &ItemFile {
            header: file.header,
            item: Item::Manifest(manifest),
            read_only: None,
        },
    )?;
    Ok(())
}
