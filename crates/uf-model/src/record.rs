//! Conversion entre l'arbre [`Node`] et les types de l'IR, dirigée par le schéma.
//!
//! La macro [`record!`] décrit un type de fichier : l'ordre des champs **est**
//! l'ordre canonique des clés, les valeurs par défaut sont omises, et les clés
//! inconnues sont conservées dans `extra` puis réémises à la fin.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::error::CoreError;
use crate::node::{Map, Node, Scalar};

/// Erreur de schéma : `field` est le chemin du champ (`params[1].value`).
pub fn invalid(field: &str, expected: &str) -> CoreError {
    CoreError::new("format-invalid")
        .arg("field", field)
        .arg("expected", expected)
}

pub fn missing(field: &str) -> CoreError {
    CoreError::new("format-missing-field").arg("field", field)
}

/// Chemin d'un champ enfant.
pub fn child(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_owned()
    } else {
        format!("{parent}.{key}")
    }
}

pub trait FromNode: Sized {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError>;
}

pub trait ToNode {
    fn to_node(&self) -> Node;
}

fn scalar(node: Node, field: &str, expected: &str) -> Result<Scalar, CoreError> {
    match node {
        Node::Scalar(s) => Ok(s),
        _ => Err(invalid(field, expected)),
    }
}

impl FromNode for String {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        Ok(scalar(node, field, "string")?.text)
    }
}

impl ToNode for String {
    fn to_node(&self) -> Node {
        Node::string(self.clone())
    }
}

impl FromNode for bool {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        let s = scalar(node, field, "boolean")?;
        match (s.plain, s.text.as_str()) {
            (true, "true") => Ok(true),
            (true, "false") => Ok(false),
            _ => Err(invalid(field, "boolean")),
        }
    }
}

impl ToNode for bool {
    fn to_node(&self) -> Node {
        Node::plain(if *self { "true" } else { "false" })
    }
}

macro_rules! integer {
    ($($t:ty),*) => {$(
        impl FromNode for $t {
            fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
                let s = scalar(node, field, "integer")?;
                let digits = s.text.strip_prefix('-').unwrap_or(&s.text);
                if !s.plain || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(invalid(field, "integer"));
                }
                s.text.parse().map_err(|_| invalid(field, "integer"))
            }
        }

        impl ToNode for $t {
            fn to_node(&self) -> Node {
                Node::plain(self.to_string())
            }
        }
    )*};
}
integer!(u16, u32, u64);

impl FromNode for f64 {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        let s = scalar(node, field, "number")?;
        let value: f64 = s.text.parse().map_err(|_| invalid(field, "number"))?;
        if !s.plain || !value.is_finite() {
            return Err(invalid(field, "number"));
        }
        Ok(value)
    }
}

impl ToNode for f64 {
    fn to_node(&self) -> Node {
        Node::plain(self.to_string())
    }
}

impl<T: FromNode> FromNode for Box<T> {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        T::from_node(node, field).map(Box::new)
    }
}

impl<T: ToNode> ToNode for Box<T> {
    fn to_node(&self) -> Node {
        (**self).to_node()
    }
}

impl<T: FromNode> FromNode for Vec<T> {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        match node {
            Node::Seq(items) => items
                .into_iter()
                .enumerate()
                .map(|(i, n)| T::from_node(n, &format!("{field}[{i}]")))
                .collect(),
            _ => Err(invalid(field, "sequence")),
        }
    }
}

impl<T: ToNode> ToNode for Vec<T> {
    fn to_node(&self) -> Node {
        Node::Seq(self.iter().map(ToNode::to_node).collect())
    }
}

/// Table ordonnée de valeurs d'un même type, par nom (`headers: { Accept: … }`).
#[derive(Debug, Clone, PartialEq)]
pub struct Named<T>(pub Vec<(String, T)>);

impl<T> Default for Named<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: FromNode> FromNode for Named<T> {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        mapping(node, field)?
            .0
            .into_iter()
            .map(|(name, value)| {
                let value = T::from_node(value, &child(field, &name))?;
                Ok((name, value))
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

impl<T: ToNode> ToNode for Named<T> {
    fn to_node(&self) -> Node {
        Node::Map(Map(self
            .0
            .iter()
            .map(|(name, value)| (name.clone(), value.to_node()))
            .collect()))
    }
}

impl<T: JsonSchema> JsonSchema for Named<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("NamedOf{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "additionalProperties": generator.subschema_for::<T>()
        })
    }
}

/// Table d'un type `record!` : renvoie ses entrées ou une erreur de schéma.
pub fn mapping(node: Node, field: &str) -> Result<Map, CoreError> {
    match node {
        Node::Map(map) => Ok(map),
        _ => Err(invalid(
            if field.is_empty() { "." } else { field },
            "mapping",
        )),
    }
}

/// Décrit un type de fichier ou une sous-structure.
///
/// Chaque champ a un genre :
/// - `req` : obligatoire, toujours émis ;
/// - `opt` : `Option<T>`, omis si absent ;
/// - `list` : `Vec<T>`, omis s'il est vide ;
/// - `def(valeur)` : omis s'il vaut la valeur par défaut.
///
/// Pour le JSON Schema, annoter à la main `list` avec `#[schemars(default)]` et
/// `def(v)` avec `#[schemars(extend("default" = v))]` (une macro ne peut pas
/// produire d'attribut de champ).
#[macro_export]
macro_rules! record {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(
                $(#[$fmeta:meta])*
                $kind:ident $(($def:expr))? $field:ident : $ty:ty = $key:literal
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, ::schemars::JsonSchema)]
        pub struct $name {
            $(
                $(#[$fmeta])*
                #[schemars(rename = $key)]
                pub $field: $ty,
            )*
            /// Clés inconnues, conservées dans leur ordre et réémises à la fin.
            #[schemars(skip)]
            pub extra: $crate::node::Map,
        }

        impl $crate::record::FromNode for $name {
            fn from_node(
                node: $crate::node::Node,
                field: &str,
            ) -> ::core::result::Result<Self, $crate::error::CoreError> {
                #[allow(unused_mut)]
                let mut map = $crate::record::mapping(node, field)?;
                $(
                    let path = $crate::record::child(field, $key);
                    let $field = $crate::record!(@from $kind $(($def))? map, $key, &path);
                )*
                Ok(Self { $($field,)* extra: map })
            }
        }

        impl $crate::record::ToNode for $name {
            fn to_node(&self) -> $crate::node::Node {
                let mut map = $crate::node::Map::new();
                $( $crate::record!(@to $kind $(($def))? map, $key, &self.$field); )*
                map.0.extend(self.extra.0.iter().cloned());
                $crate::node::Node::Map(map)
            }
        }
    };

    (@from req $map:ident, $key:literal, $path:expr) => {
        $crate::record::FromNode::from_node(
            $map.take($key).ok_or_else(|| $crate::record::missing($path))?,
            $path,
        )?
    };
    (@from opt $map:ident, $key:literal, $path:expr) => {
        match $map.take($key) {
            Some(node) => Some($crate::record::FromNode::from_node(node, $path)?),
            None => None,
        }
    };
    (@from list $map:ident, $key:literal, $path:expr) => {
        match $map.take($key) {
            Some(node) => $crate::record::FromNode::from_node(node, $path)?,
            None => Vec::new(),
        }
    };
    (@from def($def:expr) $map:ident, $key:literal, $path:expr) => {
        match $map.take($key) {
            Some(node) => $crate::record::FromNode::from_node(node, $path)?,
            None => $def.into(),
        }
    };

    (@to req $map:ident, $key:literal, $value:expr) => {
        $map.push($key, $crate::record::ToNode::to_node($value));
    };
    (@to opt $map:ident, $key:literal, $value:expr) => {
        if let Some(value) = $value {
            $map.push($key, $crate::record::ToNode::to_node(value));
        }
    };
    (@to list $map:ident, $key:literal, $value:expr) => {
        if !$value.is_empty() {
            $map.push($key, $crate::record::ToNode::to_node($value));
        }
    };
    (@to def($def:expr) $map:ident, $key:literal, $value:expr) => {
        if *$value != $def {
            $map.push($key, $crate::record::ToNode::to_node($value));
        }
    };
}

/// Énumération écrite comme une chaîne (`type: json`).
#[macro_export]
macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal),* $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, ::schemars::JsonSchema)]
        pub enum $name {
            $( $(#[$vmeta])* #[schemars(rename = $text)] $variant, )*
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $( $name::$variant => $text, )* }
            }
        }

        impl $crate::record::FromNode for $name {
            fn from_node(
                node: $crate::node::Node,
                field: &str,
            ) -> ::core::result::Result<Self, $crate::error::CoreError> {
                let text: String = $crate::record::FromNode::from_node(node, field)?;
                match text.as_str() {
                    $( $text => Ok($name::$variant), )*
                    _ => Err($crate::record::invalid(field, concat!($($text, " | "),*).trim_end_matches(" | "))),
                }
            }
        }

        impl $crate::record::ToNode for $name {
            fn to_node(&self) -> $crate::node::Node {
                $crate::node::Node::string(self.as_str())
            }
        }
    };
}
