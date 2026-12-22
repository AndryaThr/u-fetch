//! Exécution des requêtes (HTTP via libcurl, puis les autres protocoles).
//!
//! Crate de **plateforme** : non compilée pour le web.

pub mod auth;
pub mod body;
pub mod cookies;
pub mod http;
#[cfg(windows)]
mod identity;
mod proxy;
mod trust;

pub use body::BodyStore;
pub use http::{
    ClientCert, ExecEvent, ExecId, FormPart, Header, HttpEngine, PartValue, RequestBody,
    ResolvedRequest, ResponseMeta, Timings,
};
