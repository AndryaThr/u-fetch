//! Validation d'une réponse sans script (plan 27) : le champ `expect` d'une requête.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::error::CoreError;
use crate::node::{Map, Node};
use crate::record;
use crate::record::{FromNode, ToNode};

/// En-têtes attendus (`headers: { Content-Type: application/json }`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpectHeaders(pub Vec<(String, String)>);

impl FromNode for ExpectHeaders {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        let Node::Map(map) = node else {
            return Err(crate::record::invalid(field, "mapping"));
        };
        let mut headers = Vec::with_capacity(map.0.len());
        for (name, value) in map.0 {
            match value {
                Node::Scalar(scalar) => headers.push((name, scalar.text)),
                _ => {
                    return Err(crate::record::invalid(
                        &crate::record::child(field, &name),
                        "string",
                    ));
                }
            }
        }
        Ok(Self(headers))
    }
}

impl ToNode for ExpectHeaders {
    fn to_node(&self) -> Node {
        let mut map = Map::new();
        for (name, value) in &self.0 {
            map.push(name.clone(), Node::string(value.clone()));
        }
        Node::Map(map)
    }
}

impl JsonSchema for ExpectHeaders {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("ExpectHeaders")
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "additionalProperties": { "type": "string" }
        })
    }
}

record! {
    /// Attentes vérifiées après la réponse, sans script (plan 27).
    ///
    /// ```yaml
    /// expect:
    ///   status: [200, 201]
    ///   headers: { Content-Type: application/json }
    ///   maxTimeMs: 500
    /// ```
    pub struct Expect {
        #[schemars(default)]
        list status: Vec<u16> = "status",
        #[schemars(default)]
        def(ExpectHeaders::default()) headers: ExpectHeaders = "headers",
        opt max_time_ms: Option<f64> = "maxTimeMs",
    }
}

impl Expect {
    /// Vrai si aucune attente n'est déclarée.
    pub fn is_empty(&self) -> bool {
        self.status.is_empty() && self.headers.0.is_empty() && self.max_time_ms.is_none()
    }
}
