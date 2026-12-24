use uf_plugin_sdk::auth::{AuthContext, AuthRequest, Guest, Header, PluginError};

struct Plugin;

impl Guest for Plugin {
    /// `context.config` : les réglages de l'utilisateur, un objet JSON.
    fn apply(mut request: AuthRequest, context: AuthContext) -> Result<AuthRequest, PluginError> {
        if context.config.is_empty() {
            return Err(PluginError::InvalidInput("missing settings".to_owned()));
        }
        request.headers.push(Header {
            name: "X-Plugin".to_owned(),
            value: "à remplacer".to_owned(),
        });
        Ok(request)
    }
}

uf_plugin_sdk::export_auth!(Plugin);
