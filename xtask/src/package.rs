//! Packaging local (plan 24) : installeurs de la plateforme courante, copie
//! portable (Windows) ou archive tar.gz (Linux), `SHA256SUMS`, structure
//! vérifiée ; et `--test` : installation silencieuse, lancement, désinstallation.
//!
//! Tauri télécharge NSIS et WiX à la demande. Sous Linux, `tauri build` produit
//! deb, rpm et AppImage (WebKitGTK 4.1 requis) ; non vérifié depuis Windows.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

const USAGE: &str =
    "usage : cargo xtask package [--cli] [--docker] [--test] [--test-only] [--skip-build] [--help]

--cli        seulement l'archive de `ufetch`
--docker     construit `ufetch` pour Linux dans un conteneur (apps/cli/Dockerfile)
--test       essaie ensuite les installeurs
--test-only  essaie les installeurs déjà présents dans `dist`, sans rien construire";
/// Cible statique de `ufetch` sous Linux.
const MUSL: &str = "x86_64-unknown-linux-musl";
/// Profil cargo des binaires livrés.
const PROFILE: &str = "release-cli";
/// Taille maximale d'un installeur (critère du plan 24).
const MAX_INSTALLER: u64 = 45 * 1024 * 1024;
/// Le MSI range les mêmes fichiers avec une compression plus faible (MSZIP).
const MAX_MSI: u64 = 55 * 1024 * 1024;
/// deb et rpm : les mêmes fichiers, compressés en gzip.
const MAX_LINUX: u64 = 60 * 1024 * 1024;
/// L'AppImage embarque aussi WebKitGTK et ses bibliothèques.
const MAX_APPIMAGE: u64 = 110 * 1024 * 1024;
/// Configuration Tauri de release, fusionnée à `tauri.conf.json`.
const RELEASE_CONFIG: &str = "src-tauri/tauri.release.conf.json";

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

fn cli_name(version: &str, windows: bool) -> String {
    if windows {
        format!("ufetch-cli-{version}-windows-x64.zip")
    } else {
        format!("ufetch-cli-{version}-linux-x64-musl.tar.gz")
    }
}

fn web_name(version: &str) -> String {
    format!("u-fetch-web-{version}.zip")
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

pub fn copy(from: &Path, to: &Path) -> crate::Result {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{} : {e}", parent.display()))?;
    }
    fs::copy(from, to)
        .map(drop)
        .map_err(|e| format!("copie de {} : {e}", from.display()))
}

// ---------------------------------------------------------------------------
// Licences tierces

/// Dépendances Rust livrées (graphe normal de `uf-desktop`, hors workspace).
fn rust_licenses(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo metadata : {e}"))?;
    if !output.status.success() {
        return Err("cargo metadata a échoué".into());
    }
    let meta: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let members: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str())
        .collect();
    let packages: std::collections::HashMap<&str, &serde_json::Value> = meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let nodes: std::collections::HashMap<&str, &serde_json::Value> = meta["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();
    let start = packages
        .values()
        .find(|p| p["name"] == "uf-desktop")
        .and_then(|p| p["id"].as_str())
        .ok_or("paquet uf-desktop introuvable")?;
    let mut seen = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        for dep in nodes
            .get(id)
            .and_then(|n| n["deps"].as_array())
            .into_iter()
            .flatten()
        {
            let normal = dep["dep_kinds"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|k| k["kind"].is_null());
            if normal && let Some(pkg) = dep["pkg"].as_str() {
                stack.push(pkg);
            }
        }
    }
    let mut lines: Vec<String> = seen
        .iter()
        .filter(|id| !members.contains(**id))
        .filter_map(|id| packages.get(id))
        .map(|p| {
            format!(
                "{} {} — {}",
                p["name"].as_str().unwrap_or("?"),
                p["version"].as_str().unwrap_or("?"),
                p["license"].as_str().unwrap_or("voir le paquet")
            )
        })
        .collect();
    lines.sort();
    lines.dedup();
    Ok(lines)
}

/// Dépendances npm de production de l'UI (paquets installés sous `node_modules`).
fn npm_licenses(root: &Path) -> Vec<String> {
    let read = |path: &Path| -> Option<serde_json::Value> {
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    };
    let mut seen = BTreeSet::new();
    let mut lines = Vec::new();
    let mut stack: Vec<String> = ["apps/desktop/package.json", "packages/ui/package.json"]
        .iter()
        .filter_map(|p| read(&root.join(p)))
        .flat_map(|p| {
            p["dependencies"]
                .as_object()
                .map(|d| d.keys().cloned().collect::<Vec<_>>())
                .unwrap_or_default()
        })
        .collect();
    while let Some(name) = stack.pop() {
        if name.starts_with("@u-fetch/") || !seen.insert(name.clone()) {
            continue;
        }
        let Some(pkg) = read(&root.join("node_modules").join(&name).join("package.json")) else {
            continue;
        };
        let license = match &pkg["license"] {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Object(o) => o
                .get("type")
                .and_then(|t| t.as_str())
                .unwrap_or("?")
                .to_owned(),
            _ => "voir le paquet".to_owned(),
        };
        lines.push(format!(
            "{name} {} — {license}",
            pkg["version"].as_str().unwrap_or("?")
        ));
        if let Some(deps) = pkg["dependencies"].as_object() {
            stack.extend(deps.keys().cloned());
        }
    }
    lines.sort();
    lines
}

/// `target/package/THIRD-PARTY.txt` : composants tiers livrés et leur licence.
pub fn third_party(root: &Path) -> Result<PathBuf, String> {
    let mut text = String::from(
        "Composants tiers inclus dans u-fetch\n\
         ===================================\n\n\
         Icônes : Lucide (https://lucide.dev), licence ISC.\n\
         Polices (packages/ui/src/theme/fonts) : SIL Open Font License 1.1.\n\n\
         Bibliothèques Rust\n------------------\n",
    );
    for line in rust_licenses(root)? {
        text.push_str(&line);
        text.push('\n');
    }
    text.push_str("\nBibliothèques JavaScript\n------------------------\n");
    for line in npm_licenses(root) {
        text.push_str(&line);
        text.push('\n');
    }
    let path = root.join("target").join("package").join("THIRD-PARTY.txt");
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Structure

/// Fichiers de `dir` (chemins relatifs, `/`), récursivement.
pub fn files_under(dir: &Path) -> BTreeSet<String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else if let Ok(rel) = path.strip_prefix(base) {
                out.insert(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(dir, dir, &mut out);
    out
}

fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        Some((prefix, suffix)) => {
            path.len() >= prefix.len() + suffix.len()
                && path.starts_with(prefix)
                && path.ends_with(suffix)
                && !path[prefix.len()..path.len() - suffix.len()].contains('/')
        }
        None => pattern == path,
    }
}

/// `path` relatif à `root`, avec des `/`.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Compare les fichiers de `dir` à la liste attendue (`?` facultatif, `*` motif) ;
/// renvoie la liste des écarts.
pub fn check_layout(dir: &Path, expected: &str) -> Vec<String> {
    let files = files_under(dir);
    let mut problems = Vec::new();
    let mut covered = BTreeSet::new();
    for line in expected.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (pattern, optional) = match line.strip_suffix('?') {
            Some(p) => (p, true),
            None => (line, false),
        };
        let found: Vec<&String> = files.iter().filter(|f| matches(pattern, f)).collect();
        if found.is_empty() && !optional {
            problems.push(format!("absent : {pattern}"));
        }
        covered.extend(found);
    }
    for file in files.iter().filter(|f| !covered.contains(f)) {
        problems.push(format!("inattendu : {file}"));
    }
    problems
}

fn layout(name: &str) -> Result<String, String> {
    let path = crate::root().join("xtask").join("data").join(name);
    fs::read_to_string(&path).map_err(|e| format!("{} : {e}", path.display()))
}

/// Ressources communes, aux chemins de la structure installée (Windows).
fn resources(root: &Path, third_party: &Path) -> Vec<(PathBuf, String)> {
    let mut out = vec![
        (
            root.join("assets/install/settings.default.yaml"),
            "config/settings.default.yaml".to_owned(),
        ),
        (root.join("LICENSE-MIT"), "licenses/LICENSE-MIT".to_owned()),
        (
            root.join("LICENSE-APACHE"),
            "licenses/LICENSE-APACHE".to_owned(),
        ),
        (root.join("NOTICE"), "licenses/NOTICE".to_owned()),
        (
            third_party.to_owned(),
            "licenses/THIRD-PARTY.txt".to_owned(),
        ),
    ];
    for schema in files_under(&root.join("schemas")) {
        out.push((
            root.join("schemas").join(&schema),
            format!("schemas/{schema}"),
        ));
    }
    out
}

/// Copie portable (Windows) ou arborescence du tar.gz (Linux).
fn stage(root: &Path, staging: &Path, exe: &Path, cli: &Path, third_party: &Path) -> crate::Result {
    let _ = fs::remove_dir_all(staging);
    fs::create_dir_all(staging).map_err(|e| format!("staging : {e}"))?;
    if cfg!(windows) {
        copy(exe, &staging.join("u-fetch.exe"))?;
        copy(cli, &staging.join("ufetch.exe"))?;
        for (from, to) in resources(root, third_party) {
            copy(&from, &staging.join(to))?;
        }
        fs::write(
            staging.join("portable"),
            "Copie portable : les données sont rangées dans le dossier data\\ de l'application.\n",
        )
        .map_err(|e| format!("marqueur portable : {e}"))?;
    } else {
        copy(exe, &staging.join("bin/u-fetch"))?;
        copy(cli, &staging.join("bin/ufetch"))?;
        for (from, to) in resources(root, third_party) {
            let to = if let Some(rest) = to.strip_prefix("licenses/") {
                format!("share/doc/u-fetch/{rest}")
            } else if to == "config/settings.default.yaml" {
                "etc/u-fetch/settings.yaml".to_owned()
            } else {
                format!("share/u-fetch/{to}")
            };
            copy(&from, &staging.join(to))?;
        }
    }
    Ok(())
}

/// Interface web, embarquée dans `ufetch` pour `ufetch serve`.
fn build_web(root: &Path) -> crate::Result {
    println!("package : build de la version web");
    if !root.join("assets/generated/pwa/icon-192.png").is_file() {
        crate::icons()?;
    }
    crate::web_core::web_core()?;
    crate::run_status("yarn", &["web:build"])
}

/// Binaire `ufetch` de cette plateforme (profil `release-cli`), statique sous Linux.
fn build_cli(root: &Path, skip_build: bool) -> Result<PathBuf, String> {
    let mut args = vec!["build", "--profile", PROFILE, "-p", "ufetch"];
    let mut dir =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    if !cfg!(windows) {
        args.extend(["--target", MUSL]);
        dir.push(MUSL);
    }
    if !skip_build {
        build_web(root)?;
        println!("package : build de ufetch");
        crate::run_status("cargo", &args)?;
    }
    let exe = dir
        .join(PROFILE)
        .join(format!("ufetch{}", std::env::consts::EXE_SUFFIX));
    if exe.is_file() {
        Ok(exe)
    } else {
        Err(format!("{} introuvable", exe.display()))
    }
}

/// `ufetch` pour Linux, construit dans un conteneur et copié dans `target/package`.
fn docker_cli(root: &Path) -> Result<PathBuf, String> {
    build_web(root)?;
    println!("package : build de ufetch dans un conteneur");
    let out = root.join("target").join("package").join("musl");
    crate::run_status(
        "docker",
        &[
            "build",
            "--file",
            "apps/cli/Dockerfile",
            "--target",
            "export",
            "--output",
            &out.to_string_lossy(),
            ".",
        ],
    )?;
    Ok(out.join("ufetch"))
}

/// Archive du CLI seul : le binaire, le schéma des profils et les licences.
fn cli_archive(
    root: &Path,
    output: &Path,
    exe: &Path,
    third_party: &Path,
) -> Result<PathBuf, String> {
    let windows = exe.extension().is_some_and(|ext| ext == "exe");
    let staging =
        root.join("target")
            .join("package")
            .join(if windows { "cli-windows" } else { "cli-linux" });
    let _ = fs::remove_dir_all(&staging);
    copy(exe, &staging.join(exe.file_name().unwrap_or_default()))?;
    copy(
        &root.join("schemas/profile.schema.json"),
        &staging.join("profile.schema.json"),
    )?;
    for name in ["LICENSE-MIT", "LICENSE-APACHE", "NOTICE"] {
        copy(&root.join(name), &staging.join("licenses").join(name))?;
    }
    copy(third_party, &staging.join("licenses/THIRD-PARTY.txt"))?;
    let expected = format!(
        "{}\nprofile.schema.json\nlicenses/*\n",
        if windows { "ufetch.exe" } else { "ufetch" }
    );
    let problems = check_layout(&staging, &expected);
    if !problems.is_empty() {
        return Err(format!("archive du CLI :\n  {}", problems.join("\n  ")));
    }
    let archive = output.join(cli_name(env!("CARGO_PKG_VERSION"), windows));
    archive_dir(&staging, &archive)?;
    Ok(archive)
}

/// Zip ou tar.gz du contenu de `dir`, selon l'extension de `archive`.
fn archive_dir(dir: &Path, archive: &Path) -> crate::Result {
    let _ = fs::remove_file(archive);
    let zip = archive.extension().is_some_and(|ext| ext == "zip");
    // Le `tar` de Windows (bsdtar) sait écrire un zip ; celui de Git Bash, non.
    let tar = match std::env::var_os("SystemRoot") {
        Some(system) if cfg!(windows) => Path::new(&system).join("System32").join("tar.exe"),
        _ => PathBuf::from("tar"),
    };
    let status = Command::new(tar)
        .args(if zip { ["-a", "-cf"] } else { ["-z", "-cf"] })
        .arg(archive)
        .arg("-C")
        .arg(dir)
        .arg(".")
        .status()
        .map_err(|e| format!("tar : {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} : archive échouée", archive.display()))
    }
}

/// `SHA256SUMS` de tous les paquets présents dans `output`.
fn checksums(output: &Path) -> crate::Result {
    let mut names: Vec<String> = fs::read_dir(output)
        .map_err(|e| format!("dist : {e}"))?
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "SHA256SUMS")
        .collect();
    names.sort();
    let mut sums = String::new();
    for name in names {
        let bytes = fs::read(output.join(&name)).map_err(|e| format!("lecture : {e}"))?;
        sums.push_str(&format!("{}  {name}\n", hex_sha256(&bytes)));
        println!("package : {name} ({} octets)", bytes.len());
    }
    fs::write(output.join("SHA256SUMS"), &sums).map_err(|e| format!("SHA256SUMS : {e}"))
}

/// Remplace le contenu de `target` par celui de `staging`, sauf `data/` : les
/// données de l'utilisateur d'une copie portable déjà lancée.
fn refresh(staging: &Path, target: &Path) -> crate::Result {
    fs::create_dir_all(target).map_err(|e| format!("{} : {e}", target.display()))?;
    // Tout ou rien : un programme ouvert ne se remplace pas, et une copie portable à
    // moitié vidée perdrait son marqueur, donc ses données.
    for file in files_under(staging) {
        let path = target.join(&file);
        if path.is_file() {
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .map_err(|e| format!("{} : {e} (application ouverte ?)", path.display()))?;
        }
    }
    for entry in fs::read_dir(target).map_err(|e| format!("{} : {e}", target.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.file_name().is_some_and(|name| name == "data") {
            continue;
        }
        let removed = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        removed.map_err(|e| format!("{} : {e} (application ouverte ?)", path.display()))?;
    }
    for file in files_under(staging) {
        copy(&staging.join(&file), &target.join(&file))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests d'installation (Windows)

/// Clé de désinstallation d'une installation par utilisateur existante.
fn existing_install() -> bool {
    Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\u-fetch",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn elevated() -> bool {
    Command::new("net")
        .arg("session")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Lance l'app installée et attend `UF_UI_READY` (60 s au plus).
fn launch(exe: &Path) -> crate::Result {
    let mut child = Command::new(exe)
        .env("UF_BENCH", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("lancement de {} : {e}", exe.display()))?;
    let stdout = child.stdout.take().ok_or("sortie standard indisponible")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains("UF_UI_READY") {
                let _ = tx.send(());
                return;
            }
        }
    });
    let ready = rx.recv_timeout(Duration::from_secs(60)).is_ok();
    let _ = child.kill();
    let _ = child.wait();
    if ready {
        Ok(())
    } else {
        Err(format!("{} : UF_UI_READY non reçu en 60 s", exe.display()))
    }
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) -> crate::Result {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(120) {
        if done() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(format!("{what} : délai dépassé"))
}

/// Installation silencieuse par utilisateur dans un dossier temporaire, structure,
/// lancement, désinstallation ; les données de l'utilisateur restent en place.
fn test_nsis(setup: &Path) -> crate::Result {
    if existing_install() || start_menu_shortcut().is_some_and(|l| l.exists()) {
        return Err(
            "u-fetch est déjà installé pour cet utilisateur : test NSIS refusé (il le remplacerait)"
                .into(),
        );
    }
    // Chemin long (pas `WORKST~1` de %TEMP%) : le désinstalleur compare la cible
    // des raccourcis au dossier d'installation.
    let dir = crate::root()
        .join("target")
        .join("package")
        .join("install-test");
    let _ = fs::remove_dir_all(&dir);
    let data = dirs_data();
    let data_before = data.as_ref().is_some_and(|d| d.exists());
    let status = Command::new(setup)
        .arg("/S")
        .arg(format!("/D={}", dir.display()))
        .status()
        .map_err(|e| format!("installeur : {e}"))?;
    if !status.success() {
        return Err(format!("installation silencieuse : {status}"));
    }
    wait_until("installation", || dir.join("u-fetch.exe").is_file())?;
    let problems = check_layout(&dir, &layout("install-layout-windows.txt")?);
    let launched = launch(&dir.join("u-fetch.exe"));
    let uninstall = Command::new(dir.join("uninstall.exe"))
        .arg("/S")
        .status()
        .map_err(|e| format!("désinstallation : {e}"))?;
    if !uninstall.success() {
        return Err(format!("désinstallation silencieuse : {uninstall}"));
    }
    wait_until("désinstallation", || !dir.join("u-fetch.exe").exists())?;
    if !problems.is_empty() {
        return Err(format!(
            "structure installée :\n  {}",
            problems.join("\n  ")
        ));
    }
    launched?;
    // Le désinstalleur rend la main avant d'avoir fini, et retire ceux-ci en dernier.
    wait_until("retrait de la clé de désinstallation", || {
        !existing_install()
    })?;
    wait_until("retrait du raccourci du menu Démarrer", || {
        !start_menu_shortcut().is_some_and(|l| l.exists())
    })?;
    if data_before && !data.as_ref().is_some_and(|d| d.exists()) {
        return Err("la désinstallation a supprimé les données de l'utilisateur".into());
    }
    let _ = fs::remove_dir_all(&dir);
    println!("package --test : NSIS installé, structure conforme, app lancée, désinstallé");
    Ok(())
}

/// Raccourci du menu Démarrer d'une installation par utilisateur.
fn start_menu_shortcut() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs\u-fetch.lnk"))
}

/// `%LOCALAPPDATA%\u-fetch` (base globale), pour vérifier qu'il survit.
fn dirs_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("u-fetch"))
}

fn test_msi(msi: &Path) -> crate::Result {
    if !elevated() {
        println!(
            "package --test : MSI non testé (installation par machine : droits administrateur requis)"
        );
        return Ok(());
    }
    let dir = crate::root()
        .join("target")
        .join("package")
        .join("msi-test");
    let log = std::env::temp_dir().join("u-fetch-msi-test.log");
    let status = Command::new("msiexec")
        .arg("/i")
        .arg(msi)
        .args(["/qn", "/l*v"])
        .arg(&log)
        .arg(format!("INSTALLDIR={}", dir.display()))
        .status()
        .map_err(|e| format!("msiexec : {e}"))?;
    if !status.success() {
        return Err(format!(
            "msiexec /i : {status} (journal : {})",
            log.display()
        ));
    }
    let mut expected = layout("install-layout-windows.txt")?;
    // Pas de programme de désinstallation : un raccourci vers `msiexec`.
    expected = expected.replace("uninstall.exe\n", "Uninstall u-fetch.lnk\n");
    let problems = check_layout(&dir, &expected);
    let launched = launch(&dir.join("u-fetch.exe"));
    let status = Command::new("msiexec")
        .arg("/x")
        .arg(msi)
        .arg("/qn")
        .status()
        .map_err(|e| format!("msiexec /x : {e}"))?;
    if !status.success() {
        return Err(format!("msiexec /x : {status}"));
    }
    if !problems.is_empty() {
        return Err(format!("structure MSI :\n  {}", problems.join("\n  ")));
    }
    launched?;
    println!("package --test : MSI installé, structure conforme, app lancée, désinstallé");
    Ok(())
}

/// Essaie les installeurs de `output`.
fn test_installers(output: &Path) -> crate::Result {
    if !cfg!(windows) {
        println!("package --test : deb et rpm s'essaient avec deploy/test-install.sh");
        return Ok(());
    }
    let version = env!("CARGO_PKG_VERSION");
    // Le MSI d'abord : le désinstalleur NSIS laisse son dossier dans le registre
    // (HKCU\Software\u-fetch\u-fetch), et le MSI le préfère à `INSTALLDIR`.
    test_msi(&output.join(msi_name(version)))?;
    test_nsis(&output.join(setup_name(version)))
}

// ---------------------------------------------------------------------------

/// Dossier de l'application dans `dist` : copie portable (Windows) ou contenu du tar.gz.
pub fn portable_dir() -> PathBuf {
    let name = if cfg!(windows) { "portable" } else { "u-fetch" };
    let version = env!("CARGO_PKG_VERSION");
    crate::root().join("dist").join(version).join(name)
}

/// Point d'entrée `cargo xtask package`.
pub fn package(args: &[String]) -> crate::Result {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let test = args.iter().any(|a| a == "--test");
    let skip_build = args.iter().any(|a| a == "--skip-build");
    let root = crate::root();
    let version = env!("CARGO_PKG_VERSION");
    let output = root.join("dist").join(version);
    if args.iter().any(|a| a == "--test-only") {
        return test_installers(&output);
    }
    fs::create_dir_all(&output).map_err(|e| format!("dist : {e}"))?;

    let third_party = third_party(&root)?;
    if args.iter().any(|a| a == "--docker") {
        cli_archive(&root, &output, &docker_cli(&root)?, &third_party)?;
        return checksums(&output);
    }
    let cli = build_cli(&root, skip_build)?;
    cli_archive(&root, &output, &cli, &third_party)?;
    if args.iter().any(|a| a == "--cli") {
        return checksums(&output);
    }
    // Version web à héberger soi-même. Un seul système l'écrit : elle est la même
    // partout, et le `tar` de Linux ne fait pas de zip.
    if cfg!(windows) {
        archive_dir(&root.join("apps/web/dist"), &output.join(web_name(version)))?;
    }
    if !skip_build {
        if !root.join("assets/generated/nsis/header.bmp").is_file() {
            crate::icons()?;
        }
        println!("package : build de l'UI et des installeurs");
        let status = super::command(
            "yarn",
            &[
                "workspace".into(),
                "@u-fetch/desktop".into(),
                "build".into(),
            ],
        )
        .status()
        .map_err(|e| format!("yarn build : {e}"))?;
        if !status.success() {
            return Err("build UI échoué".to_owned());
        }
        // `ufetch` accompagne l'application installée.
        let source = format!("../../../{}", relative(&root, &cli));
        let with_cli = if cfg!(windows) {
            serde_json::json!({ "bundle": { "resources": { source: "ufetch.exe" } } })
        } else {
            serde_json::json!({ "bundle": { "linux": {
                "deb": { "files": { "/usr/bin/ufetch": source } },
                "rpm": { "files": { "/usr/bin/ufetch": source } },
            } } })
        };
        let mut tauri_args: Vec<String> = vec![
            "tauri".into(),
            "build".into(),
            "--config".into(),
            RELEASE_CONFIG.into(),
            "--config".into(),
            with_cli.to_string(),
            "--bundles".into(),
        ];
        if cfg!(windows) {
            tauri_args.extend(["nsis".into(), "msi".into()]);
        } else {
            tauri_args.extend(["deb".into(), "rpm".into(), "appimage".into()]);
        }
        // Même profil que `ufetch` : LTO et symboles retirés, deux fois plus petit.
        tauri_args.extend(["--".into(), "--profile".into(), PROFILE.into()]);
        let status = super::command("yarn", &tauri_args)
            .status()
            .map_err(|e| format!("tauri build : {e}"))?;
        if !status.success() {
            return Err("tauri build échoué".to_owned());
        }
    }

    // Binaire le plus récent (`mainBinaryName` : u-fetch ; ancien nom : uf-desktop).
    let exe = ["u-fetch.exe", "uf-desktop.exe", "u-fetch", "uf-desktop"]
        .iter()
        .map(|name| root.join("target").join(PROFILE).join(name))
        .filter(|path| path.is_file())
        .max_by_key(|path| fs::metadata(path).and_then(|m| m.modified()).ok())
        .ok_or_else(|| {
            format!("binaire introuvable sous target/{PROFILE} (lancer sans --skip-build ?)")
        })?;

    // Assemblé hors de `dist` : la copie portable qui s'y trouve a pu servir, et ses
    // données ne doivent être ni effacées ni embarquées dans l'archive.
    let target = portable_dir();
    let staging = root
        .join("target")
        .join("package")
        .join(target.file_name().unwrap());
    stage(&root, &staging, &exe, &cli, &third_party)?;
    let problems = check_layout(
        &staging,
        &layout(if cfg!(windows) {
            "install-layout-windows-portable.txt"
        } else {
            "install-layout-linux.txt"
        })?,
    );
    if !problems.is_empty() {
        return Err(format!(
            "structure de l'archive :\n  {}",
            problems.join("\n  ")
        ));
    }
    refresh(&staging, &target)?;
    let archive = output.join(artifact_name(version));
    archive_dir(&staging, &archive)?;

    let bundle = root.join("target").join(PROFILE).join("bundle");
    let installers: Vec<(&str, &str, String)> = if cfg!(windows) {
        vec![
            ("nsis", "setup.exe", setup_name(version)),
            ("msi", ".msi", msi_name(version)),
        ]
    } else {
        vec![
            ("deb", ".deb", format!("u-fetch_{version}_amd64.deb")),
            ("rpm", ".rpm", format!("u-fetch-{version}.x86_64.rpm")),
            (
                "appimage",
                ".AppImage",
                format!("u-fetch-{version}-x86_64.AppImage"),
            ),
        ]
    };
    for (subdir, suffix, name) in installers {
        let source = find_with_suffix(&bundle.join(subdir), suffix).ok_or_else(|| {
            format!("installeur introuvable dans target/{PROFILE}/bundle/{subdir}")
        })?;
        let size = fs::metadata(&source).map_err(|e| e.to_string())?.len();
        let max = match subdir {
            "msi" => MAX_MSI,
            "deb" | "rpm" => MAX_LINUX,
            "appimage" => MAX_APPIMAGE,
            _ => MAX_INSTALLER,
        };
        if size > max {
            return Err(format!("{name} : {size} octets, plus de {} Mo", max >> 20));
        }
        copy(&source, &output.join(name))?;
    }

    checksums(&output)?;
    if cfg!(windows) {
        crate::demo::install(&target)?;
    }

    if test {
        test_installers(&output)?;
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

    #[test]
    fn layout_check_reports_missing_extra_and_accepts_optional_and_patterns() {
        let dir = std::env::temp_dir().join(format!("uf-layout-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for file in [
            "app.exe",
            "schemas/a.schema.json",
            "schemas/b.schema.json",
            "extra.txt",
        ] {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let expected = "# commentaire\napp.exe\ncli.exe?\nschemas/*.schema.json\nlicenses/NOTICE\n";
        assert_eq!(
            check_layout(&dir, expected),
            ["absent : licenses/NOTICE", "inattendu : extra.txt"]
        );
        assert!(matches("schemas/*.schema.json", "schemas/x.schema.json"));
        assert!(!matches(
            "schemas/*.schema.json",
            "schemas/sub/x.schema.json"
        ));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn staged_portable_copy_matches_its_layout() {
        let root = crate::root();
        let dir = std::env::temp_dir().join(format!("uf-stage-{}", std::process::id()));
        let exe = dir.join("fake-exe");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&exe, "").unwrap();
        let third = dir.join("THIRD-PARTY.txt");
        fs::write(&third, "").unwrap();
        let staging = dir.join("staging");
        stage(&root, &staging, &exe, &exe, &third).unwrap();
        let name = if cfg!(windows) {
            "install-layout-windows-portable.txt"
        } else {
            "install-layout-linux.txt"
        };
        assert_eq!(
            check_layout(&staging, &layout(name).unwrap()),
            Vec::<String>::new()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refreshing_the_portable_copy_keeps_its_data() {
        let dir = std::env::temp_dir().join(format!("uf-refresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (staging, target) = (dir.join("staging"), dir.join("portable"));
        for (path, text) in [
            (staging.join("u-fetch.exe"), "neuf"),
            (staging.join("schemas/a.json"), "neuf"),
            (target.join("u-fetch.exe"), "ancien"),
            (target.join("schemas/retire.json"), "ancien"),
            (target.join("data/global.db"), "données"),
        ] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        // Un fichier retenu, comme un programme ouvert : rien n'est touché.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            let held = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(target.join("u-fetch.exe"))
                .unwrap();
            assert!(refresh(&staging, &target).is_err());
            assert!(target.join("schemas/retire.json").is_file());
            drop(held);
        }
        refresh(&staging, &target).unwrap();
        assert_eq!(
            files_under(&target).into_iter().collect::<Vec<_>>(),
            ["data/global.db", "schemas/a.json", "u-fetch.exe"]
        );
        assert_eq!(
            fs::read_to_string(target.join("u-fetch.exe")).unwrap(),
            "neuf"
        );
        assert_eq!(
            fs::read_to_string(target.join("data/global.db")).unwrap(),
            "données"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn install_settings_layer_is_valid_yaml() {
        let text =
            fs::read_to_string(crate::root().join("assets/install/settings.default.yaml")).unwrap();
        let doc = uf_store::yaml::parse(&text).unwrap();
        assert_eq!(
            doc.root,
            uf_model::node::Node::Map(uf_model::node::Map::new())
        );
    }
}
