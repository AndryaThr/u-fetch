//! Spike git (plan 02, ADR-05).

use std::path::PathBuf;
use std::time::Instant;

use uf_bench::spikes::git::{self, git};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-spike-git-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn gix_reads_log_status_and_diff() {
    let dir = temp("reads");
    git::generate_repo(&dir, 50).unwrap();
    let log = git::log(&dir, 10).unwrap();
    assert_eq!(log.len(), 10);
    assert_eq!(log[0].summary, "feat: requête 49");
    assert_eq!(git::count_commits(&dir).unwrap(), 50);

    assert!(git::status(&dir).unwrap().is_empty());
    std::fs::write(dir.join("collection/r3.req.yaml"), "format: 1\n").unwrap();
    std::fs::write(dir.join("collection/new.req.yaml"), "format: 1\n").unwrap();
    let status = git::status(&dir).unwrap();
    assert!(
        status.contains(&"collection/r3.req.yaml".to_owned()),
        "{status:?}"
    );
    assert!(
        status.contains(&"collection/new.req.yaml".to_owned()),
        "{status:?}"
    );

    let diff = git::diff(&dir, "HEAD~2", "HEAD").unwrap();
    assert_eq!(diff, ["collection/r48.req.yaml", "collection/r49.req.yaml"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn git_cli_pushes_and_pulls() {
    let root = temp("net");
    let remote = root.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]).unwrap();
    let remote_url = remote.to_string_lossy().replace('\\', "/");

    let a = root.join("a");
    git(&root, &["clone", "-q", &remote_url, "a"]).unwrap();
    std::fs::write(a.join("ufetch.yaml"), "format: 1\n").unwrap();
    git(&a, &["add", "."]).unwrap();
    git(&a, &["commit", "-q", "-m", "init"]).unwrap();
    git(&a, &["push", "-q", "origin", "HEAD:main"]).unwrap();

    let b = root.join("b");
    git(&root, &["clone", "-q", "-b", "main", &remote_url, "b"]).unwrap();
    std::fs::write(b.join("ufetch.yaml"), "format: 1\nname: x\n").unwrap();
    git(&b, &["commit", "-q", "-am", "edit"]).unwrap();
    git(&b, &["push", "-q", "origin", "HEAD:main"]).unwrap();

    git(&a, &["pull", "-q", "--ff-only", "origin", "main"]).unwrap();
    assert_eq!(git::log(&a, 1).unwrap()[0].summary, "edit");
    std::fs::remove_dir_all(root).unwrap();
}

/// Mesure sur 100 000 commits : `cargo test -p uf-bench --release --test spike_git -- --ignored --nocapture`.
#[test]
#[ignore = "mesure longue"]
fn measure_log_on_100k_commits() {
    let dir = temp("100k");
    let start = Instant::now();
    git::generate_repo(&dir, 100_000).unwrap();
    println!("génération : {:?}", start.elapsed());
    let start = Instant::now();
    let first = git::log(&dir, 50).unwrap();
    println!("premier écran (50 commits) : {:?}", start.elapsed());
    let start = Instant::now();
    let n = git::count_commits(&dir).unwrap();
    println!("parcours complet ({n} commits) : {:?}", start.elapsed());
    assert_eq!(first.len(), 50);
    assert_eq!(n, 100_000);
    std::fs::remove_dir_all(dir).unwrap();
}
