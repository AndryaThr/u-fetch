use uf_model::CoreError;
use uf_model::collection::ApiKeyIn;

use super::{AuthContext, AuthScheme, append_query, set_header};
use crate::http::ResolvedRequest;

/// Clé d'API dans un en-tête (`X-Api-Key`) ou la requête (`api_key`).
#[derive(Debug)]
pub struct ApiKeyScheme {
    pub key: String,
    pub value: String,
    pub place: ApiKeyIn,
}

impl AuthScheme for ApiKeyScheme {
    fn apply(&self, req: &mut ResolvedRequest, _ctx: &AuthContext) -> Result<(), CoreError> {
        match self.place {
            ApiKeyIn::Header => set_header(req, &self.key, self.value.clone()),
            ApiKeyIn::Query => append_query(req, &self.key, &self.value),
        }
        Ok(())
    }
}
