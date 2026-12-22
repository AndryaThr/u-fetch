//! Authentifications avancées (plan 28).
//!
//! Crate volontairement sans E/S réseau : les schémas signent une requête ou
//! préparent un formulaire OAuth ; le moteur de l'application envoie ensuite
//! les échanges de jetons. Les secrets restent des `String` fournis par
//! l'appelant après résolution des variables.

pub mod awsv4;
pub mod edgegrid;
pub mod hawk;
pub mod jwt;
pub mod oauth1;
pub mod oauth2;

use uf_model::CoreError;
use uf_model::node::{Map, Node};

/// Champ texte d'une configuration `auth` typée `Map` ; vide = absent.
pub fn text(map: &Map, key: &str) -> Option<String> {
    match map.get(key) {
        Some(Node::Scalar(scalar)) if !scalar.text.is_empty() => Some(scalar.text.clone()),
        _ => None,
    }
}

/// Champ obligatoire.
pub fn required(map: &Map, key: &str) -> Result<String, CoreError> {
    text(map, key).ok_or_else(|| {
        CoreError::new("auth-config-missing")
            .arg("field", key.to_owned())
            .arg("kind", text(map, "type").unwrap_or_default())
    })
}

/// Booléen écrit `true` (ou `1`, `yes`).
pub fn flag(map: &Map, key: &str) -> bool {
    matches!(text(map, key).as_deref(), Some("true" | "1" | "yes" | "on"))
}

/// Entier positif éventuel.
pub fn integer(map: &Map, key: &str) -> Option<i64> {
    text(map, key).and_then(|value| value.parse().ok())
}

pub fn random_bytes<const N: usize>() -> Result<[u8; N], CoreError> {
    let mut bytes = [0u8; N];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| CoreError::new("auth-random").arg("message", error.to_string()))?;
    Ok(bytes)
}
