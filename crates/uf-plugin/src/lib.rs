//! Plugins WebAssembly d'u-fetch (plan 64).
//!
//! [`manifest`] lit `plugin.yaml` et ses permissions, [`store`] installe un plugin
//! dans `<config>/plugins/<id>/`, [`host`] l'exécute dans un bac à sable : il ne
//! voit que les fichiers, variables et hôtes accordés, et chaque appel est borné
//! en calcul, en mémoire et en durée.

#[cfg(not(target_os = "wasi"))]
pub mod host;
#[cfg(target_os = "wasi")]
#[path = "host_web.rs"]
pub mod host;
pub mod manifest;
pub mod store;

pub use host::{
    AuthContext, AuthRequest, CodegenOptions, CodegenRequest, ExportResult, Header, Host,
    HttpRequest, HttpResponse, ImportInput, ImportResult, ImportedRequest, Limits, Network, Plugin,
};
pub use manifest::{MANIFEST_FILE, Manifest, Permission, PluginKind, WASM_FILE};
pub use store::{Installed, Package, Store};
