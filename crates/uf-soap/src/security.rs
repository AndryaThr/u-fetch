//! WS-Security de base (UsernameToken, Timestamp) et WS-Addressing.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sha1::{Digest, Sha1};

use crate::envelope::{ENV11, ENV12};
use crate::wsdl::Version;
use crate::xml::escape;

const WSSE: &str =
    "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd";
const WSU: &str =
    "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd";
const PROFILE: &str =
    "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-username-token-profile-1.0";
const BASE64: &str = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-soap-message-security-1.0#Base64Binary";
const WSA: &str = "http://www.w3.org/2005/08/addressing";

/// Valeurs déjà résolues ; l'heure et l'aléa viennent de l'appelant.
#[derive(Debug, Clone, Copy)]
pub struct UsernameToken<'a> {
    pub username: &'a str,
    pub password: &'a str,
    pub digest: bool,
    pub nonce: &'a [u8],
    /// Instants RFC 3339 en UTC.
    pub created: &'a str,
    /// Fin de validité : ajoute un `Timestamp`.
    pub expires: Option<&'a str>,
}

/// `Base64(SHA-1(nonce + created + mot de passe))`.
pub fn password_digest(nonce: &[u8], created: &str, password: &str) -> String {
    let mut hash = Sha1::new();
    hash.update(nonce);
    hash.update(created.as_bytes());
    hash.update(password.as_bytes());
    STANDARD.encode(hash.finalize())
}

/// Bloc `wsse:Security` à placer dans le Header.
pub fn security(version: Version, token: &UsernameToken<'_>) -> String {
    security_block(
        version,
        token.expires.map(|expires| (token.created, expires)),
        Some(token),
        "",
    )
}

/// Bloc `wsse:Security` : `Timestamp` facultatif, `UsernameToken` facultatif
/// et blocs supplémentaires (assertion SAML 2.0, par exemple). Le Timestamp
/// porte toujours `wsu:Id="TS-1"` pour être référencé par une signature.
pub fn security_block(
    version: Version,
    timestamp: Option<(&str, &str)>,
    token: Option<&UsernameToken<'_>>,
    extra: &str,
) -> String {
    let envelope = match version {
        Version::V11 => ENV11,
        Version::V12 => ENV12,
    };
    let timestamp = timestamp.map_or_else(String::new, |(created, expires)| {
        format!(
            "<wsu:Timestamp wsu:Id=\"TS-1\"><wsu:Created>{}</wsu:Created><wsu:Expires>{}</wsu:Expires></wsu:Timestamp>",
            escape(created),
            escape(expires)
        )
    });
    let username = token.map_or_else(String::new, username_token);
    format!(
        "<wsse:Security xmlns:wsse=\"{WSSE}\" xmlns:wsu=\"{WSU}\" xmlns:env=\"{envelope}\" env:mustUnderstand=\"1\">{timestamp}{username}{extra}</wsse:Security>"
    )
}

fn username_token(token: &UsernameToken<'_>) -> String {
    let created = escape(token.created);
    let password = if token.digest {
        format!(
            "<wsse:Password Type=\"{PROFILE}#PasswordDigest\">{}</wsse:Password><wsse:Nonce EncodingType=\"{BASE64}\">{}</wsse:Nonce><wsu:Created>{created}</wsu:Created>",
            password_digest(token.nonce, token.created, token.password),
            STANDARD.encode(token.nonce)
        )
    } else {
        format!(
            "<wsse:Password Type=\"{PROFILE}#PasswordText\">{}</wsse:Password>",
            escape(token.password)
        )
    };
    format!(
        "<wsse:UsernameToken wsu:Id=\"UsernameToken-1\"><wsse:Username>{}</wsse:Username>{password}</wsse:UsernameToken>",
        escape(token.username)
    )
}

/// Champs WS-Addressing ; un champ vide n'est pas écrit.
#[derive(Debug, Clone, Copy, Default)]
pub struct Addressing<'a> {
    pub action: Option<&'a str>,
    pub to: Option<&'a str>,
    pub message_id: Option<&'a str>,
    pub reply_to: Option<&'a str>,
}

/// Blocs `wsa:*` à placer dans le Header.
pub fn addressing(fields: &Addressing<'_>) -> String {
    let block = |name: &str, value: Option<&str>| {
        value
            .filter(|v| !v.is_empty())
            .map_or_else(String::new, |v| {
                format!("<wsa:{name} xmlns:wsa=\"{WSA}\">{}</wsa:{name}>", escape(v))
            })
    };
    let reply = fields
        .reply_to
        .filter(|v| !v.is_empty())
        .map_or_else(String::new, |v| {
            format!(
                "<wsa:ReplyTo xmlns:wsa=\"{WSA}\"><wsa:Address>{}</wsa:Address></wsa:ReplyTo>",
                escape(v)
            )
        });
    [
        block("Action", fields.action),
        block("To", fields.to),
        block("MessageID", fields.message_id),
        reply,
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    #[test]
    fn digest_covers_nonce_created_and_password() {
        // Calculé à part avec Python : base64(sha1(nonce + created + password)).
        assert_eq!(
            password_digest(b"0123456789abcdef", "2026-01-15T09:30:00Z", "s3cret"),
            "TLJYbyu2k5SHncWfSxHGVYuX8Zg="
        );
    }

    #[test]
    fn blocks_are_well_formed_and_escaped() {
        let token = UsernameToken {
            username: "a&b",
            password: "<p>",
            digest: false,
            nonce: b"",
            created: "2026-01-15T09:30:00Z",
            expires: Some("2026-01-15T09:35:00Z"),
        };
        let block = xml::parse(&security(Version::V12, &token)).unwrap();
        let user = block.child(WSSE, "UsernameToken").unwrap();
        assert_eq!(user.child(WSSE, "Username").unwrap().text(), "a&b");
        assert_eq!(user.child(WSSE, "Password").unwrap().text(), "<p>");
        assert!(block.child(WSU, "Timestamp").is_some());
        assert_eq!(block.attr_ns(ENV12, "mustUnderstand"), Some("1"));
        let fields = Addressing {
            action: Some("urn:a"),
            reply_to: Some("http://r"),
            ..Addressing::default()
        };
        let all = xml::parse(&format!("<h>{}</h>", addressing(&fields))).unwrap();
        assert_eq!(all.elements().count(), 2);
    }
}
