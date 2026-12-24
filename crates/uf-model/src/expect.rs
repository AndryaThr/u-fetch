//! Validation d'une réponse sans script (plan 27) : le champ `expect` d'une requête.

use crate::record;
use crate::record::Named;

record! {
    /// Attentes vérifiées après la réponse, sans script (plan 27).
    ///
    /// ```yaml
    /// expect:
    ///   status: [200, 201]
    ///   headers: { Content-Type: application/json }
    ///   maxTimeMs: 500
    /// ```
    pub struct Expect {
        #[schemars(default)]
        list status: Vec<u16> = "status",
        #[schemars(default)]
        def(Named::default()) headers: Named<String> = "headers",
        opt max_time_ms: Option<f64> = "maxTimeMs",
        /// Schéma JSON auquel la réponse doit se conformer (plan 54).
        opt schema: Option<crate::protocol::Any> = "schema",
    }
}

impl Expect {
    /// Vrai si aucune attente n'est déclarée.
    pub fn is_empty(&self) -> bool {
        self.status.is_empty()
            && self.headers.0.is_empty()
            && self.max_time_ms.is_none()
            && self.schema.is_none()
    }
}
