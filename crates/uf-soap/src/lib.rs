//! SOAP (plan 46) : XML sans DTD, XSD, WSDL, enveloppes, WS-Security de base et
//! MTOM. Crate **portable** : ni disque ni réseau, l'appelant fournit les fichiers.

pub mod complete;
pub mod envelope;
pub mod mtom;
mod sample;
pub mod security;
mod simple;
mod validate;
pub mod wsdl;
pub mod wssec;
pub mod xml;
pub mod xpath;
pub mod xsd;

use std::collections::BTreeMap;

/// Écart entre un document et son schéma. `code` : clé de traduction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Octet de l'élément concerné.
    pub offset: usize,
    pub element: String,
    pub code: String,
    pub args: BTreeMap<String, String>,
}

/// Raison d'un écart, avant de savoir où il se trouve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub code: String,
    pub args: BTreeMap<String, String>,
}

impl Problem {
    pub fn new(code: &str) -> Self {
        Self {
            code: code.to_owned(),
            args: BTreeMap::new(),
        }
    }

    pub fn arg(mut self, name: &str, value: impl Into<String>) -> Self {
        self.args.insert(name.to_owned(), value.into());
        self
    }
}
