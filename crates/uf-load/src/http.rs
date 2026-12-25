//! Campagne HTTP : scénario, et utilisateurs virtuels de `http/native.rs`.

#[cfg(not(target_os = "wasi"))]
mod native;

use std::sync::Arc;

use uf_exec::{ResolvedRequest, ResponseMeta};
use uf_model::CoreError;

use crate::campaign::Campaign;
use crate::report::{LoadBatch, LoadReport};

/// Examen d'une réponse complète : `Some(échec)` si un test ne passe pas.
pub type Check<'a> = Box<dyn FnOnce(&ResponseMeta, &[u8]) -> Option<String> + 'a>;

/// Une requête prête à partir.
pub struct Shot<'a> {
    /// Le même `Arc` d'un envoi à l'autre évite de régler la poignée à nouveau.
    pub request: Arc<ResolvedRequest>,
    /// Tests de la réponse ; sans eux, un statut 400 ou plus est un échec.
    pub check: Option<Check<'a>>,
}

impl std::fmt::Debug for Shot<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shot")
            .field("request", &self.request)
            .field("checked", &self.check.is_some())
            .finish()
    }
}

/// Requêtes d'un passage du scénario, appelées depuis les threads d'envoi.
pub trait Scenario: Sync {
    /// Requête `step` du passage `iteration` (compté depuis 0) de l'utilisateur
    /// virtuel `vu` ; `None` : un script demande de ne pas l'envoyer.
    fn shot(&self, step: usize, vu: u32, iteration: u64) -> Result<Option<Shot<'_>>, CoreError>;
}

/// Requêtes fixes, envoyées telles quelles.
impl Scenario for Vec<Arc<ResolvedRequest>> {
    fn shot(&self, step: usize, _vu: u32, _iteration: u64) -> Result<Option<Shot<'_>>, CoreError> {
        Ok(self.get(step).map(|request| Shot {
            request: request.clone(),
            check: None,
        }))
    }
}

/// Mène une campagne HTTP.
pub fn run(
    campaign: &Campaign<'_>,
    scenario: &dyn Scenario,
    on_batch: &mut dyn FnMut(&LoadBatch),
) -> Result<LoadReport, CoreError> {
    #[cfg(not(target_os = "wasi"))]
    {
        let threads = campaign.plan.threads();
        campaign.run(
            threads,
            |index, worker| native::fly(index, threads, campaign, scenario, worker),
            on_batch,
        )
    }
    // Un navigateur limite les connexions : il mesurerait les siennes.
    #[cfg(target_os = "wasi")]
    {
        let _ = (campaign, scenario, on_batch);
        Err(CoreError::new("browser-unsupported").arg("feature", "load"))
    }
}
