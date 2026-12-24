//! Manifeste `plugin.yaml` : identité, type et permissions demandées.

use std::fmt;

use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::node::{Map, Node};

pub const MANIFEST_FILE: &str = "plugin.yaml";
pub const WASM_FILE: &str = "plugin.wasm";
const MAX_NAME: usize = 120;

/// Type de plugin ; à chacun son monde WIT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginKind {
    Auth,
    Importer,
    Exporter,
    Codegen,
    TemplateFn,
}

impl PluginKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Importer => "importer",
            Self::Exporter => "exporter",
            Self::Codegen => "codegen",
            Self::TemplateFn => "template-fn",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        [
            Self::Auth,
            Self::Importer,
            Self::Exporter,
            Self::Codegen,
            Self::TemplateFn,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == text)
    }
}

/// Accès demandé par le manifeste, que l'utilisateur accorde ou non.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Permission {
    /// Hôte, `*.domaine` ou `hôte:port`.
    Network(String),
    /// Dossier ; relatif, il part du dossier de données du plugin.
    Files(String),
    /// Variable d'environnement.
    Env(String),
}

impl Permission {
    pub fn parse(text: &str) -> Result<Self, CoreError> {
        let (kind, value) = text.split_once(':').unwrap_or((text, ""));
        let value = value.trim();
        let clean = !value.is_empty() && !value.chars().any(char::is_control);
        let known = match kind.trim() {
            "network" if !value.contains(['/', '?', '#', '@', ' ']) => {
                Some(Self::Network(value.to_ascii_lowercase()))
            }
            // Remonter d'un dossier rendrait trompeur ce que l'utilisateur lit.
            "files" if !value.split(['/', '\\']).any(|part| part == "..") => {
                Some(Self::Files(value.replace('\\', "/")))
            }
            "env" if value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
                Some(Self::Env(value.to_owned()))
            }
            _ => None,
        };
        known
            .filter(|_| clean)
            .ok_or_else(|| CoreError::new("plugin-permission-invalid").arg("permission", text))
    }

    /// `host` et `port` sont-ils couverts par cette permission ?
    pub fn allows_host(&self, host: &str, port: u16) -> bool {
        let Self::Network(pattern) = self else {
            return false;
        };
        let (pattern, wanted) = match pattern.rsplit_once(':') {
            Some((name, digits)) if !digits.is_empty() && !name.ends_with(':') => {
                match digits.parse::<u16>() {
                    Ok(port) => (name, Some(port)),
                    Err(_) => (pattern.as_str(), None),
                }
            }
            _ => (pattern.as_str(), None),
        };
        let host = host.to_ascii_lowercase();
        wanted.is_none_or(|wanted| wanted == port)
            && match pattern.strip_prefix("*.") {
                Some(domain) => host
                    .strip_suffix(domain)
                    .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.')),
                None => host == pattern,
            }
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(host) => write!(f, "network:{host}"),
            Self::Files(path) => write!(f, "files:{path}"),
            Self::Env(name) => write!(f, "env:{name}"),
        }
    }
}

impl TryFrom<String> for Permission {
    type Error = CoreError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Permission> for String {
    fn from(value: Permission) -> Self {
        value.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// `[a-z0-9-]`, 1 à 64 caractères : c'est aussi le nom de son dossier.
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: PluginKind,
    pub permissions: Vec<Permission>,
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("plugin-manifest-invalid").arg("message", message.into())
}

fn required<'a>(map: &'a Map, key: &str) -> Result<&'a str, CoreError> {
    match map.get(key) {
        Some(Node::Scalar(value)) if !value.text.trim().is_empty() => Ok(value.text.trim()),
        _ => Err(invalid(format!("`{key}` is missing or empty"))),
    }
}

/// Un identifiant sert de nom de dossier : il ne peut pas en sortir.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn valid_version(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3 && parts.iter().all(|part| part.parse::<u32>().is_ok())
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, CoreError> {
        let document = uf_store::yaml::parse(text).map_err(|e| invalid(e.to_string()))?;
        let Node::Map(map) = &document.root else {
            return Err(invalid("a mapping is expected"));
        };
        let id = required(map, "id")?;
        if !valid_id(id) {
            return Err(invalid(
                "`id` accepts lowercase letters, digits and inner hyphens, 64 at most",
            ));
        }
        let name = required(map, "name")?;
        if name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(invalid("`name` is too long or holds control characters"));
        }
        let version = required(map, "version")?;
        if !valid_version(version) {
            return Err(invalid("`version` must look like 1.2.3"));
        }
        let kind = PluginKind::parse(required(map, "kind")?).ok_or_else(|| {
            invalid("`kind` must be auth, importer, exporter, codegen or template-fn")
        })?;
        let mut permissions = Vec::new();
        match map.get("permissions") {
            None => {}
            Some(Node::Seq(items)) => {
                for item in items {
                    let Node::Scalar(value) = item else {
                        return Err(invalid("`permissions` must be a list of strings"));
                    };
                    let permission = Permission::parse(&value.text)?;
                    if !permissions.contains(&permission) {
                        permissions.push(permission);
                    }
                }
            }
            Some(Node::Scalar(value)) if value.text.is_empty() => {}
            Some(_) => return Err(invalid("`permissions` must be a list of strings")),
        }
        Ok(Self {
            id: id.to_owned(),
            name: name.to_owned(),
            version: version.to_owned(),
            kind,
            permissions,
        })
    }

    /// Refuse le plugin si une permission demandée n'est pas accordée.
    pub fn check_granted(&self, granted: &[Permission]) -> Result<(), CoreError> {
        match self.permissions.iter().find(|p| !granted.contains(p)) {
            None => Ok(()),
            Some(missing) => Err(CoreError::new("plugin-permission-denied")
                .arg("plugin", self.name.as_str())
                .arg("permission", missing.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(extra: &str) -> String {
        format!("id: mon-plugin\nname: Mon plugin\nversion: 1.2.3\nkind: auth\n{extra}")
    }

    #[test]
    fn reads_a_manifest_and_refuses_bad_ones() {
        let parsed = Manifest::parse(&manifest(
            "permissions:\n  - network:API.exemple.test\n  - env:TOKEN\n  - files:cache\\x\n",
        ))
        .unwrap();
        let read: Vec<_> = parsed.permissions.iter().map(ToString::to_string).collect();
        assert_eq!(
            read,
            ["network:api.exemple.test", "env:TOKEN", "files:cache/x"]
        );
        for bad in [
            "name: x\nversion: 1.0.0\nkind: auth\n".to_owned(),
            "id: ../x\nname: x\nversion: 1.0.0\nkind: auth\n".to_owned(),
            "id: a\nname: x\nversion: 1.0\nkind: auth\n".to_owned(),
            "id: a\nname: x\nversion: 1.0.0\nkind: autre\n".to_owned(),
            manifest("permissions:\n  - shell:tout\n"),
            manifest("permissions:\n  - network:\n"),
            manifest("permissions:\n  - network:https://a.test\n"),
            manifest("permissions:\n  - files:data/../..\n"),
            manifest("permissions:\n  - env:A B\n"),
        ] {
            assert!(Manifest::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_missing_permission_is_named() {
        let parsed = Manifest::parse(&manifest("permissions: [\"network:a.test\"]\n")).unwrap();
        let error = parsed.check_granted(&[]).unwrap_err();
        assert_eq!(error.code, "plugin-permission-denied");
        assert_eq!(error.args["permission"], "network:a.test".into());
        parsed.check_granted(&parsed.permissions).unwrap();
    }

    #[test]
    fn network_patterns() {
        let allows = |pattern: &str, host: &str, port| {
            Permission::parse(&format!("network:{pattern}"))
                .unwrap()
                .allows_host(host, port)
        };
        assert!(allows("a.test", "A.test", 443));
        assert!(!allows("a.test", "b.a.test", 443));
        assert!(allows("*.a.test", "b.a.test", 80));
        assert!(!allows("*.a.test", "a.test", 80));
        assert!(!allows("*.a.test", "evila.test", 80));
        assert!(allows("127.0.0.1:81", "127.0.0.1", 81));
        assert!(!allows("127.0.0.1:81", "127.0.0.1", 82));
    }
}
