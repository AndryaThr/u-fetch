//! Erreurs du cœur : un **code stable** et des arguments, jamais de texte.
//!
//! Le texte est produit au dernier moment dans la langue de l'utilisateur, à
//! partir du message Fluent `error-<code>` (`locales/*/errors.ftl`) : par l'UI
//! avec `@fluent/bundle`, par le CLI avec `uf_core::i18n`. Le CLI en mode
//! `--json` renvoie le code, pas le texte (plan 06).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Valeur d'un argument d'erreur, passée telle quelle à Fluent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(untagged)]
pub enum ErrorArg {
    Text(String),
    Number(f64),
}

impl From<&str> for ErrorArg {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for ErrorArg {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

macro_rules! number_arg {
    ($($t:ty),*) => {$(
        impl From<$t> for ErrorArg {
            fn from(value: $t) -> Self {
                Self::Number(value as f64)
            }
        }
    )*};
}
number_arg!(u8, u16, u32, u64, usize, i32, i64, f64);

/// Erreur du cœur, sérialisable et traduisible.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CoreError {
    /// Code stable, en kebab-case : la clé Fluent est `error-<code>`.
    pub code: String,
    pub args: BTreeMap<String, ErrorArg>,
}

impl CoreError {
    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            args: BTreeMap::new(),
        }
    }

    pub fn arg(mut self, name: impl Into<String>, value: impl Into<ErrorArg>) -> Self {
        self.args.insert(name.into(), value.into());
        self
    }

    /// Clé du message Fluent.
    pub fn message_id(&self) -> String {
        format!("error-{}", self.code)
    }
}

/// Forme technique (journaux, `--json`) : le code et ses arguments, non traduits.
impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code)?;
        for (name, value) in &self.args {
            match value {
                ErrorArg::Text(v) => write!(f, " {name}={v:?}")?,
                ErrorArg::Number(v) => write!(f, " {name}={v}")?,
            }
        }
        Ok(())
    }
}

impl std::error::Error for CoreError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_code_and_plain_args() {
        let err = CoreError::new("format-too-new")
            .arg("found", 3u32)
            .arg("path", "a.yaml");
        let json = serde_json::to_string(&err).unwrap();
        assert_eq!(
            json,
            r#"{"code":"format-too-new","args":{"found":3.0,"path":"a.yaml"}}"#
        );
        assert_eq!(err.to_string(), r#"format-too-new found=3 path="a.yaml""#);
    }
}
