use uf_model::CoreError;

use super::{AuthContext, AuthScheme, set_header};
use crate::http::ResolvedRequest;

/// En-tête `Authorization: <prefix> <token>` (`Bearer` par défaut).
#[derive(Debug)]
pub struct BearerScheme {
    pub token: String,
    pub prefix: Option<String>,
}

impl AuthScheme for BearerScheme {
    fn apply(&self, req: &mut ResolvedRequest, _ctx: &AuthContext) -> Result<(), CoreError> {
        let value = match self.prefix.as_deref() {
            Some("") => self.token.clone(),
            Some(prefix) => format!("{} {}", prefix.trim(), self.token),
            None => format!("Bearer {}", self.token),
        };
        set_header(req, "Authorization", value);
        Ok(())
    }
}
