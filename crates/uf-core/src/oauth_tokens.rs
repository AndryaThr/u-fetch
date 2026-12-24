//! Jetons OAuth 2 chiffrés dans la base locale (plan 28).
//!
//! La clé AES-256-GCM de 32 octets vit dans le trousseau du système
//! (`ufetch/oauth/aes-gcm`) ; la base ne contient que nonce + cryptogramme.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use uf_auth::oauth2::Tokens;
use uf_db::{LocalDb, OAuthTokenRow};
use uf_model::CoreError;

use crate::secrets::SecretStore;

/// Clé du trousseau qui protège les jetons OAuth de toutes les collections.
pub const MASTER_KEY: &str = "ufetch/oauth/aes-gcm";

fn crypto_error(message: impl ToString) -> CoreError {
    CoreError::new("oauth-token-crypto").arg("message", message.to_string())
}

fn master_key(secrets: &dyn SecretStore) -> Result<[u8; 32], CoreError> {
    if let Some(encoded) = secrets.get(MASTER_KEY) {
        let bytes = STANDARD.decode(encoded.as_bytes()).map_err(crypto_error)?;
        return bytes
            .try_into()
            .map_err(|_| CoreError::new("oauth-token-key"));
    }
    let key = uf_auth::random_bytes::<32>().map_err(crypto_error)?;
    secrets.set(MASTER_KEY, &STANDARD.encode(key))?;
    Ok(key)
}

fn encrypt(secrets: &dyn SecretStore, plaintext: &str) -> Result<Vec<u8>, CoreError> {
    let key = master_key(secrets)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(crypto_error)?;
    let nonce_bytes = uf_auth::random_bytes::<12>().map_err(crypto_error)?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_bytes())
        .map_err(crypto_error)?;
    let mut blob = nonce_bytes.to_vec();
    blob.extend_from_slice(&ciphertext);
    Ok(blob)
}

fn decrypt(secrets: &dyn SecretStore, blob: &[u8]) -> Result<String, CoreError> {
    if blob.len() < 12 {
        return Err(CoreError::new("oauth-token-crypto"));
    }
    let key = master_key(secrets)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(crypto_error)?;
    let (nonce, ciphertext) = blob.split_at(12);
    let plaintext = cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(crypto_error)?;
    String::from_utf8(plaintext).map_err(crypto_error)
}

fn row(
    collection_id: &str,
    auth_key: &str,
    tokens: Tokens,
    secrets: &dyn SecretStore,
) -> Result<OAuthTokenRow, CoreError> {
    Ok(OAuthTokenRow {
        collection_id: collection_id.to_owned(),
        auth_key: auth_key.to_owned(),
        access_token: encrypt(secrets, &tokens.access_token)?,
        refresh_token: tokens
            .refresh_token
            .as_deref()
            .map(|value| encrypt(secrets, value))
            .transpose()?,
        expires_at: tokens.expires_at.map(|value| value as i64),
        scope: tokens.scope,
    })
}

/// Chiffre puis enregistre (ou remplace) les jetons d'un emplacement `auth`.
pub fn save(
    db: &LocalDb,
    secrets: &dyn SecretStore,
    collection_id: &str,
    auth_key: &str,
    tokens: &Tokens,
) -> Result<(), CoreError> {
    let row = row(collection_id, auth_key, tokens.clone(), secrets)?;
    db.oauth_token_set(&row)
}

fn from_row(secrets: &dyn SecretStore, row: &OAuthTokenRow) -> Result<Tokens, CoreError> {
    Ok(Tokens {
        access_token: decrypt(secrets, &row.access_token)?,
        refresh_token: row
            .refresh_token
            .as_deref()
            .map(|blob| decrypt(secrets, blob))
            .transpose()?,
        token_type: "Bearer".into(),
        expires_at: row.expires_at.map(|value| value as u64),
        scope: row.scope.clone(),
    })
}

/// Relit et déchiffre les jetons, ou `None` s'ils n'ont jamais été enregistrés.
pub fn load(
    db: &LocalDb,
    secrets: &dyn SecretStore,
    collection_id: &str,
    auth_key: &str,
) -> Result<Option<Tokens>, CoreError> {
    match db.oauth_token_get(collection_id, auth_key)? {
        Some(row) => Ok(Some(from_row(secrets, &row)?)),
        None => Ok(None),
    }
}

/// Liste les emplacements ayant des jetons, sans exposer les secrets à l'UI.
pub fn list(
    db: &LocalDb,
    secrets: &dyn SecretStore,
    collection_id: &str,
) -> Result<Vec<(String, Tokens)>, CoreError> {
    db.oauth_tokens_list(collection_id)?
        .iter()
        .map(|row| Ok((row.auth_key.clone(), from_row(secrets, row)?)))
        .collect()
}

/// Jetons à masquer dans ce qui est montré. Un jeton qui ne se déchiffre plus ne sert
/// plus à rien, donc ne peut pas sortir : il est passé.
pub fn values(
    db: &LocalDb,
    secrets: &dyn SecretStore,
    collection_id: &str,
) -> Result<Vec<String>, CoreError> {
    let rows = db.oauth_tokens_list(collection_id)?;
    let tokens = rows.iter().filter_map(|row| from_row(secrets, row).ok());
    Ok(tokens
        .flat_map(|t| std::iter::once(t.access_token).chain(t.refresh_token))
        .collect())
}

pub fn delete(db: &LocalDb, collection_id: &str, auth_key: &str) -> Result<bool, CoreError> {
    db.oauth_token_delete(collection_id, auth_key)
}
