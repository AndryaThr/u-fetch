use uf_model::CoreError;

use super::{AuthContext, AuthScheme, set_header};
use crate::http::ResolvedRequest;

/// En-tête `Authorization: Basic <base64(utilisateur:mot de passe)>`.
#[derive(Debug)]
pub struct BasicScheme {
    pub username: String,
    pub password: String,
}

impl AuthScheme for BasicScheme {
    fn apply(&self, req: &mut ResolvedRequest, _ctx: &AuthContext) -> Result<(), CoreError> {
        let raw = format!("{}:{}", self.username, self.password);
        set_header(
            req,
            "Authorization",
            format!("Basic {}", base64(raw.as_bytes())),
        );
        Ok(())
    }
}

/// Base64 standard avec remplissage (RFC 4648).
pub fn base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let value = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(value & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn encodes_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"user:pass"), "dXNlcjpwYXNz");
    }
}
