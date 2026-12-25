//! Plugins WebAssembly (plan 64) : choix d'un paquet, accord des permissions,
//! activation. L'UI ne nomme jamais un chemin : le paquet choisi attend ici.

use std::path::PathBuf;
use std::sync::Mutex;

use uf_app_macros::command;
use uf_core::CoreError;
use uf_core::plugins::{self, PluginChoice, PluginInfo, PluginOffer};

use crate::{App, blocking, open_tree};

/// Paquet présenté à l'utilisateur, pas encore installé.
#[derive(Default)]
pub(crate) struct PendingPlugin(Mutex<Option<PathBuf>>);

fn of_collection(app: &App, collection_id: &str) -> Result<Vec<String>, CoreError> {
    let (tree, _) = open_tree(app, collection_id, None)?;
    Ok(plugins::of_collection(tree.storage()))
}

/// Relit le dossier : la CLI a pu y passer.
fn list(app: &App, collection_id: &str) -> Result<Vec<PluginInfo>, CoreError> {
    Ok(plugins::reload().list(&of_collection(app, collection_id)?))
}

#[command]
pub(crate) async fn plugins_list(
    app: App,
    collection_id: String,
) -> Result<Vec<PluginInfo>, CoreError> {
    blocking(move || list(&app, &collection_id)).await
}

/// Fait choisir un paquet (ZIP ou `plugin.yaml`, ou un dossier) et dit ce qu'il
/// demande ; `None` si l'utilisateur annule.
#[command]
pub(crate) async fn plugin_pick(app: App, folder: bool) -> Result<Option<PluginOffer>, CoreError> {
    blocking(move || {
        let picked = if folder {
            app.host().pick_folder()
        } else {
            app.host().pick_file("plugin", &["zip", "yaml"])
        };
        let Some(path) = picked else {
            return Ok(None);
        };
        let offer = plugins::current().inspect(&path)?;
        *app.state::<PendingPlugin>().0.lock().expect("verrou") = Some(path);
        Ok(Some(offer))
    })
    .await
}

/// Installe le paquet présenté, avec les permissions que l'utilisateur a vues.
#[command]
pub(crate) async fn plugin_install(
    app: App,
    collection_id: String,
    granted: Vec<String>,
) -> Result<Vec<PluginInfo>, CoreError> {
    blocking(move || {
        let pending = app
            .state::<PendingPlugin>()
            .0
            .lock()
            .expect("verrou")
            .clone();
        let path = pending.ok_or_else(|| CoreError::new("plugin-nothing-pending"))?;
        plugins::current().install(&path, &granted)?;
        *app.state::<PendingPlugin>().0.lock().expect("verrou") = None;
        list(&app, &collection_id)
    })
    .await
}

/// Active ou non le plugin partout, ou dans cette collection seulement.
#[command]
pub(crate) async fn plugin_enable(
    app: App,
    collection_id: String,
    id: String,
    everywhere: bool,
    enabled: bool,
) -> Result<Vec<PluginInfo>, CoreError> {
    blocking(move || {
        if everywhere {
            plugins::current().set_enabled(&id, enabled)?;
        } else {
            let (tree, _) = open_tree(&app, &collection_id, None)?;
            plugins::set_in_collection(&tree, &id, enabled)?;
        }
        list(&app, &collection_id)
    })
    .await
}

#[command]
pub(crate) async fn plugin_uninstall(
    app: App,
    collection_id: String,
    id: String,
) -> Result<Vec<PluginInfo>, CoreError> {
    blocking(move || {
        plugins::current().uninstall(&id)?;
        list(&app, &collection_id)
    })
    .await
}

/// Formats d'export des plugins actifs dans cette collection.
#[command]
pub(crate) async fn plugin_exporters(
    app: App,
    collection_id: String,
) -> Result<Vec<PluginChoice>, CoreError> {
    blocking(move || {
        let collection = of_collection(&app, &collection_id)?;
        Ok(plugins::current().exporters(&collection))
    })
    .await
}
