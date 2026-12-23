//! Schémas de couleurs (plan 10, lot 2) : format des fichiers `<config>/themes/*.yaml`.
//!
//! Un schéma donne des jetons `colors.*` et `syntax.*`. Il peut étendre un autre
//! schéma (`extends`) ; la résolution et le contrôle de contraste vivent dans
//! `uf-core::theme` et `xtask::contrast`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::node::{Map, Node};
use crate::record::{FromNode, Named, ToNode, child, mapping};

/// Table de jetons : `bg`, `method.get`… ou `string`, `keyword`…
pub type Tokens = BTreeMap<String, String>;

/// Schéma de couleurs : un fichier `themes/*.yaml`.
///
/// Tous les champs sont facultatifs ; un fichier peut ne contenir que ce qu'il
/// change par rapport à son parent (`extends`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct Theme {
    /// Référence au schéma JSON du fichier (`$schema`), conservée telle quelle.
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Nom affiché du schéma.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Identifiant du schéma parent (résolu récursivement par `uf-core::theme`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    /// Jetons de l'interface : `bg`, `fg`, `method.get`, `status.4xx`…
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: Tokens,
    /// Jetons de coloration syntaxique : `string`, `keyword`, `comment`…
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub syntax: Tokens,
    /// Variantes daltonisme : forme associée à un jeton (`method.get` → `●`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub shapes: Tokens,
    /// Variantes daltonisme : libellé associé à un jeton (`method.get` → `GET`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: Tokens,
}

/// Lit une table de chaînes (`colors: { bg: "#111111" }`) ; table absente = vide.
fn tokens(map: &mut Map, key: &str, field: &str) -> Result<Tokens, CoreError> {
    let Some(node) = map.take(key) else {
        return Ok(Tokens::new());
    };
    let named = Named::<String>::from_node(node, &child(field, key))?;
    Ok(named.0.into_iter().collect())
}

/// Écrit une table de chaînes dans l'ordre des clés (ordre canonique).
fn tokens_node(tokens: &Tokens) -> Node {
    Node::Map(Map(tokens
        .iter()
        .map(|(key, value)| (key.clone(), Node::string(value.clone())))
        .collect()))
}

impl FromNode for Theme {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        let mut map = mapping(node, field)?;
        let text = |map: &mut Map, key: &str| -> Result<Option<String>, CoreError> {
            match map.take(key) {
                Some(node) => Ok(Some(String::from_node(node, &child(field, key))?)),
                None => Ok(None),
            }
        };
        let theme = Self {
            schema: text(&mut map, "$schema")?,
            name: text(&mut map, "name")?,
            extends: text(&mut map, "extends")?,
            colors: tokens(&mut map, "colors", field)?,
            syntax: tokens(&mut map, "syntax", field)?,
            shapes: tokens(&mut map, "shapes", field)?,
            labels: tokens(&mut map, "labels", field)?,
        };
        Ok(theme)
    }
}

impl ToNode for Theme {
    fn to_node(&self) -> Node {
        let mut map = Map::new();
        if let Some(schema) = &self.schema {
            map.push("$schema", Node::string(schema.clone()));
        }
        if let Some(name) = &self.name {
            map.push("name", Node::string(name.clone()));
        }
        if let Some(extends) = &self.extends {
            map.push("extends", Node::string(extends.clone()));
        }
        if !self.colors.is_empty() {
            map.push("colors", tokens_node(&self.colors));
        }
        if !self.syntax.is_empty() {
            map.push("syntax", tokens_node(&self.syntax));
        }
        if !self.shapes.is_empty() {
            map.push("shapes", tokens_node(&self.shapes));
        }
        if !self.labels.is_empty() {
            map.push("labels", tokens_node(&self.labels));
        }
        Node::Map(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_a_partial_theme() {
        let node = Theme {
            name: Some("Mon thème".into()),
            extends: Some("u-fetch-dark".into()),
            colors: Tokens::from([("accent".to_string(), "#7c5cff".to_string())]),
            syntax: Tokens::from([("string".to_string(), "#a5d6ff".to_string())]),
            ..Theme::default()
        };
        let again = Theme::from_node(node.to_node(), "").unwrap();
        assert_eq!(again, node);
    }

    #[test]
    fn rejects_a_non_mapping() {
        let err = Theme::from_node(Node::Seq(Vec::new()), "theme").unwrap_err();
        assert_eq!(err.code, "format-invalid");
    }
}
