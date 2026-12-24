//! `ufetch plugins` : plugins WebAssembly installés (plan 64).

use uf_core::CoreError;
use uf_core::plugins::{self, PluginInfo};
use uf_core::tree::Tree;
use uf_store::storage::FsStorage;

use crate::Stop;
use crate::args::PluginsAction;
use crate::session;
use crate::ui::Ui;

fn root(collection: &str) -> Result<std::path::PathBuf, CoreError> {
    session::root(collection, &session::collections()?)
}

/// Active ou non le plugin : dans une collection si elle est donnée, sinon partout.
fn switch(ui: &Ui, id: &str, collection: Option<&str>, active: bool) -> Result<(), CoreError> {
    match collection {
        Some(collection) => {
            let tree = Tree::open(&root(collection)?);
            let done = plugins::set_in_collection(&tree, id, active);
            tree.close();
            done?;
        }
        None => plugins::current().set_enabled(id, active)?,
    }
    ui.data(&serde_json::json!({ "id": id, "enabled": active }));
    let word = if active {
        "plugin-enabled"
    } else {
        "plugin-disabled"
    };
    ui.line(&ui.text(word, &[("id", id)]));
    Ok(())
}

fn show(ui: &Ui, plugin: &PluginInfo) {
    let state = match (plugin.enabled, plugin.in_collection) {
        (true, _) => "plugin-state-everywhere",
        (false, true) => "plugin-state-collection",
        (false, false) => "plugin-state-off",
    };
    ui.line(&format!(
        "{}  {} {}  {}  {}",
        plugin.id,
        plugin.name,
        plugin.version,
        plugin.kind,
        ui.text(state, &[])
    ));
    for permission in &plugin.permissions {
        ui.line(&format!("  {permission}"));
    }
}

pub fn plugins(ui: &Ui, action: &PluginsAction) -> Result<(), Stop> {
    let installed = plugins::current();
    match action {
        PluginsAction::List { collection } => {
            let listed = match collection {
                Some(collection) => plugins::of_collection(&FsStorage::new(root(collection)?)),
                None => Vec::new(),
            };
            let list = installed.list(&listed);
            ui.data(&list);
            for plugin in &list {
                show(ui, plugin);
            }
            if list.is_empty() {
                ui.note(&ui.text("plugins-empty", &[]));
            }
        }
        PluginsAction::Install { source, grant } => {
            let offer = installed.inspect(source)?;
            let missing: Vec<&str> = offer
                .permissions
                .iter()
                .filter(|permission| !grant.contains(permission))
                .map(String::as_str)
                .collect();
            if !missing.is_empty() {
                // La commande à relancer, pour accorder en connaissance de cause.
                ui.note(&ui.text("plugin-asks", &[("name", &offer.name)]));
                for permission in &missing {
                    ui.note(&format!("  --grant {permission}"));
                }
            }
            let info = installed.install(source, grant)?;
            ui.data(&info);
            ui.line(&ui.text(
                "plugin-installed",
                &[("name", &info.name), ("id", &info.id)],
            ));
        }
        PluginsAction::Remove { id } => {
            installed.uninstall(id)?;
            ui.data(&serde_json::json!({ "id": id }));
            ui.line(&ui.text("plugin-removed", &[("id", id)]));
        }
        PluginsAction::Enable { id, collection } => {
            switch(ui, id, collection.as_deref(), true)?;
        }
        PluginsAction::Disable { id, collection } => {
            switch(ui, id, collection.as_deref(), false)?;
        }
    }
    Ok(())
}
