//! Réglages, lus dans l'environnement. Le serveur refuse de démarrer si l'un
//! manque ou est trop faible.

use std::net::SocketAddr;
use std::path::PathBuf;

/// Longueur minimale de `UF_API_SECRET`.
const SECRET_MIN: usize = 32;

#[derive(Clone)]
pub struct Config {
    /// Origine publique du site, contrôlée sur chaque modification.
    pub origin: String,
    /// Dossier des données : la base et ses copies d'avant migration.
    pub data: PathBuf,
    pub addr: SocketAddr,
    /// Signe les défis et dérive la clé du second facteur.
    pub secret: String,
    /// `downloads/versions.json` du site : seuls ses fichiers se téléchargent.
    pub versions: PathBuf,
    /// Taille de la base au-delà de laquelle les envois publics sont refusés.
    pub max_bytes: u64,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("origin", &self.origin)
            .field("data", &self.data)
            .field("addr", &self.addr)
            .field("versions", &self.versions)
            .field("max_bytes", &self.max_bytes)
            .finish_non_exhaustive()
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::read(|name| std::env::var(name).ok())
    }

    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let required = |name: &str| {
            get(name)
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| format!("{name} manque"))
        };
        let origin = required("UF_API_ORIGIN")?;
        let host = origin
            .strip_prefix("https://")
            .or_else(|| {
                let local = origin.strip_prefix("http://")?;
                let name = local.split(':').next()?;
                (name == "localhost" || name == "127.0.0.1").then_some(local)
            })
            .ok_or("UF_API_ORIGIN doit commencer par https://")?;
        if host.is_empty() || host.contains(['/', '?', '#', '@']) {
            return Err("UF_API_ORIGIN est une origine, sans chemin".into());
        }
        let secret = required("UF_API_SECRET")?;
        let mut distinct: Vec<char> = secret.chars().collect();
        distinct.sort_unstable();
        distinct.dedup();
        if secret.chars().count() < SECRET_MIN || distinct.len() < 10 {
            return Err(format!(
                "UF_API_SECRET est trop faible : {SECRET_MIN} caractères au hasard au moins"
            ));
        }
        let addr = get("UF_API_ADDR").unwrap_or_else(|| "127.0.0.1:8787".into());
        let addr: SocketAddr = addr
            .parse()
            .map_err(|_| "UF_API_ADDR n'est pas une adresse".to_owned())?;
        if !addr.ip().is_loopback() {
            return Err("UF_API_ADDR doit rester sur cette machine (127.0.0.1)".into());
        }
        let megabytes: u64 = match get("UF_API_MAX_MB") {
            None => 500,
            Some(text) => text
                .parse()
                .ok()
                .filter(|value| *value >= 1)
                .ok_or("UF_API_MAX_MB n'est pas un nombre")?,
        };
        Ok(Self {
            origin,
            data: required("UF_API_DATA")?.into(),
            addr,
            secret,
            versions: required("UF_API_VERSIONS")?.into(),
            max_bytes: megabytes * 1024 * 1024,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(changes: &[(&str, Option<&str>)]) -> Result<Config, String> {
        Config::read(|name| {
            if let Some((_, value)) = changes.iter().find(|(key, _)| *key == name) {
                return value.map(str::to_owned);
            }
            let value = match name {
                "UF_API_ORIGIN" => "https://example.com",
                "UF_API_DATA" => "data",
                "UF_API_VERSIONS" => "versions.json",
                "UF_API_SECRET" => "0123456789abcdefghijklmnopqrstuv",
                _ => return None,
            };
            Some(value.to_owned())
        })
    }

    #[test]
    fn missing_or_weak_settings_stop_the_server() {
        assert!(read(&[]).is_ok());
        for name in [
            "UF_API_ORIGIN",
            "UF_API_DATA",
            "UF_API_VERSIONS",
            "UF_API_SECRET",
        ] {
            assert!(read(&[(name, None)]).unwrap_err().contains(name));
        }
        for (name, value) in [
            ("UF_API_SECRET", "court"),
            ("UF_API_SECRET", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            ("UF_API_ORIGIN", "http://example.com"),
            ("UF_API_ORIGIN", "http://localhost.example.com"),
            ("UF_API_ORIGIN", "https://example.com/app"),
            ("UF_API_ADDR", "0.0.0.0:8787"),
            ("UF_API_MAX_MB", "0"),
        ] {
            assert!(read(&[(name, Some(value))]).is_err(), "{name}={value}");
        }
    }

    #[test]
    fn the_secret_never_appears_in_debug_output() {
        assert!(!format!("{:?}", read(&[]).unwrap()).contains("0123456789"));
    }
}
