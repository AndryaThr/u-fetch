//! Identifiants ULID : 26 caractères Crockford base32, triables par date.
//!
//! Portable (aucune horloge ni aléa ici) : l'appelant fournit l'instant et les
//! 80 bits aléatoires, `uf-core` le fait pour le desktop.

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// ULID à partir de millisecondes Unix (48 bits) et de 80 bits aléatoires.
pub fn ulid(millis: u64, random: u128) -> String {
    let value = (u128::from(millis & 0xFFFF_FFFF_FFFF) << 80) | (random & ((1 << 80) - 1));
    (0..26)
        .rev()
        .map(|i| ALPHABET[((value >> (i * 5)) & 31) as usize] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_time_then_randomness() {
        assert_eq!(ulid(0, 0), "00000000000000000000000000");
        assert_eq!(ulid(1, 0), "00000000010000000000000000");
        assert_eq!(ulid(0, 1), "00000000000000000000000001");
        let id = ulid(1_700_000_000_000, u128::MAX);
        assert_eq!(id.len(), 26);
        assert!(id.ends_with("ZZZZZZZZZZZZZZZZ"));
        assert!(ulid(2, 0) > ulid(1, u128::MAX));
    }
}
