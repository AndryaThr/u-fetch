//! Exécution des requêtes (HTTP via libcurl, puis les autres protocoles).
//!
//! Crate de **plateforme** : non compilée pour le web.

pub mod auth;
pub mod body;
pub mod cookies;
mod curl_info;
pub mod http;
mod http3;
#[cfg(windows)]
mod identity;
mod incremental;
pub mod inspect;
mod keys;
pub mod llm;
pub(crate) mod net;
mod proxy;
pub mod realtime;
mod trust;

pub use body::BodyStore;
pub use http::{
    BodyDecoder, ClientCert, ExecEvent, ExecId, FormPart, GraphqlSend, Header, HttpEngine,
    PartValue, RequestBody, ResolvedRequest, ResponseMeta, Timings,
};
pub use inspect::Inspection;
