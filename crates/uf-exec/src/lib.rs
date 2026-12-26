//! Exécution des requêtes (HTTP via libcurl, puis les autres protocoles).
//!
//! Crate de **plateforme** : libcurl, HTTP/3 et sockets sur le bureau (`native`),
//! `fetch` et WebSocket du navigateur ailleurs (`web`, cible WASI, plan 66).

pub mod auth;
pub mod body;
mod codec;
pub mod cookies;
#[cfg(not(target_os = "wasi"))]
mod curl_info;
// Sans libcurl, une partie des mesures (phases, TLS, trames) ne sert pas.
#[cfg_attr(target_os = "wasi", allow(dead_code))]
pub mod http;
#[cfg(not(target_os = "wasi"))]
mod http3;
#[cfg(windows)]
mod identity;
mod incremental;
#[cfg_attr(target_os = "wasi", allow(dead_code))]
pub mod inspect;
#[cfg(not(target_os = "wasi"))]
mod keys;
pub mod llm;
pub mod name;
#[cfg(not(target_os = "wasi"))]
pub mod native;
#[cfg(not(target_os = "wasi"))]
pub(crate) mod net;
#[cfg(target_os = "wasi")]
#[path = "net_web.rs"]
pub(crate) mod net;
mod payload;
#[cfg_attr(target_os = "wasi", allow(dead_code))]
mod proxy;
pub mod realtime;
#[cfg(not(target_os = "wasi"))]
mod trust;
#[cfg(target_os = "wasi")]
pub mod web;

pub use body::{BodyStore, Destination, MAX_WHOLE};
pub use http::{
    After, BodyDecoder, ClientCert, ExecEvent, ExecId, FormPart, GraphqlSend, Header, HttpEngine,
    Interruption, PartValue, Reception, RequestBody, ResolvedRequest, ResponseMeta, Timings,
    is_event_stream,
};
pub use inspect::Inspection;
#[cfg(not(target_os = "wasi"))]
pub use native::has_proxy;
#[cfg(target_os = "wasi")]
pub use web::has_proxy;
