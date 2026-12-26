//! `ufetch scan` (plan 38) : code de sortie, sortie machine, index git et hook.

mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::Cli;

const TOKEN: &str = "ghp_aB3dE7gH1jK5mN9pQ2rS6tU0vW4xY8zAbC3d";

fn collection(cli: &Cli) {
    cli.write("ufetch.yaml", "format: 1\nid: SHOP\nname: Shop\n");
    cli.write(
        "collection/leak.req.yaml",
        &format!(
            "format: 1\nid: R1\nname: Leak\nmethod: GET\nurl: https://api.example.test/\nheaders:\n  - name: Authorization\n    value: \"Bearer {TOKEN}\"\n"
        ),
    );
    cli.write(
        "collection/clean.req.yaml",
        "format: 1\nid: R2\nname: Clean\nmethod: GET\nurl: https://api.example.test/health\n",
    );
}

fn git(cli: &Cli, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(cli.work())
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git doit être installé pour ce test")
}

fn assert_ok(output: &Output, what: &str) {
    assert!(
        output.status.success(),
        "{what} : {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn scan_exits_one_and_hides_the_value_then_accepts_the_allowlist() {
    let cli = Cli::new();
    collection(&cli);

    let human = cli.run(&["scan", "collection"]).expect(1);
    assert!(
        !human.out.contains(TOKEN),
        "la valeur est affichée : {human:#?}"
    );
    assert!(
        !human.err.contains(TOKEN),
        "la valeur est affichée : {human:#?}"
    );
    assert!(human.out.contains("github-pat"), "{human:#?}");
    assert!(
        human.out.contains("collection/leak.req.yaml:8:20"),
        "{human:#?}"
    );

    let report = cli
        .run(&["scan", "collection", "--output-format", "json"])
        .expect(1)
        .json();
    let findings = report["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{report}");
    assert_eq!(findings[0]["rule"], "github-pat");
    assert_eq!(findings[0]["path"], "collection/leak.req.yaml");
    assert_eq!(findings[0]["line"], 8);
    assert_eq!(findings[0]["column"], 20);
    assert_eq!(findings[0]["fingerprint"].as_str().unwrap().len(), 64);
    assert_eq!(report["files"], 2);

    // Une note d'équipe est lue par tous : elle est cherchée comme le reste.
    cli.write(
        "notes/01JFQ40N0TE000000000000001.note.yaml",
        &format!("format: 1\nid: 01JFQ40N0TE000000000000001\ntext: \"essaie avec {TOKEN}\"\n"),
    );
    let noted = cli.run(&["scan", "notes"]).expect(1);
    assert!(noted.out.contains(".note.yaml:3:"), "{noted:#?}");

    // La même copie sans secret passe, et un fichier propre seul passe aussi.
    cli.run(&["scan", "collection/clean.req.yaml"]).expect(0);

    let fingerprint = findings[0]["fingerprint"].as_str().unwrap().to_owned();
    cli.write(
        "ufetch.yaml",
        &format!("format: 1\nid: SHOP\nname: Shop\nsecretScan:\n  allow:\n    - {fingerprint}\n"),
    );
    cli.run(&["scan", "collection"]).expect(0);
    cli.write("ufetch.yaml", "format: 1\nid: SHOP\nname: Shop\n");
    cli.run(&["scan", "collection"]).expect(1);
}

#[test]
fn scan_staged_reads_the_index_not_the_worktree() {
    let cli = Cli::new();
    collection(&cli);
    assert_ok(&git(&cli, &["init", "--quiet"]), "git init");
    assert_ok(&git(&cli, &["add", "collection/clean.req.yaml"]), "git add");

    // Le fichier indexé est propre ; une modification secrète hors index ne compte pas.
    cli.write(
        "collection/clean.req.yaml",
        &format!(
            "format: 1\nid: R2\nname: Clean\nmethod: GET\nurl: https://api.example.test/{TOKEN}\n"
        ),
    );
    cli.run(&["scan", "--staged"]).expect(0);
    assert_ok(&git(&cli, &["add", "collection/clean.req.yaml"]), "git add");
    let staged = cli.run(&["scan", "--staged"]).expect(1);
    assert!(staged.out.contains("github-pat"), "{staged:#?}");
    // Même si la copie de travail redevient propre, l'index contient encore le secret.
    cli.write(
        "collection/clean.req.yaml",
        "format: 1\nid: R2\nname: Clean\nmethod: GET\nurl: https://api.example.test/health\n",
    );
    cli.run(&["scan", "--staged"]).expect(1);
    assert_eq!(cli.run(&["scan", "collection/clean.req.yaml"]).code, 0);
}

#[cfg(unix)]
fn make_hook_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_hook_executable(_: &Path) {}

#[test]
fn a_pre_commit_hook_calling_ufetch_scan_blocks_the_commit() {
    let cli = Cli::new();
    collection(&cli);
    assert_ok(&git(&cli, &["init", "--quiet"]), "git init");
    let hooks = cli.work().join(".git").join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let exe = env!("CARGO_BIN_EXE_ufetch").replace('\\', "/");
    let hook = hooks.join("pre-commit");
    std::fs::write(&hook, format!("#!/bin/sh\nexec \"{exe}\" scan --staged\n")).unwrap();
    make_hook_executable(&hook);
    assert_ok(&git(&cli, &["add", "--all"]), "git add");

    let blocked = git(
        &cli,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.test",
            "commit",
            "-m",
            "test: secret",
        ],
    );
    assert!(!blocked.status.success(), "le hook doit bloquer le commit");
    assert!(
        String::from_utf8_lossy(&blocked.stderr).contains("github-pat")
            || String::from_utf8_lossy(&blocked.stdout).contains("github-pat"),
        "la sortie du hook doit citer la détection : {}{}",
        String::from_utf8_lossy(&blocked.stdout),
        String::from_utf8_lossy(&blocked.stderr)
    );
    assert!(
        !git(&cli, &["rev-parse", "--verify", "-q", "HEAD"])
            .status
            .success()
    );

    // Une fois le secret retiré, le même hook laisse passer le commit.
    cli.write(
        "collection/leak.req.yaml",
        "format: 1\nid: R1\nname: Leak\nmethod: GET\nurl: https://api.example.test/\n",
    );
    assert_ok(&git(&cli, &["add", "--all"]), "git add");
    assert_ok(
        &git(
            &cli,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.test",
                "commit",
                "-m",
                "test: clean",
            ],
        ),
        "commit propre",
    );
}
