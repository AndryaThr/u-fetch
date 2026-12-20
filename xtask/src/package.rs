//! Packaging local (plan 24, partiel) : installeurs Windows et archive portable.
//!
//! Tauri télécharge NSIS et WiX à la demande. Les artefacts Linux (deb, rpm,
//! AppImage, tar.gz) restent à implémenter/valider sur Linux.

use std::fs;
use std::path::{Path, PathBuf};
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

fn setup_name(version: &str) -> String {
    format!("u-fetch-{version}-setup.exe")
}

fn msi_name(version: &str) -> String {
    format!("u-fetch-{version}.msi")
}

fn hex_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn find_with_suffix(dir: &Path, suffix: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(suffix))
        })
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
        println!("package : build de l'UI et de l'application (installeurs Windows)");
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
        let tauri_args: Vec<String> = if cfg!(windows) {
            vec![
                "tauri".into(),
                "build".into(),
                "--bundles".into(),
                "nsis".into(),
                "msi".into(),
            ]
        } else {
            vec!["tauri".into(), "build".into()]
        };
        let status = super::command("yarn", &tauri_args)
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
    let tar_args: Vec<std::ffi::OsString> = if cfg!(windows) {
        vec![
            "-a".into(),
            "-c".into(),
            "-f".into(),
            archive.clone().into(),
            "-C".into(),
            staging.clone().into(),
            ".".into(),
        ]
    } else {
        vec![
            "-czf".into(),
            archive.clone().into(),
            "-C".into(),
            staging.clone().into(),
            ".".into(),
        ]
    };
    let status = Command::new("tar")
        .args(&tar_args)
        .status()
        .map_err(|error| format!("tar : {error}"))?;
    if !status.success() {
        return Err("archive portable échouée".to_owned());
    }

    let mut artifacts = vec![archive];
    if cfg!(windows) {
        let bundle = root.join("target").join("release").join("bundle");
        for (subdir, suffix, name) in [
            ("nsis", "setup.exe", setup_name(version)),
            ("msi", ".msi", msi_name(version)),
        ] {
            let source = find_with_suffix(&bundle.join(subdir), suffix).ok_or_else(|| {
                format!("installeur introuvable dans target/release/bundle/{subdir}")
            })?;
            let destination = output.join(name);
            fs::copy(&source, &destination)
                .map_err(|error| format!("copie de {} : {error}", source.display()))?;
            artifacts.push(destination);
        }
    }

    let mut sums = String::new();
    for artifact in &artifacts {
        let bytes = fs::read(artifact).map_err(|error| format!("lecture : {error}"))?;
        let name = artifact
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("artifact");
        sums.push_str(&format!("{}  {name}\n", hex_sha256(&bytes)));
        println!("package : {name} ({} octets)", bytes.len());
    }
    fs::write(output.join("SHA256SUMS"), &sums).map_err(|error| format!("SHA256SUMS : {error}"))?;

    if test {
        let check =
            fs::read_to_string(output.join("SHA256SUMS")).map_err(|error| error.to_string())?;
        for artifact in &artifacts {
            let bytes = fs::read(artifact).map_err(|error| error.to_string())?;
            let digest = hex_sha256(&bytes);
            let name = artifact
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if !check
                .lines()
                .any(|line| line == format!("{digest}  {name}"))
            {
                return Err(format!("auto-test : SHA-256 incohérent pour {name}"));
            }
        }
        println!(
            "package --test : {} artefacts et SHA256SUMS cohérents",
            artifacts.len()
        );
    }

    if cfg!(windows) {
        println!(
            "package : Windows seulement ; deb/rpm/AppImage et tests d'installation restent à faire"
        );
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
    fn installer_names_have_the_expected_shape() {
        assert_eq!(setup_name("1.2.3"), "u-fetch-1.2.3-setup.exe");
        assert_eq!(msi_name("1.2.3"), "u-fetch-1.2.3.msi");
    }

    #[test]
    fn sha256_is_stable() {
        assert_eq!(
            hex_sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
