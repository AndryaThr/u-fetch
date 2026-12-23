//! Matrice d'environnements (plan 39) : la même requête préparée pour chaque
//! environnement, puis confiée en même temps au moteur HTTP (multi curl).

use uf_model::CoreError;
use uf_store::file::Item;

use crate::runner::{Pipeline, Prepared, SendContext};

/// Prépare la requête `path` pour chaque environnement de `environments` (identifiant
/// ou nom), dans l'ordre demandé. Les envois sont ensuite remis au moteur sans
/// attente, si bien que libcurl les exécute réellement en parallèle.
///
/// Une erreur (environnement inconnu, secret manquant, script qui saute la requête)
/// annule toute la matrice : rien ne part tant que les préparatifs ne sont pas tous bons.
pub fn prepare_all(
    pipeline: &Pipeline<'_>,
    path: &str,
    item: &Item,
    environments: &[String],
) -> Result<Vec<Prepared>, CoreError> {
    if environments.is_empty() {
        return Err(CoreError::new("matrix-no-environment"));
    }
    let mut prepared = Vec::with_capacity(environments.len());
    for environment in environments {
        let context = SendContext {
            environment: Some(environment.clone()),
            ..SendContext::default()
        };
        let mut report = |_report| {};
        let request = pipeline.prepare(path, item, &context, &mut report)?;
        if request.skip {
            return Err(CoreError::new("script-skipped"));
        }
        prepared.push(request);
    }
    Ok(prepared)
}
