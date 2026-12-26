//! Commandes locales de vérification et d'outillage : `cargo xtask <commande>`.
//!
//! La CI (`.github/workflows/`) se contente d'appeler ces mêmes commandes.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};
use std::time::Instant;
use std::{env, fs, thread};

mod bench;
mod contrast;
mod demo;
mod e2e;
mod i18n;
mod icons;
mod offline;
mod package;
mod tokens;
mod web_core;

/// Crates du cœur portable : elles doivent compiler en `wasm32-unknown-unknown` (version web).
const PORTABLE_CRATES: &[&str] = &[
    "uf-model",
    "uf-store",
    "uf-vars",
    "uf-convert",
    "uf-runner",
    "uf-proto",
    "uf-soap",
];

const USAGE: &str = "\
usage : cargo xtask <commande>

  check     format, lint, tests, portabilité wasm, licences et audits (Rust et TS)
  gen       régénère les fichiers dérivés de Rust (bindings TypeScript, JSON Schemas)
  bench     bancs de performance comparés à la référence (--only <nom>, --save-baseline)
  e2e       parité avec Newman, version web, puis NTLM et Negotiate contre un domaine Samba
            (Docker requis ; --newman : Newman seul)
  licenses  liste des composants tiers et de leurs licences, livrée et publiée sur le site
  icons     génère icônes et images (ICO, PNG, BMP, favicon, PWA) depuis assets/*.svg
  web-core  construit le cœur WASM de la version web (wasi-sdk requis)
            --test : ses suites de scripts, avec wasmtime
  package [--test] [--cli] [--docker]  construit les paquets et leurs SHA256 (--cli : le CLI seul)
  demo      ajoute les collections de démonstration à la copie portable de dist
  fuzz [s]  campagne de fuzzing des parseurs (60 s par défaut)
  hooks     installe les hooks git facultatifs (pre-commit, pre-push)";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check") => check(),
        Some("gen") => generate(),
        Some("bench") => bench(&args[1..]),
        Some("e2e") => e2e::e2e(args.get(1).map(String::as_str)),
        Some("icons") => icons(),
        Some("web-core") => web_core::web_core(),
        Some("package") => package::package(&args[1..]),
        Some("licenses") => {
            package::third_party(&root()).map(|path| println!("{}", path.display()))
        }
        Some("demo") => demo::install(&package::portable_dir()),
        Some("fuzz") => fuzz(args.get(1).map(String::as_str)),
        Some("hooks") => hooks(),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("\nerreur : {message}");
            ExitCode::FAILURE
        }
    }
}

type Result<T = ()> = std::result::Result<T, String>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask est dans le workspace")
        .to_path_buf()
}

/// Une étape de vérification : un libellé et une commande.
struct Step {
    label: String,
    program: &'static str,
    args: Vec<String>,
    envs: Vec<(&'static str, &'static str)>,
}

fn step(label: &str, program: &'static str, args: &[&str]) -> Step {
    Step {
        label: label.to_owned(),
        program,
        args: args.iter().map(|a| a.to_string()).collect(),
        envs: Vec::new(),
    }
}

fn command(program: &str, args: &[String]) -> Command {
    // Sous Windows, npm et yarn sont des scripts `.cmd` que `Command` ne résout pas seul.
    let mut cmd = if cfg!(windows) && matches!(program, "npm" | "yarn") {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", program]);
        cmd
    } else {
        Command::new(program)
    };
    cmd.args(args).current_dir(root());
    cmd
}

fn run_captured(step: &Step) -> std::io::Result<Output> {
    let mut cmd = command(step.program, &step.args);
    cmd.envs(step.envs.iter().copied());
    cmd.output()
}

/// Exécute les étapes l'une après l'autre ; s'arrête à la première qui échoue.
/// Renvoie le libellé et la sortie de l'étape en échec.
fn run_lane(steps: &[Step]) -> std::result::Result<(), (String, String)> {
    for step in steps {
        let start = Instant::now();
        let output = run_captured(step).map_err(|e| {
            (
                step.label.clone(),
                format!("impossible de lancer `{}` : {e}", step.program),
            )
        })?;
        let secs = start.elapsed().as_secs_f32();
        if output.status.success() {
            println!("  ok    {:<44} {secs:>6.1} s", step.label);
        } else {
            println!("  ÉCHEC {:<44} {secs:>6.1} s", step.label);
            let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
            log.push_str(&String::from_utf8_lossy(&output.stderr));
            return Err((step.label.clone(), log));
        }
    }
    Ok(())
}

fn check() -> Result {
    require_tool(
        "cargo",
        &["deny", "--version"],
        "cargo install cargo-deny --locked",
    )?;
    require_tool("yarn", &["--version"], "corepack enable")?;

    let mut wasm = vec!["check", "--target", "wasm32-unknown-unknown"];
    for krate in PORTABLE_CRATES {
        wasm.extend(["-p", krate]);
    }

    // Deux files indépendantes lancées en parallèle : Rust (verrou partagé sur
    // `target/`) et TypeScript.
    let rust = vec![
        step("cargo fmt --check", "cargo", &["fmt", "--all", "--check"]),
        step(
            "cargo clippy -D warnings",
            "cargo",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--",
                "-D",
                "warnings",
            ],
        ),
        step(
            "cargo test (dont fichiers générés à jour)",
            "cargo",
            &["test", "--workspace"],
        ),
        step("cœur portable en wasm32", "cargo", &wasm),
        step(
            "cargo deny (licences, avis de sécurité)",
            "cargo",
            &["deny", "--log-level", "error", "check"],
        ),
    ];
    let ts = vec![
        step(
            "yarn install --immutable",
            "yarn",
            &["install", "--immutable"],
        ),
        // Importé par la version web : sans lui, ni `tsc` ni Vite ne passent.
        step(
            "cœur pour navigateur (wasm)",
            "cargo",
            &["xtask", "web-core"],
        ),
        step("oxlint + prettier", "yarn", &["lint"]),
        step("tsc", "yarn", &["typecheck"]),
        step("vitest", "yarn", &["test"]),
        step(
            "build de l'UI desktop (vite)",
            "yarn",
            &["workspace", "@u-fetch/desktop", "build"],
        ),
        step("build de la version web (vite)", "yarn", &["web:build"]),
        step(
            "site de documentation (docs:build)",
            "yarn",
            &["docs:build"],
        ),
        step(
            "backend de test (node --test)",
            "node",
            &["--test", "tests/server/test/*.test.js"],
        ),
    ];
    // À part : un avis publié sur npm ne doit masquer aucun autre contrôle.
    let audit = [step(
        "yarn npm audit",
        "yarn",
        &[
            "npm",
            "audit",
            "--all",
            "--recursive",
            "--severity",
            "moderate",
        ],
    )];

    println!("cargo xtask check");
    let start = Instant::now();
    let (rust, ts, audit) = thread::scope(|s| {
        let ts = s.spawn(|| run_lane(&ts));
        let audit = s.spawn(|| run_lane(&audit));
        let rust = run_lane(&rust);
        (
            rust,
            ts.join().expect("file TypeScript"),
            audit.join().expect("audit npm"),
        )
    });
    let i18n = check_i18n();
    let contrast = check_contrast();
    // Le build de l'UI n'est à jour que si la file TypeScript a réussi.
    let offline = if ts.is_ok() { check_offline() } else { Ok(()) };
    let lazy = if ts.is_ok() {
        check_lazy_modules()
    } else {
        Ok(())
    };

    let failures: Vec<_> = [rust, ts, audit, i18n, contrast, offline, lazy]
        .into_iter()
        .filter_map(|r| r.err())
        .collect();
    for (label, log) in &failures {
        eprintln!("\n──── {label} ────\n{}", log.trim_end());
    }
    if failures.is_empty() {
        println!("tout est vert en {:.1} s", start.elapsed().as_secs_f32());
        Ok(())
    } else {
        let labels: Vec<_> = failures.iter().map(|(l, _)| l.as_str()).collect();
        Err(format!("échec : {}", labels.join(", ")))
    }
}

fn check_i18n() -> std::result::Result<(), (String, String)> {
    let label = "traductions (clés, textes en dur)";
    let (errors, warnings) = i18n::check(&root());
    for warning in &warnings {
        println!("  avert. {warning}");
    }
    if errors.is_empty() {
        println!("  ok    {label:<44}");
        Ok(())
    } else {
        println!("  ÉCHEC {label:<44}");
        Err((label.to_owned(), errors.join("\n")))
    }
}

fn check_contrast() -> std::result::Result<(), (String, String)> {
    let label = "contraste des schémas de couleurs (WCAG)";
    let failures = match contrast::load(&root().join("packages/ui/src/theme/schemes")) {
        Ok(schemes) => schemes
            .iter()
            .flat_map(|(id, scheme)| contrast::failures(id, scheme))
            .collect(),
        Err(e) => vec![e],
    };
    if failures.is_empty() {
        println!("  ok    {label:<44}");
        Ok(())
    } else {
        println!("  ÉCHEC {label:<44}");
        Err((label.to_owned(), failures.join("\n")))
    }
}

fn check_offline() -> std::result::Result<(), (String, String)> {
    let label = "UI hors ligne (aucune URL externe)";
    let found: Vec<String> = ["apps/desktop/dist", "apps/web/dist"]
        .iter()
        .flat_map(|dist| offline::external_urls(&root().join(dist)))
        .collect();
    if found.is_empty() {
        println!("  ok    {label:<44}");
        Ok(())
    } else {
        println!("  ÉCHEC {label:<44}");
        Err((label.to_owned(), found.join("\n")))
    }
}

/// Modules de l'UI chargés à la première utilisation, et chaînes qui leur sont
/// propres (gardées par la minification) : graphql-js (plan 20), journal des
/// sessions temps réel (plan 41).
const LAZY_MODULES: [(&str, &[&str]); 2] = [
    ("GraphQL", &["GraphQLNonNull", "Unexpected character: "]),
    ("temps réel", &["uf-rt-"]),
];

/// Ces modules sont absents du chunk d'entrée et des chunks préchargés par
/// `index.html`, et présents dans un chunk à part.
fn check_lazy_modules() -> std::result::Result<(), (String, String)> {
    let label = "modules chargés à la demande (bundle)";
    let dist = root().join("apps/desktop/dist");
    let result = (|| -> std::result::Result<(), String> {
        let html = std::fs::read_to_string(dist.join("index.html")).map_err(|e| e.to_string())?;
        // Scripts et modulepreload référencés par la page : chargés au démarrage.
        let eager: Vec<String> = html
            .split(['"', '\''])
            .filter(|part| part.starts_with("/assets/") && part.ends_with(".js"))
            .map(|part| part.trim_start_matches('/').to_owned())
            .collect();
        if eager.is_empty() {
            return Err("aucun script dans index.html".into());
        }
        let mut missing: Vec<&str> = LAZY_MODULES.iter().map(|(name, _)| *name).collect();
        for entry in std::fs::read_dir(dist.join("assets")).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("js") {
                continue;
            }
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let name = format!(
                "assets/{}",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
            );
            for (module, markers) in LAZY_MODULES {
                if !markers.iter().any(|marker| text.contains(marker)) {
                    continue;
                }
                if eager.contains(&name) {
                    return Err(format!(
                        "{name} est chargé au démarrage et contient le code {module}"
                    ));
                }
                missing.retain(|other| *other != module);
            }
        }
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "chunk introuvable dans dist/assets : {}",
                missing.join(", ")
            ))
        }
    })();
    match result {
        Ok(()) => {
            println!("  ok    {label:<44}");
            Ok(())
        }
        Err(message) => {
            println!("  ÉCHEC {label:<44}");
            Err((label.to_owned(), message))
        }
    }
}

fn require_tool(program: &str, args: &[&str], install: &str) -> Result {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    match command(program, &args).output() {
        Ok(out) if out.status.success() => Ok(()),
        _ => Err(format!(
            "`{program} {}` est introuvable ; l'installer avec : {install}",
            args.join(" ")
        )),
    }
}

/// Régénère les fichiers dérivés des types Rust : chaque test de fraîcheur
/// les réécrit quand `UF_UPDATE_GENERATED` est défini.
fn generate() -> Result {
    let args: Vec<String> = [
        "test",
        "-p",
        "uf-app",
        "--test",
        "bindings",
        "-p",
        "uf-model",
        "--test",
        "schemas",
        "-p",
        "ufetch",
        "--test",
        "generated",
    ]
    .iter()
    .map(|a| a.to_string())
    .collect();
    let status = command("cargo", &args)
        .env("UF_UPDATE_GENERATED", "1")
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("la génération a échoué".into());
    }
    // Bibliothèques du sandbox des scripts (plan 26) : un fichier autonome par
    // bibliothèque, commité dans crates/uf-script/js/dist et inclus par include_str!.
    let bundled = command("node", &["crates/uf-script/js/bundle.mjs".into()])
        .status()
        .map_err(|e| e.to_string())?;
    if !bundled.success() {
        return Err("le regroupement des bibliothèques de scripts a échoué".into());
    }
    // Pont des jetons de couleur vers Tailwind (plan 77, §7).
    let tokens = tokens::write(&root())?;
    println!(
        "régénérés : bindings TypeScript (packages/ui), schemas/*.schema.json, options du CLI et règles de secrets (apps/docs), bibliothèques de scripts (crates/uf-script/js/dist) et {} ({})",
        tokens::GENERATED,
        if tokens { "modifié" } else { "inchangé" }
    );
    Ok(())
}

fn run_status(program: &str, args: &[&str]) -> Result {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let status = command(program, &args)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("échec : {program} {}", args.join(" ")))
    }
}

/// `target/release/uf-desktop`, avec son interface.
fn build_desktop() -> Result {
    run_status("yarn", &["workspace", "@u-fetch/desktop", "build"])?;
    let build = ["build", "-q", "--release", "-p", "uf-desktop"];
    run_status(
        "cargo",
        &[&build[..], &["--features", "custom-protocol"]].concat(),
    )
}

/// Programme qui ouvre des fenêtres. Sous Windows, elles vont sur un bureau à part :
/// rien ne s'affiche et aucune ne prend le focus.
fn unseen(program: &str, args: &[String]) -> Command {
    if !cfg!(windows) {
        return command(program, args);
    }
    let line = std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .map(|arg| format!("\"{arg}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let powershell = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"];
    let script = "apps/desktop/e2e/hidden.ps1";
    let args = powershell.into_iter().chain([script, &line]);
    command("powershell", &args.map(str::to_owned).collect::<Vec<_>>())
}

fn run_measure(args: &[&str]) -> std::result::Result<bench::Measures, String> {
    let mut all = vec![
        "run",
        "-q",
        "--release",
        "-p",
        "uf-bench",
        "--bin",
        "measure",
        "--",
    ];
    all.extend(args);
    let all: Vec<String> = all.iter().map(|a| a.to_string()).collect();
    let mut run = if args.first() == Some(&"startup") {
        unseen("cargo", &all)
    } else {
        command("cargo", &all)
    };
    let out = run.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "measure {args:?} : {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(bench::parse_measure_lines(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

/// Icônes et images depuis les sources SVG (plan 08).
fn icons() -> Result {
    let root = root();
    let taglines = i18n::LANGUAGES
        .iter()
        .map(|lang| {
            let tagline = i18n::message(&root, lang, "app.ftl", "app-tagline")
                .ok_or_else(|| format!("locales/{lang}/app.ftl : clé app-tagline absente"))?;
            Ok((lang.to_string(), tagline))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut icons = icons::Icons::new(
        &root.join("assets"),
        &root.join("assets/generated"),
        &root.join("apps/desktop/src-tauri/icons"),
    );
    icons.generate(&taglines)?;
    println!("{} images générées et vérifiées", icons.count());
    Ok(())
}

/// Bancs de performance (plan 05).
fn bench(args: &[String]) -> Result {
    let options = bench::parse_args(args)?;
    let only = options.only.as_deref();
    let wants = |group: &str| only.is_none_or(|o| group.starts_with(o) || o.starts_with(group));

    let mut criterion = vec!["bench", "-p", "uf-bench", "--benches", "--"];
    if let Some(o) = only {
        criterion.push(o);
    }
    criterion.extend(["--warm-up-time", "1", "--measurement-time", "3"]);
    println!("cargo xtask bench : criterion");
    run_status("cargo", &criterion)?;
    let mut measures = bench::criterion_results(&root().join("target/criterion"), only);

    if wants("http") {
        println!("cargo xtask bench : libcurl contre curl (10 000 requêtes)");
        measures.extend(run_measure(&["http", "10000"])?);
    }
    const CORE: [&str; 9] = [
        "core", "tree", "history", "git", "body", "script", "send", "runner", "realtime",
    ];
    if CORE.iter().any(|group| wants(group)) {
        println!("cargo xtask bench : cœur");
        measures.extend(run_measure(&["core"])?);
    }
    if wants("startup") {
        println!("cargo xtask bench : démarrage de l'app (build release)");
        build_desktop()?;
        let exe = root()
            .join("target/release")
            .join(format!("uf-desktop{}", std::env::consts::EXE_SUFFIX));
        measures.extend(run_measure(&["startup", &exe.to_string_lossy(), "3"])?);
    }
    if wants("ui") {
        println!("cargo xtask bench : fluidité de l'app (build release)");
        build_desktop()?;
        let exe = format!("target/release/uf-desktop{}", std::env::consts::EXE_SUFFIX);
        let script = "apps/desktop/e2e/fluidity.mjs".to_owned();
        let out = unseen("node", &[script, exe])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        measures.extend(bench::parse_measure_lines(&String::from_utf8_lossy(
            &out.stdout,
        )));
    }
    if wants("cli") || wants("automation") || wants("mock") || wants("load") {
        println!("cargo xtask bench : ufetch (build release-cli)");
        run_status(
            "cargo",
            &["build", "-q", "--profile", "release-cli", "-p", "ufetch"],
        )?;
        let exe = root()
            .join("target/release-cli")
            .join(format!("ufetch{}", std::env::consts::EXE_SUFFIX));
        if wants("cli") || wants("automation") {
            measures.extend(run_measure(&["cli", &exe.to_string_lossy()])?);
        }
        if wants("mock") || wants("load") {
            let oha = std::process::Command::new("oha").arg("--version").output();
            let known = oha.is_ok_and(|out| out.status.success());
            for group in ["mock", "load"].into_iter().filter(|group| wants(group)) {
                if known {
                    println!("cargo xtask bench : {group} (avec oha)");
                    measures.extend(run_measure(&[group, &exe.to_string_lossy()])?);
                } else {
                    println!("cargo xtask bench : oha absent, mesures {group} ignorées");
                }
            }
        }
    }
    if measures.is_empty() {
        return Err(format!("aucune mesure pour {only:?}"));
    }
    bench::report(&root(), &measures, &options)
}

/// Fuzzing par mutation des parseurs (sans libFuzzer : Windows et Linux).
fn fuzz(seconds: Option<&str>) -> Result {
    let seconds = seconds.unwrap_or("60");
    if seconds.parse::<u64>().is_err() {
        return Err(format!("durée invalide : {seconds}"));
    }
    // Parseur YAML (uf-store), parseurs d'import (uf-convert, plan 22), XML, XSD et WSDL (uf-soap, plan 46).
    for package in ["uf-store", "uf-convert", "uf-soap"] {
        let args: Vec<String> = [
            "test",
            "--release",
            "-p",
            package,
            "--test",
            "fuzz",
            "--",
            "--ignored",
            "--nocapture",
        ]
        .iter()
        .map(|a| a.to_string())
        .collect();
        let status = command("cargo", &args)
            .env("UF_FUZZ_SECONDS", seconds)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!(
                "le fuzzing de {package} a trouvé une entrée fautive"
            ));
        }
    }
    Ok(())
}

const PRE_COMMIT: &str = "#!/bin/sh\n# Installé par `cargo xtask hooks`.\nset -e\ncargo fmt --all --check\nyarn lint\n# Le corpus de secrets doit rester juste (plan 38).\ncargo run --quiet -p ufetch -- scan tests/corpus/secrets/negatives >/dev/null\nif cargo run --quiet -p ufetch -- scan tests/corpus/secrets/positives >/dev/null; then\n  echo 'scan des secrets : le corpus positif n’est pas détecté' >&2\n  exit 1\nfi\n";

const PRE_PUSH: &str = "#!/bin/sh\n# Installé par `cargo xtask hooks`.\nset -e\ncargo xtask check\ncargo xtask bench\n";

fn hooks() -> Result {
    let out = command(
        "git",
        &["rev-parse".into(), "--git-path".into(), "hooks".into()],
    )
    .output()
    .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("pas de dépôt git".into());
    }
    let dir = root().join(String::from_utf8_lossy(&out.stdout).trim());
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (name, content) in [("pre-commit", PRE_COMMIT), ("pre-push", PRE_PUSH)] {
        let path = dir.join(name);
        fs::write(&path, content).map_err(|e| format!("{} : {e}", path.display()))?;
        make_executable(&path)?;
        println!("hook installé : {}", path.display());
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result {
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn translations_pass_the_check() {
        let (errors, _warnings) = super::i18n::check(&super::root());
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}
