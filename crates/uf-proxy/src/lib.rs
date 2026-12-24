//! Proxy de capture local (plan 61) : il enregistre les échanges d'un
//! navigateur, d'une application ou d'un émulateur, et les rend en HAR. L'import
//! HAR (`uf-convert`) en fait ensuite des requêtes de collection.
//!
//! L'écoute est limitée à la boucle locale. La clé de l'autorité reste au
//! trousseau, et rien n'entre dans le magasin du système sans [`MachineCa::install`].

mod ca;
mod journal;
mod server;
mod websocket;

pub use ca::MachineCa;
pub use journal::{
    Capture, CaptureBody, CaptureDetail, CaptureHeader, CaptureKind, CaptureMessage, CapturePage,
    CaptureQuery, CaptureState, Journal,
};
pub use server::{CaptureProxy, DEFAULT_MAX_BODY_MB, DEFAULT_PORT, HOST, Options};
