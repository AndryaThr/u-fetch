//! Plugin d'exemple `auth` : signe la méthode, l'URL et le body avec la clé de la
//! requête (`config.key`), ou à défaut avec `UFETCH_EXAMPLE_KEY`.
//!
//! La somme FNV-1a tient lieu de signature : elle ne protège rien. Un vrai plugin
//! utilise un HMAC.

use uf_plugin_sdk::auth::{AuthContext, AuthRequest, Guest, Header, PluginError};

struct ExampleAuth;

fn fnv(parts: &[&[u8]]) -> u64 {
    parts
        .concat()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

impl Guest for ExampleAuth {
    fn apply(mut request: AuthRequest, context: AuthContext) -> Result<AuthRequest, PluginError> {
        let config: serde_json::Value = serde_json::from_str(&context.config)
            .map_err(|e| PluginError::InvalidInput(e.to_string()))?;
        let key = match config.get("key").and_then(|key| key.as_str()) {
            Some(key) => key.to_owned(),
            None => std::env::var("UFETCH_EXAMPLE_KEY")
                .map_err(|_| PluginError::InvalidInput("config.key is missing".to_owned()))?,
        };
        let signature = fnv(&[
            key.as_bytes(),
            request.method.as_bytes(),
            request.url.as_bytes(),
            request.body.as_deref().unwrap_or_default(),
        ]);
        request
            .headers
            .retain(|header| !header.name.eq_ignore_ascii_case("x-signature"));
        request.headers.push(Header {
            name: "X-Signature".to_owned(),
            value: format!("{signature:016x}"),
        });
        Ok(request)
    }
}

uf_plugin_sdk::export_auth!(ExampleAuth);
