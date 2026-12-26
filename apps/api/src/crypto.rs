//! Hasard, empreintes, mot de passe et second facteur.

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use data_encoding::{BASE32_NOPAD, HEXLOWER};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Durée d'un code du second facteur.
pub const TOTP_STEP: i64 = 30;

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("le système fournit du hasard");
    bytes
}

/// Jeton de 256 bits, en hexadécimal.
pub fn token() -> String {
    HEXLOWER.encode(&random::<32>())
}

pub fn sha256(text: &str) -> String {
    HEXLOWER.encode(&Sha256::digest(text.as_bytes()))
}

pub fn same(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

fn mac(secret: &str, purpose: &str, text: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("toute longueur");
    mac.update(purpose.as_bytes());
    mac.update(b":");
    mac.update(text.as_bytes());
    mac
}

pub fn sign(secret: &str, purpose: &str, text: &str) -> String {
    HEXLOWER.encode(&mac(secret, purpose, text).finalize().into_bytes())
}

pub fn hash_password(password: &str) -> String {
    let salt = SaltString::encode_b64(&random::<16>()).expect("16 octets");
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .expect("réglages par défaut")
        .to_string()
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

/// Clé du second facteur, dérivée du secret du serveur : la base, donc sa
/// sauvegarde, n'en garde que le sel.
pub fn totp_key(secret: &str, salt: &str) -> Vec<u8> {
    mac(secret, "totp", salt).finalize().into_bytes()[..20].to_vec()
}

pub fn base32(key: &[u8]) -> String {
    BASE32_NOPAD.encode(key)
}

/// Code à six chiffres de la période `step` (RFC 6238).
pub fn totp(key: &[u8], step: i64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("toute longueur");
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[19] & 15);
    let mut word = [0; 4];
    word.copy_from_slice(&digest[offset..offset + 4]);
    let value = (u32::from_be_bytes(word) & 0x7fff_ffff) % 1_000_000;
    format!("{value:06}")
}

/// Période du code s'il est bon et plus récent que le dernier employé : un code
/// lu par-dessus l'épaule ne sert pas une seconde fois.
pub fn totp_step(key: &[u8], code: &str, now: i64, last: i64) -> Option<i64> {
    let current = now / TOTP_STEP;
    (current - 1..=current + 1).find(|step| *step > last && same(&totp(key, *step), code))
}

/// Code de secours, `xxxxx-xxxxx`.
pub fn recovery_code() -> String {
    let text = base32(&random::<7>()).to_lowercase();
    format!("{}-{}", &text[..5], &text[5..10])
}

/// Numéro de suivi d'un feedback, sans lettre qui se confond avec un chiffre.
pub fn ticket() -> String {
    let text = base32(&random::<5>());
    format!("UF-{}-{}", &text[..4], &text[4..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totp_follows_the_rfc() {
        // RFC 6238, annexe B, tronquée à six chiffres.
        let key = b"12345678901234567890";
        assert_eq!(totp(key, 59 / 30), "287082");
        assert_eq!(totp(key, 1_111_111_109 / 30), "081804");
        assert_eq!(totp(key, 20_000_000_000 / 30), "353130");
    }

    #[test]
    fn a_code_serves_once() {
        let key = totp_key("secret", "sel");
        let now = 1_000_000;
        let code = totp(&key, now / 30);
        let step = totp_step(&key, &code, now, 0).unwrap();
        assert_eq!(totp_step(&key, &code, now, step), None);
        assert_eq!(totp_step(&key, &code, now + 120, 0), None);
    }

    #[test]
    fn passwords_are_hashed_with_argon2id() {
        let hash = hash_password("un mot de passe long");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("un mot de passe long", &hash));
        assert!(!verify_password("un autre", &hash));
    }

    #[test]
    fn tickets_and_recovery_codes_have_their_shape() {
        assert_eq!(ticket().len(), 12);
        assert_eq!(recovery_code().len(), 11);
    }
}
