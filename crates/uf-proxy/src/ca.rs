//! Autorité de certification propre à la machine.
//!
//! Elle signe les certificats que le proxy présente. Sa clé reste au trousseau ;
//! seule [`MachineCa::install`] la rend digne de confiance pour le système.

use std::process::{Command, Output, Stdio};

use hudsucker::certificate_authority::RcgenAuthority;
use hudsucker::rcgen::{
    BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose,
};
use hudsucker::rustls::crypto::aws_lc_rs;
use hudsucker::rustls::pki_types::{CertificateDer, pem::PemObject};
use sha1::{Digest, Sha1};
use uf_core::secrets::SecretStore;
use uf_model::CoreError;

const NAME: &str = "u-fetch Proxy CA";
const CERTIFICATE_KEY: &str = "proxy/ca/certificate";
const PRIVATE_KEY: &str = "proxy/ca/key";
const VALIDITY_DAYS: i64 = 3650;
/// Certificats d'hôtes gardés en mémoire.
const CACHED_HOSTS: u64 = 1000;

#[derive(Clone)]
pub struct MachineCa {
    certificate: String,
    key: String,
}

impl std::fmt::Debug for MachineCa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MachineCa").finish_non_exhaustive()
    }
}

fn invalid(error: impl std::fmt::Display) -> CoreError {
    CoreError::new("proxy-ca-invalid").arg("message", error.to_string())
}

impl MachineCa {
    /// L'autorité du trousseau ; `None` si le proxy n'a jamais servi.
    pub fn load(secrets: &dyn SecretStore) -> Option<Self> {
        let ca = Self {
            certificate: secrets.get(CERTIFICATE_KEY)?,
            key: secrets.get(PRIVATE_KEY)?,
        };
        ca.issuer().is_ok().then_some(ca)
    }

    /// L'autorité du trousseau, créée au premier usage.
    pub fn load_or_create(secrets: &dyn SecretStore) -> Result<Self, CoreError> {
        if let Some(ca) = Self::load(secrets) {
            return Ok(ca);
        }
        let ca = Self::generate()?;
        secrets.set(PRIVATE_KEY, &ca.key)?;
        secrets.set(CERTIFICATE_KEY, &ca.certificate)?;
        Ok(ca)
    }

    fn generate() -> Result<Self, CoreError> {
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(DnType::CommonName, NAME);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let now = time::OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::days(1);
        params.not_after = now + time::Duration::days(VALIDITY_DAYS);
        let key = KeyPair::generate().map_err(invalid)?;
        let certificate = params.self_signed(&key).map_err(invalid)?;
        Ok(Self {
            certificate: certificate.pem(),
            key: key.serialize_pem(),
        })
    }

    /// Certificat PEM, à donner à un navigateur ou à un appareil ; pas la clé.
    pub fn certificate_pem(&self) -> &str {
        &self.certificate
    }

    fn issuer(&self) -> Result<Issuer<'static, KeyPair>, CoreError> {
        let key = KeyPair::from_pem(&self.key).map_err(invalid)?;
        Issuer::from_ca_cert_pem(&self.certificate, key).map_err(invalid)
    }

    pub(crate) fn authority(&self) -> Result<RcgenAuthority, CoreError> {
        Ok(RcgenAuthority::new(
            self.issuer()?,
            CACHED_HOSTS,
            aws_lc_rs::default_provider(),
        ))
    }

    /// Empreinte SHA-1, l'identifiant d'un certificat dans les magasins.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    fn fingerprint(&self) -> Result<String, CoreError> {
        let der = CertificateDer::from_pem_slice(self.certificate.as_bytes()).map_err(invalid)?;
        Ok(Sha1::digest(&der)
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect())
    }

    /// Certificat dans un fichier que seul l'utilisateur peut écrire.
    fn temporary_file(&self) -> Result<tempfile::TempPath, CoreError> {
        let io = |e: std::io::Error| CoreError::new("proxy-ca-store").arg("message", e.to_string());
        let file = tempfile::Builder::new()
            .prefix("ufetch-ca-")
            .suffix(".crt")
            .tempfile()
            .map_err(io)?
            .into_temp_path();
        std::fs::write(&file, &self.certificate).map_err(io)?;
        Ok(file)
    }

    /// Vrai si le système fait confiance à cette autorité.
    pub fn is_installed(&self) -> bool {
        store::contains(self).unwrap_or(false)
    }

    /// Ajoute l'autorité au magasin du système. À n'appeler que sur une action
    /// explicite : tout logiciel de la session fera confiance à ses certificats.
    pub fn install(&self) -> Result<(), CoreError> {
        if self.is_installed() {
            return Ok(());
        }
        store::add(self)
    }

    /// Retire l'autorité du magasin ; sans effet si elle n'y est pas.
    pub fn uninstall(&self) -> Result<(), CoreError> {
        if !self.is_installed() {
            return Ok(());
        }
        store::remove(self)
    }
}

fn run(command: &mut Command) -> Result<Output, CoreError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.stdin(Stdio::null()).output().map_err(|error| {
        CoreError::new("proxy-ca-store").arg(
            "message",
            format!("{}: {error}", command.get_program().to_string_lossy()),
        )
    })
}

/// Échoue avec ce que le programme a écrit.
fn checked(output: Output) -> Result<(), CoreError> {
    if output.status.success() {
        return Ok(());
    }
    let text = [output.stderr, output.stdout].concat();
    let text = String::from_utf8_lossy(&text);
    let message: String = text.trim().chars().take(400).collect();
    Err(CoreError::new("proxy-ca-store").arg("message", message))
}

/// Magasin `Root` de l'utilisateur : pas de droits d'administrateur, mais
/// Windows demande lui-même une confirmation à l'ajout et au retrait.
#[cfg(windows)]
mod store {
    use super::*;

    fn certutil(args: &[&str]) -> Result<Output, CoreError> {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let program = std::path::Path::new(&root).join("System32\\certutil.exe");
        run(Command::new(program).arg("-user").args(args))
    }

    pub fn contains(ca: &MachineCa) -> Result<bool, CoreError> {
        let output = certutil(&["-store", "Root", &ca.fingerprint()?])?;
        Ok(output.status.success())
    }

    pub fn add(ca: &MachineCa) -> Result<(), CoreError> {
        let file = ca.temporary_file()?;
        checked(certutil(&["-addstore", "Root", &file.to_string_lossy()])?)
    }

    pub fn remove(ca: &MachineCa) -> Result<(), CoreError> {
        checked(certutil(&["-delstore", "Root", &ca.fingerprint()?])?)
    }
}

/// Autorités locales du système, avec élévation, et base NSS des navigateurs.
#[cfg(target_os = "linux")]
mod store {
    use super::*;

    const FILE: &str = "/usr/local/share/ca-certificates/ufetch-proxy-ca.crt";

    pub fn contains(ca: &MachineCa) -> Result<bool, CoreError> {
        Ok(std::fs::read_to_string(FILE).is_ok_and(|text| text == ca.certificate))
    }

    fn as_root(script: &str, args: &[&str]) -> Result<(), CoreError> {
        let root = std::fs::metadata("/proc/self").is_ok_and(|m| {
            use std::os::unix::fs::MetadataExt;
            m.uid() == 0
        });
        let mut command = if root {
            Command::new("sh")
        } else {
            // Un refus dans la fenêtre de polkit est un refus : pas d'autre essai.
            let mut command = Command::new("pkexec");
            command.arg("sh");
            command
        };
        checked(run(command.args(["-c", script, "sh"]).args(args))?)
    }

    fn browsers(args: impl Fn(&str) -> Vec<String>) -> Result<(), CoreError> {
        let Some(home) = std::env::var_os("HOME") else {
            return Ok(());
        };
        let home = std::path::Path::new(&home);
        for base in [".pki/nssdb", "snap/chromium/current/.pki/nssdb"] {
            let dir = home.join(base);
            if dir.is_dir() {
                let base = format!("sql:{}", dir.display());
                checked(run(Command::new("certutil").args(args(&base)))?)?;
            }
        }
        Ok(())
    }

    pub fn add(ca: &MachineCa) -> Result<(), CoreError> {
        // Le certificat passe en argument : un fichier pourrait être remplacé
        // avant que root ne le lise.
        as_root(
            "umask 022 && mkdir -p \"$(dirname \"$2\")\" && printf %s \"$1\" > \"$2\" && update-ca-certificates",
            &[&ca.certificate, FILE],
        )?;
        let file = ca.temporary_file()?;
        let file = file.to_string_lossy().into_owned();
        browsers(|base| {
            ["-d", base, "-A", "-t", "C,,", "-n", NAME, "-i", &file]
                .map(str::to_owned)
                .to_vec()
        })
    }

    pub fn remove(_ca: &MachineCa) -> Result<(), CoreError> {
        // Absente de la base NSS si `certutil` manquait à l'ajout.
        let _ = browsers(|base| ["-d", base, "-D", "-n", NAME].map(str::to_owned).to_vec());
        as_root("rm -f \"$1\" && update-ca-certificates --fresh", &[FILE])
    }
}

/// Trousseau de session, pour l'utilisateur seul.
#[cfg(target_os = "macos")]
mod store {
    use super::*;

    fn keychain() -> String {
        let home = std::env::var("HOME").unwrap_or_default();
        format!("{home}/Library/Keychains/login.keychain-db")
    }

    pub fn contains(ca: &MachineCa) -> Result<bool, CoreError> {
        let output = run(Command::new("security")
            .args(["find-certificate", "-a", "-Z", "-c", NAME])
            .arg(keychain()))?;
        Ok(String::from_utf8_lossy(&output.stdout).contains(&ca.fingerprint()?))
    }

    pub fn add(ca: &MachineCa) -> Result<(), CoreError> {
        let file = ca.temporary_file()?;
        checked(run(Command::new("security")
            .args(["add-trusted-cert", "-r", "trustRoot", "-k"])
            .arg(keychain())
            .arg(&file))?)
    }

    pub fn remove(ca: &MachineCa) -> Result<(), CoreError> {
        checked(run(Command::new("security")
            .args(["delete-certificate", "-Z", &ca.fingerprint()?])
            .arg(keychain()))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_core::secrets::MemSecretStore;

    #[test]
    fn the_authority_is_kept_and_never_installed_by_itself() {
        let secrets = MemSecretStore::new();
        assert!(MachineCa::load(&secrets).is_none());
        let ca = MachineCa::load_or_create(&secrets).unwrap();
        let again = MachineCa::load_or_create(&secrets).unwrap();
        assert_eq!(ca.certificate_pem(), again.certificate_pem());
        ca.authority().unwrap();
        assert!(!ca.is_installed());
        ca.uninstall().unwrap();
        // Une clé illisible est remplacée.
        secrets.set(PRIVATE_KEY, "x").unwrap();
        let other = MachineCa::load_or_create(&secrets).unwrap();
        assert_ne!(ca.certificate_pem(), other.certificate_pem());
    }

    /// Ajoute puis retire une vraie autorité : Windows ouvre une confirmation et
    /// Linux demande root. À lancer à la main, ou dans un conteneur jetable.
    #[test]
    #[ignore = "modifie le magasin du système"]
    fn the_system_store_gets_and_loses_the_authority() {
        let ca = MachineCa::generate().unwrap();
        ca.install().unwrap();
        let installed = ca.is_installed();
        ca.uninstall().unwrap();
        assert!(installed);
        assert!(!ca.is_installed());
    }
}
