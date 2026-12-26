//! Types canoniques (IR) d'u-fetch, versions du schéma et migrations.
//!
//! Crate **portable** (compilée en `wasm32-unknown-unknown`) et sans aucune E/S.
//! Elle ne dépend d'aucune autre crate interne.

pub mod auth;
pub mod automation;
pub mod collection;
pub mod error;
pub mod expect;
pub mod feedback;
pub mod id;
pub mod load;
pub mod mock;
pub mod node;
pub mod note;
pub mod order;
pub mod platform;
pub mod protocol;
pub mod record;
pub mod settings;
pub mod slug;
pub mod snapshot;
pub mod theme;

pub use error::{CoreError, ErrorArg};
