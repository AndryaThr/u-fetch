//! Serveur du site u-fetch (plan 80) : reçoit les feedbacks, compte les pages vues
//! et les téléchargements du site, et sert l'administration.
//!
//! Un seul processus et un seul fichier SQLite. Il écoute sur `127.0.0.1` ; le
//! serveur web du VPS lui passe `/api/`. Aucune adresse IP n'est écrite, ni dans
//! la base ni dans les journaux.

pub mod account;
pub mod admin;
pub mod config;
pub mod crypto;
pub mod db;
pub mod error;
pub mod feedback;
pub mod limits;
pub mod measure;
pub mod retention;
#[cfg(debug_assertions)]
pub mod seed;
pub mod server;
pub mod session;
pub mod state;
pub mod stats;
