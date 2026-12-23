//! Exécution des requêtes (HTTP via libcurl, puis les autres protocoles).
//!
//! Crate de **plateforme** : non compilée pour le web.

pub mod auth;
pub mod body;
pub mod cookies;
pub mod http;
#[cfg(windows)]
mod identity;
mod incremental;
mod keys;
pub(crate) mod net;
mod proxy;
pub mod realtime;
mod trust;

pub use body::BodyStore;
pub use http::{
    BodyDecoder, ClientCert, ExecEvent, ExecId, FormPart, GraphqlSend, Header, HttpEngine,
    PartValue, RequestBody, ResolvedRequest, ResponseMeta, Timings,
};
