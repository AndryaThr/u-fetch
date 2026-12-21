use uf_model::CoreError;

use super::{AuthContext, AuthScheme, CurlAuthKind, DigestAuth};
use crate::http::ResolvedRequest;

/// Digest : libcurl négocie le challenge (`CURLOPT_HTTPAUTH` digest).
#[derive(Debug)]
pub struct DigestScheme {
    pub username: String,
    pub password: String,
}

impl AuthScheme for DigestScheme {
    fn apply(&self, req: &mut ResolvedRequest, _ctx: &AuthContext) -> Result<(), CoreError> {
        req.digest = Some(DigestAuth {
            username: self.username.clone(),
            password: self.password.clone(),
            kind: CurlAuthKind::Digest,
        });
        Ok(())
    }
}
