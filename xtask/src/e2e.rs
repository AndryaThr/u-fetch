//! `cargo xtask e2e` : tests qui exigent un outil téléchargé ou un service en
//! conteneur, donc hors de `check` : parité avec Newman (plans 30, 33 et 35), version
//! web dans un navigateur sans fenêtre (plans 66 à 68), application de bureau (plan 65),
//! puis NTLM et Negotiate contre `tests/samba` (plan 28). `--newman`, `--web` ou
//! `--desktop` : cette partie seule.

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::{Result, command, require_tool, root, run_status};

const IMAGE: &str = "ufetch-samba";
/// Tests de `crates/uf-exec/tests/samba.rs`, ignorés sans le conteneur.
const TESTS: &[&str] = &[
    "test",
    "-p",
    "uf-exec",
    "--test",
    "samba",
    "--",
    "--ignored",
];

/// Conteneur supprimé à la fin, même si un test échoue.
struct Container(String);

impl Drop for Container {
    fn drop(&mut self) {
        let _ = docker(&["rm", "--force", &self.0]);
    }
}

/// Version comparée : les écarts trouvés dépendent d'elle.
const NEWMAN: &str = "newman@6.2.3";

/// Installe Newman dans `target/`, puis compare les requêtes reçues.
fn newman() -> Result {
    println!("cargo xtask e2e : parité avec Newman");
    let dir = root().join("target/e2e/newman");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("package.json"), "{\"private\":true}").map_err(|e| e.to_string())?;
    let prefix = dir.display().to_string();
    run_status(
        "npm",
        &[
            "install",
            "--prefix",
            &prefix,
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            NEWMAN,
        ],
    )?;
    let status = command("cargo", &[])
        .args([
            "test",
            "-p",
            "ufetch",
            "--test",
            "newman",
            "--",
            "--ignored",
        ])
        .env(
            "UFETCH_NEWMAN",
            dir.join("node_modules/newman/bin/newman.js"),
        )
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("les requêtes diffèrent de celles de Newman".into())
    }
}

/// Version web : construite, puis parcourue dans Chrome, Edge ou Chromium.
fn web() -> Result {
    println!("cargo xtask e2e : version web");
    crate::web_core::web_core()?;
    crate::web_core::test_scripts()?;
    run_status("yarn", &["web:build"])?;
    run_status("cargo", &["build", "-p", "ufetch"])?;
    run_status("yarn", &["workspace", "@u-fetch/web", "e2e"])
}

/// Application de bureau : construite, puis parcourue sans se montrer. Sous Linux,
/// aussi sans réseau (`offline.sh`) ; il faut `xvfb-run` et `WebKitWebDriver`.
fn desktop() -> Result {
    println!("cargo xtask e2e : application de bureau");
    crate::build_desktop()?;
    let test = "apps/desktop/e2e/desktop.test.mjs";
    let mut run = if cfg!(windows) {
        crate::unseen("node", &["--test".to_owned(), test.to_owned()])
    } else {
        let args = ["apps/desktop/e2e/offline.sh", "node", "--test", test];
        command("sh", &args.map(str::to_owned))
    };
    let status = run.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("échec du parcours de l'application de bureau".into())
    }
}

pub fn e2e(only: Option<&str>) -> Result {
    match only {
        Some("--newman") => return newman(),
        Some("--web") => return web(),
        Some("--desktop") => return desktop(),
        Some(other) => return Err(format!("option inconnue : {other}")),
        None => {}
    }
    newman()?;
    web()?;
    desktop()?;
    require_tool("docker", &["version"], "Docker, puis démarrer son moteur")?;
    println!("cargo xtask e2e : domaine Samba");
    // Compilés avant de démarrer le conteneur, qui n'attend ainsi personne.
    run_status(
        "cargo",
        &["test", "-p", "uf-exec", "--test", "samba", "--no-run"],
    )?;
    docker(&["build", "--quiet", "--tag", IMAGE, "tests/samba"])?;
    let id = docker(&[
        "run",
        "--detach",
        "--rm",
        "--publish",
        "127.0.0.1::8080",
        IMAGE,
    ])?;
    let container = Container(id);
    let id = container.0.as_str();
    let start = Instant::now();
    while docker(&["exec", id, "test", "-f", "/run/ready"]).is_err() {
        if start.elapsed() > Duration::from_secs(60) {
            let logs = docker(&["logs", "--tail", "40", id]).unwrap_or_default();
            return Err(format!("le domaine Samba ne démarre pas :\n{logs}"));
        }
        sleep(Duration::from_millis(300));
    }
    let address = docker(&["port", id, "8080/tcp"])?;
    let port = address
        .rsplit(':')
        .next()
        .ok_or("port du conteneur introuvable")?;
    // Negotiate sous Linux : l'identité vient des tickets obtenus par le conteneur.
    let dir = root().join("target/e2e");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tickets = dir.join("ada.ccache").display().to_string();
    docker(&["cp", &format!("{id}:/tmp/ada.ccache"), &tickets])?;
    let status = command("cargo", &[])
        .args(TESTS)
        // `localhost`, et non 127.0.0.1 : le ticket est pour HTTP/localhost.
        .env("UFETCH_SAMBA_URL", format!("http://localhost:{port}"))
        .env("KRB5_CONFIG", root().join("tests/samba/krb5.conf"))
        .env("KRB5CCNAME", format!("FILE:{tickets}"))
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("échec des tests contre le domaine Samba".into())
    }
}

/// Sortie standard de `docker <args>`, sans espaces autour.
fn docker(args: &[&str]) -> std::result::Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let out = command("docker", &args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(format!(
            "docker {} : {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}
