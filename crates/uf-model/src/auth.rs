//! Authentification de base (plan 16) : type de disque `auth`, typé par schéma.
//!
//! Les types inconnus restent intacts dans [`AuthConfig::Other`] (imports futurs).

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::error::CoreError;
use crate::node::{Map, Node};
use crate::record::{FromNode, ToNode, child, invalid, missing};

/// Emplacement de la clé d'API : en-tête ou paramètre de requête.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ApiKeyIn {
    #[default]
    Header,
    Query,
}

impl ApiKeyIn {
    pub fn code(self) -> &'static str {
        match self {
            ApiKeyIn::Header => "header",
            ApiKeyIn::Query => "query",
        }
    }
}

/// Configuration d'authentification d'une requête ou d'un dossier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthConfig {
    None,
    Inherit,
    ApiKey {
        key: String,
        value: String,
        place: ApiKeyIn,
    },
    Bearer {
        token: String,
        prefix: Option<String>,
    },
    Basic {
        username: String,
        password: String,
    },
    Digest {
        username: String,
        password: String,
    },
    /// Schéma fourni par un plugin (plan 64) : `plugin` est l'identifiant du
    /// plugin installé, `config` sa configuration libre (rendue comme le reste).
    Plugin {
        plugin: String,
        config: Map,
    },
    /// Authentifications avancées (plan 28). Leurs champs sont typés et
    /// interprétés par `uf-auth` ; le nœud est conservé tel quel pour le disque.
    OAuth2(Map),
    OAuth1(Map),
    AwsV4(Map),
    Ntlm(Map),
    Negotiate(Map),
    Hawk(Map),
    EdgeGrid(Map),
    Asap(Map),
    Jwt(Map),
    /// Type inconnu, conservé tel quel (clés et ordre d'origine).
    Other(Map),
}

/// Alias historique du modèle (`Auth { kind }` avant le plan 16).
pub type Auth = AuthConfig;

fn string_field(
    map: &Map,
    key: &str,
    field: &str,
    required: bool,
) -> Result<Option<String>, CoreError> {
    match map.get(key) {
        Some(Node::Scalar(scalar)) => Ok(Some(scalar.text.clone())),
        Some(_) => Err(invalid(&child(field, key), "string")),
        None if required => Err(missing(&child(field, key))),
        None => Ok(None),
    }
}

impl AuthConfig {
    pub fn is_inherit(&self) -> bool {
        matches!(self, AuthConfig::Inherit)
    }

    pub fn is_none(&self) -> bool {
        matches!(self, AuthConfig::None)
    }

    /// Code `type` ; pour `Other`, le type inconnu d'origine s'il existe.
    pub fn kind_code(&self) -> &str {
        match self {
            AuthConfig::None => "none",
            AuthConfig::Inherit => "inherit",
            AuthConfig::ApiKey { .. } => "apikey",
            AuthConfig::Bearer { .. } => "bearer",
            AuthConfig::Basic { .. } => "basic",
            AuthConfig::Digest { .. } => "digest",
            AuthConfig::Plugin { .. } => "plugin",
            AuthConfig::OAuth2(_) => "oauth2",
            AuthConfig::OAuth1(_) => "oauth1",
            AuthConfig::AwsV4(_) => "awsv4",
            AuthConfig::Ntlm(_) => "ntlm",
            AuthConfig::Negotiate(_) => "negotiate",
            AuthConfig::Hawk(_) => "hawk",
            AuthConfig::EdgeGrid(_) => "edgegrid",
            AuthConfig::Asap(_) => "asap",
            AuthConfig::Jwt(_) => "jwt",
            AuthConfig::Other(map) => match map.get("type") {
                Some(Node::Scalar(scalar)) => scalar.text.as_str(),
                _ => "other",
            },
        }
    }
}

impl FromNode for AuthConfig {
    fn from_node(node: Node, field: &str) -> Result<Self, CoreError> {
        let Node::Map(map) = node else {
            return Err(invalid(field, "mapping"));
        };
        let Some(Node::Scalar(kind)) = map.get("type") else {
            return Err(if map.get("type").is_some() {
                invalid(&child(field, "type"), "string")
            } else {
                missing(&child(field, "type"))
            });
        };
        Ok(match kind.text.as_str() {
            "none" => AuthConfig::None,
            "inherit" => AuthConfig::Inherit,
            "apikey" => {
                let key = string_field(&map, "key", field, true)?.unwrap_or_default();
                let value = string_field(&map, "value", field, true)?.unwrap_or_default();
                let place = match string_field(&map, "in", field, false)?.as_deref() {
                    None | Some("header") => ApiKeyIn::Header,
                    Some("query") => ApiKeyIn::Query,
                    Some(_) => return Err(invalid(&child(field, "in"), "header or query")),
                };
                AuthConfig::ApiKey { key, value, place }
            }
            "bearer" => AuthConfig::Bearer {
                token: string_field(&map, "token", field, true)?.unwrap_or_default(),
                prefix: string_field(&map, "prefix", field, false)?,
            },
            "basic" => AuthConfig::Basic {
                username: string_field(&map, "username", field, true)?.unwrap_or_default(),
                password: string_field(&map, "password", field, true)?.unwrap_or_default(),
            },
            "digest" => AuthConfig::Digest {
                username: string_field(&map, "username", field, true)?.unwrap_or_default(),
                password: string_field(&map, "password", field, true)?.unwrap_or_default(),
            },
            "plugin" => {
                let plugin = string_field(&map, "plugin", field, true)?.unwrap_or_default();
                let config = match map.get("config") {
                    Some(Node::Map(config)) => config.clone(),
                    None => Map::new(),
                    Some(_) => return Err(invalid(&child(field, "config"), "mapping")),
                };
                AuthConfig::Plugin { plugin, config }
            }
            "oauth2" => AuthConfig::OAuth2(map),
            "oauth1" => AuthConfig::OAuth1(map),
            "awsv4" => AuthConfig::AwsV4(map),
            "ntlm" => AuthConfig::Ntlm(map),
            "negotiate" => AuthConfig::Negotiate(map),
            "hawk" => AuthConfig::Hawk(map),
            "edgegrid" => AuthConfig::EdgeGrid(map),
            "asap" => AuthConfig::Asap(map),
            "jwt" => AuthConfig::Jwt(map),
            _ => AuthConfig::Other(map),
        })
    }
}

impl ToNode for AuthConfig {
    fn to_node(&self) -> Node {
        let mut map = Map::new();
        let string = |map: &mut Map, key: &str, value: &str| {
            map.push(key.to_owned(), Node::string(value.to_owned()));
        };
        match self {
            AuthConfig::None => string(&mut map, "type", "none"),
            AuthConfig::Inherit => string(&mut map, "type", "inherit"),
            AuthConfig::ApiKey { key, value, place } => {
                string(&mut map, "type", "apikey");
                string(&mut map, "key", key);
                string(&mut map, "value", value);
                string(&mut map, "in", place.code());
            }
            AuthConfig::Bearer { token, prefix } => {
                string(&mut map, "type", "bearer");
                string(&mut map, "token", token);
                if let Some(prefix) = prefix {
                    string(&mut map, "prefix", prefix);
                }
            }
            AuthConfig::Basic { username, password }
            | AuthConfig::Digest { username, password } => {
                string(
                    &mut map,
                    "type",
                    if matches!(self, AuthConfig::Basic { .. }) {
                        "basic"
                    } else {
                        "digest"
                    },
                );
                string(&mut map, "username", username);
                string(&mut map, "password", password);
            }
            AuthConfig::Plugin { plugin, config } => {
                string(&mut map, "type", "plugin");
                string(&mut map, "plugin", plugin);
                if !config.is_empty() {
                    map.push("config".to_owned(), Node::Map(config.clone()));
                }
            }
            AuthConfig::Other(original) => return Node::Map(original.clone()),
            AuthConfig::OAuth2(map)
            | AuthConfig::OAuth1(map)
            | AuthConfig::AwsV4(map)
            | AuthConfig::Ntlm(map)
            | AuthConfig::Negotiate(map)
            | AuthConfig::Hawk(map)
            | AuthConfig::EdgeGrid(map)
            | AuthConfig::Asap(map)
            | AuthConfig::Jwt(map) => return Node::Map(map.clone()),
        }
        Node::Map(map)
    }
}

impl JsonSchema for AuthConfig {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Auth")
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "oneOf": [
                {
                    "type": "object",
                    "properties": { "type": { "const": "none" } },
                    "required": ["type"]
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "inherit" } },
                    "required": ["type"]
                },
                {
                    "type": "object",
                    "properties": {
                        "type": { "const": "apikey" },
                        "key": { "type": "string" },
                        "value": { "type": "string" },
                        "in": { "type": "string", "enum": ["header", "query"] }
                    },
                    "required": ["type", "key", "value"]
                },
                {
                    "type": "object",
                    "properties": {
                        "type": { "const": "bearer" },
                        "token": { "type": "string" },
                        "prefix": { "type": "string" }
                    },
                    "required": ["type", "token"]
                },
                {
                    "type": "object",
                    "properties": {
                        "type": { "const": "basic" },
                        "username": { "type": "string" },
                        "password": { "type": "string" }
                    },
                    "required": ["type", "username", "password"]
                },
                {
                    "type": "object",
                    "properties": {
                        "type": { "const": "digest" },
                        "username": { "type": "string" },
                        "password": { "type": "string" }
                    },
                    "required": ["type", "username", "password"]
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "oauth2" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "oauth1" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "awsv4" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "ntlm" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "negotiate" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "hawk" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "edgegrid" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "asap" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": { "type": { "const": "jwt" } },
                    "required": ["type"],
                    "additionalProperties": true
                },
                {
                    "type": "object",
                    "properties": {
                        "type": { "const": "plugin" },
                        "plugin": { "type": "string" },
                        "config": { "type": "object" }
                    },
                    "required": ["type", "plugin"]
                }
            ]
        })
    }
}
