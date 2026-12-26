//! Compte d'administration : créé et changé par une commande sur le serveur.

use rusqlite::Connection;

use crate::crypto;
use crate::error::ApiResult;

pub const PASSWORD_MIN: usize = 14;
const RECOVERY: usize = 8;

/// Ce qui s'affiche une seule fois, à la création.
#[derive(Clone)]
pub struct SecondFactor {
    pub uri: String,
    pub key: String,
    pub recovery: Vec<String>,
}

impl std::fmt::Debug for SecondFactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecondFactor").finish_non_exhaustive()
    }
}

pub fn check(email: &str, password: &str) -> Result<(), String> {
    if !email.contains('@') || email.contains(char::is_whitespace) {
        return Err("e-mail invalide".into());
    }
    if password.chars().count() < PASSWORD_MIN {
        return Err(format!("mot de passe : {PASSWORD_MIN} caractères au moins"));
    }
    Ok(())
}

/// Remplace le compte, ferme toutes les sessions et annule les codes de secours.
pub fn set(
    conn: &Connection,
    secret: &str,
    email: &str,
    password: &str,
    second_factor: bool,
) -> ApiResult<Option<SecondFactor>> {
    let salt = second_factor.then(crypto::token);
    let hash = crypto::hash_password(password);
    conn.execute("DELETE FROM sessions", [])?;
    conn.execute("DELETE FROM recovery", [])?;
    conn.execute("DELETE FROM admin", [])?;
    conn.execute(
        "INSERT INTO admin (id, email, password_hash, totp_salt) VALUES (1, ?1, ?2, ?3)",
        (email, hash, &salt),
    )?;
    let Some(salt) = salt else {
        return Ok(None);
    };
    let recovery: Vec<String> = (0..RECOVERY).map(|_| crypto::recovery_code()).collect();
    for code in &recovery {
        conn.execute(
            "INSERT INTO recovery (code_hash) VALUES (?1)",
            [crypto::sha256(code)],
        )?;
    }
    let key = crypto::base32(&crypto::totp_key(secret, &salt));
    Ok(Some(SecondFactor {
        uri: format!("otpauth://totp/u-fetch?secret={key}&issuer=u-fetch"),
        key,
        recovery,
    }))
}
