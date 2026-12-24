//! Plugins WebAssembly (plan 64) : choix d'un paquet, accord des permissions,
//! activation. L'UI ne nomme jamais un chemin : le paquet choisi attend ici.

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::Manager as _;
use tauri_plugin_dialog::DialogExt as _;
use uf_core::CoreError;
use uf_core::plugins::{self, PluginChoice, PluginInfo, PluginOffer};

use crate::{blocking, open_tree};

/// Paquet présenté à l'utilisateur, pas encore installé.
#[derive(Default)]
pub(crate) struct PendingPlugin(Mutex<Option<PathBuf>>);

fn of_collection(app: &tauri::AppHandle, collection_id: &str) -> Result<Vec<String>, CoreError> {
    let (tree, _) = open_tree(app, collection_id, None)?;
    Ok(plugins::of_collection(tree.storage()))
}

/// Relit le dossier : la CLI a pu y passer.
fn list(app: &tauri::AppHandle, collection_id: &str) -> Result<Vec<PluginInfo>, CoreError> {
    Ok(plugins::reload().list(&of_collection(app, collection_id)?))
}

#[tauri::command]
pub(crate) async fn plugins_list(
    app: tauri::AppHandle,
    collection_id: String,
) -> Result<Vec<PluginInfo>, CoreError> {
    blocking(move || list(&app, &collection_id)).await
}

/// Fait choisir un paquet (ZIP ou `plugin.yaml`, ou un dossier) et dit ce qu'il
/// demande ; `None` si l'utilisateur annule.
#[tauri::command]
pub(crate) async fn plugin_pick(
    app: tauri::AppHandle,
    folder: bool,
) -> Result<Option<PluginOffer>, CoreError> {
    blocking(move || {
        let dialog = app.dialog().file();
        let picked = if folder {
            dialog.blocking_pick_folder()
        } else {
            dialog
                .add_filter("plugin", &["zip", "yaml"])
                .blocking_pick_file()
        };
        let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
            return Ok(None);
        };
        let offer = plugins::current().inspect(&path)?;
        *app.state::<PendingPlugin>().0.lock().expect("verrou") = Some(path);
        Ok(Some(offer))
    })
    .await
}

/// Installe le paquet présenté, avec les permissions que l'utilisateur a vues.
#[tauri::command]
pub(crate) async fn plugin_install(
    app: tauri::AppHandle,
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
#[tauri::command]
pub(crate) async fn plugin_enable(
    app: tauri::AppHandle,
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

#[tauri::command]
pub(crate) async fn plugin_uninstall(
    app: tauri::AppHandle,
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
#[tauri::command]
pub(crate) async fn plugin_exporters(
    app: tauri::AppHandle,
    collection_id: String,
) -> Result<Vec<PluginChoice>, CoreError> {
    blocking(move || {
        let collection = of_collection(&app, &collection_id)?;
        Ok(plugins::current().exporters(&collection))
    })
    .await
}
