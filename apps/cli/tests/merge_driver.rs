//! `git merge` en ligne de commande avec le driver installé (plan 36).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use uf_core::git_semantic;

const REQUEST: &str = "collection/get.req.yaml";

fn git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.test"])
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap()
}

fn ok(dir: &Path, args: &[&str]) {
    let out = git(dir, args);
    assert!(
        out.status.success(),
        "git {args:?}\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn request(url: &str, header: &str) -> String {
    format!(
        "format: 1\nid: R1\nname: Get\nmethod: GET\nurl: {url}\nheaders:\n  - name: X-A\n    value: {header}\n"
    )
}

/// Collection dans un sous-dossier du dépôt, driver installé et commité.
fn repo(name: &str) -> (PathBuf, PathBuf) {
    // Une apostrophe et une espace : le chemin passe par `sh`.
    let top = std::env::temp_dir().join(format!("uf d'{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let root = top.join("api");
    std::fs::create_dir_all(root.join("collection")).unwrap();
    std::fs::write(root.join("ufetch.yaml"), "format: 1\nid: C1\nname: Shop\n").unwrap();
    std::fs::write(root.join(REQUEST), request("/v1", "one")).unwrap();
    ok(&top, &["init", "-q", "-b", "main"]);
    let program = top.join(format!("ufetch{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_ufetch"), &program).unwrap();
    assert!(!git_semantic::driver_installed(&root));
    git_semantic::install_driver_with(&root, &program).unwrap();
    assert!(git_semantic::driver_installed(&root));
    git_semantic::install_driver_with(&root, &program).unwrap();
    let attributes = std::fs::read_to_string(root.join(".gitattributes")).unwrap();
    assert_eq!(attributes.lines().count(), 4);
    ok(&top, &["add", "api"]);
    ok(&top, &["commit", "-qm", "base"]);
    (top, root)
}

fn diverge(top: &Path, root: &Path, mine: &str, theirs: &str) {
    ok(top, &["switch", "-qc", "other"]);
    std::fs::write(root.join(REQUEST), theirs).unwrap();
    ok(top, &["commit", "-qam", "theirs"]);
    ok(top, &["switch", "-q", "main"]);
    std::fs::write(root.join(REQUEST), mine).unwrap();
    ok(top, &["commit", "-qam", "mine"]);
}

#[test]
fn neighbouring_fields_merge_on_the_command_line() {
    let (top, root) = repo("clean");
    // Lignes voisines : sans driver, git y voit un conflit.
    let (mine, theirs) = (
        request("/v2", "one"),
        request("/v1", "one").replace("GET", "POST"),
    );
    diverge(&top, &root, &mine, &theirs);
    ok(&top, &["merge", "--no-edit", "other"]);
    assert_eq!(
        std::fs::read_to_string(root.join(REQUEST)).unwrap(),
        request("/v2", "one").replace("GET", "POST")
    );
    std::fs::remove_dir_all(top).unwrap();
}

#[test]
fn only_the_conflicting_field_is_marked() {
    let (top, root) = repo("conflict");
    let theirs = request("/v3", "one").replace("GET", "POST");
    diverge(&top, &root, &request("/v2", "one"), &theirs);
    let out = git(&top, &["merge", "--no-edit", "other"]);
    assert_eq!(out.status.code(), Some(1));
    let text = std::fs::read_to_string(root.join(REQUEST)).unwrap();
    assert!(text.contains("method: POST"), "{text}");
    assert_eq!(text.matches("<<<<<<<").count(), 1, "{text}");
    // Le fichier marqué reste lisible par u-fetch.
    uf_store::file::read(uf_store::file::Kind::Request, &text).unwrap();
    std::fs::remove_dir_all(top).unwrap();
}

#[test]
fn a_missing_file_is_an_error_not_a_conflict() {
    let out = Command::new(env!("CARGO_BIN_EXE_ufetch"))
        .args(["merge-driver", "no-1", "no-2", "no-3", REQUEST])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(129));
}
