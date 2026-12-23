//! Lecture et écriture du format disque d'une collection (plan 03), émetteur canonique.
//!
//! Crate **portable** : les accès au système de fichiers passent par l'interface
//! [`storage::Storage`].

pub mod collection;
pub mod file;
pub mod index;
pub mod semantic;
pub mod storage;
pub mod yaml;
