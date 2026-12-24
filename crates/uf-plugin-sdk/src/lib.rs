//! SDK Rust des plugins u-fetch (plan 64).
//!
//! Un plugin est un composant `wasm32-wasip2` : il implémente le trait `Guest` du
//! module de son type, puis l'exporte avec la macro correspondante.
//!
//! ```ignore
//! use uf_plugin_sdk::template_fn::{Guest, PluginError};
//!
//! struct Upper;
//!
//! impl Guest for Upper {
//!     fn name() -> String { "upper".into() }
//!     fn description() -> String { "Upper-cases a text.".into() }
//!     fn evaluate(args: Vec<String>) -> Result<String, PluginError> {
//!         Ok(args.join(" ").to_uppercase())
//!     }
//! }
//!
//! uf_plugin_sdk::export_template_fn!(Upper);
//! ```
//!
//! La bibliothèque standard fonctionne ; fichiers, variables d'environnement et
//! hôtes ne sont visibles que si `plugin.yaml` les demande et que l'utilisateur
//! les accorde. Le réseau passe par [`http::send`].

pub use wit_bindgen;

mod host {
    wit_bindgen::generate!({
        path: "wit",
        world: "host",
        additional_derives: [PartialEq, Eq],
    });
}

pub use host::ufetch::plugin::types;

/// Requêtes HTTP vers les hôtes accordés (`network:<hôte>`).
pub mod http {
    pub use crate::host::ufetch::plugin::http::{Request, Response, send};
    pub use crate::types::Header;
}

macro_rules! kind {
    ($(#[$doc:meta])* $module:ident, $world:literal, $path:literal, $export:literal) => {
        $(#[$doc])*
        // Les fonctions d'échange générées ont un paramètre par champ.
        #[allow(clippy::too_many_arguments)]
        pub mod $module {
            wit_bindgen::generate!({
                path: "wit",
                world: $world,
                pub_export_macro: true,
                export_macro_name: $export,
                default_bindings_module: $path,
                with: {
                    "ufetch:plugin/types@0.1.0": crate::host::ufetch::plugin::types,
                    "ufetch:plugin/http@0.1.0": crate::host::ufetch::plugin::http,
                },
            });
            pub use crate::types::*;
        }
    };
}

kind!(
    /// Authentification : `apply(requête, contexte)` rend la requête signée.
    auth,
    "auth-plugin",
    "uf_plugin_sdk::auth",
    "export_auth"
);
kind!(
    /// Import : `detect` donne une confiance de 0 à 100, `import_content` lit.
    importer,
    "importer-plugin",
    "uf_plugin_sdk::importer",
    "export_importer"
);
kind!(
    /// Export : `export_content(nom, requêtes)` rend les fichiers à écrire.
    exporter,
    "exporter-plugin",
    "uf_plugin_sdk::exporter",
    "export_exporter"
);
kind!(
    /// Génération de code : `id`, `label` et `generate`.
    codegen,
    "codegen-plugin",
    "uf_plugin_sdk::codegen",
    "export_codegen"
);
kind!(
    /// Fonction de gabarit `{{fn:<nom> <arguments>}}`.
    template_fn,
    "template-fn-plugin",
    "uf_plugin_sdk::template_fn",
    "export_template_fn"
);

pub use auth::export_auth;
pub use codegen::export_codegen;
pub use exporter::export_exporter;
pub use importer::export_importer;
pub use template_fn::export_template_fn;

#[cfg(test)]
mod tests {
    /// Le crate publié embarque sa copie de l'interface.
    #[test]
    fn the_embedded_interface_is_the_repository_one() {
        let text = |text: &str| text.replace("\r\n", "\n");
        assert_eq!(
            text(include_str!("../wit/ufetch-plugin.wit")),
            text(include_str!("../../../wit/ufetch-plugin.wit"))
        );
    }
}
