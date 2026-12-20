//! Packaging local (plan 24) : début avec l'archive portable de la plateforme.
//!
//! Les installeurs NSIS/WiX et Linux nécessitent les outils externes (makensis,
//! WiX, dpkg-deb, rpmbuild, AppImage) : ils ne sont pas invoqués ici pour l'instant.

use std::fs;
use std::process::Command;

use sha2::{Digest, Sha256};

const USAGE: &str = "usage : cargo xtask package [--test] [--skip-build] [--help]";

fn artifact_name(version: &str) -> String {
    if cfg!(windows) {
        format!("u-fetch-{version}-windows-x64-portable.zip")
    } else {
        format!("u-fetch-{version}-linux-x64.tar.gz")
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Point d'entrée `cargo xtask package`.
pub fn package(args: &[String]) -> crate::Result {
    if args
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        println!("{USAGE}");
        return Ok(());
    }
    let test = args.iter().any(|argument| argument == "--test");
    let skip_build = args.iter().any(|argument| argument == "--skip-build");
    let root = crate::root();
    let version = env!("CARGO_PKG_VERSION");
    let output = root.join("dist").join(version);
    fs::create_dir_all(&output).map_err(|error| format!("dist : {error}"))?;

    if !skip_build {
        println!("package : build de l'UI et de l'application (tauri --no-bundle)");
        let status = super::command(
            "yarn",
            &[
                "workspace".into(),
                "@u-fetch/desktop".into(),
                "build".into(),
            ],
        )
        .status()
        .map_err(|error| format!("yarn build : {error}"))?;
        if !status.success() {
            return Err("build UI échoué".to_owned());
        }
        let status = super::command(
            "yarn",
            &["tauri".into(), "build".into(), "--no-bundle".into()],
        )
        .status()
        .map_err(|error| format!("tauri build : {error}"))?;
        if !status.success() {
            return Err("tauri build échoué".to_owned());
        }
    }

    let exe = if cfg!(windows) {
        ["uf-desktop.exe", "u-fetch.exe"]
    } else {
        ["uf-desktop", "u-fetch"]
    }
    .iter()
    .map(|name| root.join("target").join("release").join(name))
    .find(|path| path.is_file())
    .ok_or_else(|| {
        "binaire release introuvable sous target/release (lancer sans --skip-build ?)".to_owned()
    })?;

    let staging = output.join("portable");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|error| format!("staging : {error}"))?;
    let installed_name = if cfg!(windows) {
        "u-fetch.exe"
    } else {
        "u-fetch"
    };
    fs::copy(&exe, staging.join(installed_name))
        .map_err(|error| format!("copie de l'exe : {error}"))?;
    fs::write(
        staging.join("portable"),
        "Les données de cette copie portable sont stockées dans le dossier de l'application.\n",
    )
    .map_err(|error| format!("marqueur portable : {error}"))?;

    let archive = output.join(artifact_name(version));
    if cfg!(windows) {
        let status = Command::new("tar")
            .args(["-a", "-c", "-f"])
            .arg(&archive)
            .arg("-C")
            .arg(&staging)
            .arg(".")
            .status()
            .map_err(|error| format!("tar : {error}"))?;
        if !status.success() {
            return Err("archive portable (zip) échouée".to_owned());
        }
    } else {
        let status = Command::new("tar")
            .args(["-czf"])
            .arg(&archive)
            .arg("-C")
            .arg(&staging)
            .arg(".")
            .status()
            .map_err(|error| format!("tar : {error}"))?;
        if !status.success() {
            return Err("archive portable (tar.gz) échouée".to_owned());
        }
    }

    let bytes = fs::read(&archive).map_err(|error| format!("lecture de l'archive : {error}"))?;
    let digest = hex_sha256(&bytes);
    fs::write(
        output.join("SHA256SUMS"),
        format!("{digest}  {}\n", artifact_name(version)),
    )
    .map_err(|error| format!("SHA256SUMS : {error}"))?;
    println!("package : {} ({} octets)", archive.display(), bytes.len());
    println!(
        "package : portable seulement ; setup.exe, MSI, deb/rpm/AppImage à ajouter (outils externes requis)"
    );
    if test {
        let sums =
            fs::read_to_string(output.join("SHA256SUMS")).map_err(|error| error.to_string())?;
        if !sums.contains(&digest) || !archive.is_file() {
            return Err("auto-test du paquet échoué".to_owned());
        }
        println!("package --test : archive et SHA256SUMS cohérents");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_name_uses_the_platform_suffix() {
        let name = artifact_name("1.2.3");
        if cfg!(windows) {
            assert!(name.ends_with("-windows-x64-portable.zip"));
        } else {
            assert!(name.ends_with("-linux-x64.tar.gz"));
        }
        assert!(name.contains("1.2.3"));
    }

    #[test]
    fn sha256_is_stable() {
        assert_eq!(
            hex_sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
