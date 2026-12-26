//! Façade publique d'u-fetch : réunit les autres crates. L'app desktop et le CLI
//! n'utilisent que cette API, ce qui garantit un comportement identique.

pub mod assertion;
pub mod assistant;
pub mod automation;
pub mod automation_export;
pub mod body;
pub mod collections;
pub mod contract;
pub mod docs;
pub mod essential;
pub mod feedback;
pub mod fonts;
pub mod git_semantic;
pub mod graphql;
pub mod graphql_builder;
pub mod graphql_diff;
pub mod grpc;
pub mod history;
pub mod i18n;
pub mod import;
pub mod inspect;
pub mod lint;
pub mod llm;
pub mod load;
pub mod matrix;
pub mod notes;
pub mod oauth;
pub mod oauth_tokens;
pub mod output;
pub mod page;
pub mod paths;
pub mod plugins;
pub mod realtime;
pub mod realtime_run;
pub mod request;
pub mod response;
pub mod runner;
pub mod schedule;
pub mod scripts;
pub mod search;
pub mod secret_scan;
pub mod secrets;
pub mod send;
pub mod setting_lists;
pub mod settings;
pub mod snapshot;
pub mod soap;
pub mod specs;
pub mod team;
pub mod theme;
pub mod tree;
pub mod variables;
pub mod vault;
pub mod watch;
pub mod watch_run;

use serde::Serialize;

pub use uf_convert as convert;
pub use uf_db as db;
pub use uf_exec as exec;
pub use uf_git as git;
pub use uf_model::{CoreError, ErrorArg};
pub use uf_script as script;
pub use uf_store::file::Item;
pub use uf_store::index::{EntryKind, IndexEntry};
pub use uf_vars as vars;

/// Identité de l'application, telle que l'affiche l'UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    /// Langue du système si elle est livrée (`en`, `fr`, `es`), sinon `en`.
    pub system_language: String,
}

/// Renvoie le nom, la version du cœur (unique pour l'app et le CLI) et la langue du système.
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "u-fetch".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        system_language: i18n::Lang::system().code().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_workspace_version() {
        let info = app_info();
        assert_eq!(info.name, "u-fetch");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert!(["en", "fr", "es"].contains(&info.system_language.as_str()));
    }
}
