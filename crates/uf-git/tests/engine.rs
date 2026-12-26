//! Ce que git doit faire quand ça se passe mal : conflits, abandons, changements locaux.

use std::path::{Path, PathBuf};
use std::process::Command;

use uf_git::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-git-engine-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

fn write(dir: &Path, path: &str, text: &str) {
    std::fs::write(dir.join(path), text).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

/// `main` et `autre` changent la même ligne de `a.txt` ; `main` est courante.
fn diverged(name: &str) -> PathBuf {
    let dir = temp(name);
    init(&dir).unwrap();
    git(&dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(&dir, &["config", "user.email", "test@example.test"]);
    git(&dir, &["config", "user.name", "Test"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    write(&dir, "a.txt", "base\n");
    write(&dir, "local.txt", "local\n");
    commit_all(&dir, "chore: base").unwrap();
    branch_create(&dir, "autre").unwrap();
    write(&dir, "a.txt", "autre\n");
    write(&dir, "nouveau.txt", "nouveau\n");
    commit_all(&dir, "feat: autre").unwrap();
    switch(&dir, "main").unwrap();
    write(&dir, "a.txt", "main\n");
    commit_all(&dir, "feat: main").unwrap();
    dir
}

#[test]
fn a_merge_conflict_waits_then_aborts_or_continues() {
    let dir = diverged("merge");
    write(&dir, "local.txt", "pas encore commité\n");
    assert!(merge(&dir, "autre", false).is_err());
    assert_eq!(operation(&dir).as_deref(), Some("merge"));
    let rows = status(&dir).unwrap();
    let row = rows.iter().find(|row| row.path == "a.txt").unwrap();
    assert!(row.conflict);
    assert_eq!((row.index.as_str(), row.worktree.as_str()), ("U", "U"));
    let files = unmerged(&dir).unwrap();
    assert_eq!(files.len(), 1);
    assert!(files[0].stages.iter().all(Option::is_some));
    assert!(read(&dir, "a.txt").contains("<<<<<<<"));
    assert!(proceed(&dir, "merge").is_err(), "conflit pas encore résolu");

    abort(&dir).unwrap();
    assert_eq!(operation(&dir), None);
    assert_eq!(read(&dir, "a.txt"), "main\n");
    assert!(!dir.join("nouveau.txt").exists());
    assert_eq!(read(&dir, "local.txt"), "pas encore commité\n");
    discard(&dir, &["local.txt".to_owned()]).unwrap();
    assert!(status(&dir).unwrap().is_empty());

    assert!(merge(&dir, "autre", false).is_err());
    write(&dir, "a.txt", "les deux\n");
    stage(&dir, &["a.txt".to_owned()]).unwrap();
    proceed(&dir, "merge").unwrap();
    let head = log(&dir, 1).unwrap().remove(0);
    assert_eq!(head.parents.len(), 2);
    assert_eq!(head.message, "Merge branch 'autre'");
    let body = git(&dir, &["log", "-1", "--format=%B"]);
    assert!(!body.contains("Conflicts"), "{body}");
    assert!(status(&dir).unwrap().is_empty());
    git(&dir, &["fsck", "--strict"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_cherry_pick_conflict_continues_with_its_author_or_is_skipped() {
    let dir = diverged("pick");
    git(&dir, &["switch", "autre"]);
    git(
        &dir,
        &[
            "commit",
            "--amend",
            "--no-edit",
            "--author",
            "Ada <ada@example.test>",
        ],
    );
    git(&dir, &["switch", "main"]);
    assert!(cherry_pick(&dir, "autre").is_err());
    assert_eq!(operation(&dir).as_deref(), Some("cherry-pick"));
    write(&dir, "a.txt", "les deux\n");
    stage(&dir, &["a.txt".to_owned()]).unwrap();
    proceed(&dir, "cherry-pick").unwrap();
    let head = log(&dir, 1).unwrap().remove(0);
    assert_eq!(
        (head.author.as_str(), head.message.as_str()),
        ("Ada", "feat: autre")
    );
    assert_eq!(operation(&dir), None);

    reset(&dir, "HEAD~1", ResetMode::Hard).unwrap();
    assert!(cherry_pick(&dir, "autre").is_err());
    abort(&dir).unwrap();
    assert_eq!(read(&dir, "a.txt"), "main\n");
    assert!(!dir.join("nouveau.txt").exists());
    assert!(status(&dir).unwrap().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn nothing_overwrites_a_local_change() {
    let dir = diverged("local");
    write(&dir, "a.txt", "à moi\n");
    assert!(switch(&dir, "autre").is_err());
    assert!(merge(&dir, "autre", false).is_err());
    assert!(cherry_pick(&dir, "autre").is_err());
    assert!(rebase(&dir, "autre").is_err());
    assert_eq!(read(&dir, "a.txt"), "à moi\n");
    assert_eq!(branch(&dir).as_deref(), Some("main"));
    // Un fichier non suivi au même endroit non plus.
    discard(&dir, &["a.txt".to_owned()]).unwrap();
    write(&dir, "nouveau.txt", "à moi\n");
    assert!(switch(&dir, "autre").is_err());
    assert_eq!(read(&dir, "nouveau.txt"), "à moi\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn branches_count_what_they_are_ahead_and_behind() {
    let dir = diverged("track");
    git(&dir, &["branch", "--set-upstream-to=autre", "main"]);
    let rows = branches(&dir).unwrap();
    let main = rows.iter().find(|row| row.name == "main").unwrap();
    assert_eq!((main.ahead, main.behind), (1, 1));
    assert_eq!(main.upstream.as_deref(), Some("autre"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Le même historique doit donner le même graphe : le témoin est `git log`,
/// quel que soit le moteur qui répond.
#[test]
fn the_graph_is_the_one_git_draws() {
    let dir = temp("graph");
    init(&dir).unwrap();
    git(&dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let tree = git(&dir, &["write-tree"]);
    // Dates fixes, dont des égalités et une horloge en retard : c'est là que l'ordre se joue.
    let commit = |at: u32, parents: &[&str]| {
        let mut args = vec!["commit-tree", &tree, "-m", "chore: point"];
        for parent in parents {
            args.extend(["-p", parent]);
        }
        let date = format!("{} +0000", 1_700_000_000 + at);
        let out = Command::new("git")
            .current_dir(&dir)
            .args(&args)
            .envs([
                ("GIT_AUTHOR_NAME", "Test"),
                ("GIT_AUTHOR_EMAIL", "test@example.test"),
                ("GIT_COMMITTER_NAME", "Test"),
                ("GIT_COMMITTER_EMAIL", "test@example.test"),
                ("GIT_AUTHOR_DATE", &date),
                ("GIT_COMMITTER_DATE", &date),
            ])
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let root = commit(0, &[]);
    let mut main = root.clone();
    let mut tips = Vec::new();
    for round in 0..6_u32 {
        let base = round * 100;
        let mut left = main.clone();
        let mut right = main.clone();
        for step in 0..3 {
            left = commit(base + 10 + step * 20, &[&left]);
            // Une branche entrelacée, une à égalité de dates, une en retard sur sa base.
            let at = match round % 3 {
                0 => base + 20 + step * 20,
                1 => base + 10 + step * 20,
                _ => base.saturating_sub(50) + step,
            };
            let parents = [right.as_str(), root.as_str()];
            right = commit(at, &parents[..if step == 1 { 2 } else { 1 }]);
        }
        tips.push(right.clone());
        main = commit(base + 90, &[&left, &right]);
    }
    main = commit(700, &[&main, &tips[0], &tips[3]]);
    git(&dir, &["update-ref", "refs/heads/main", &main]);
    git(&dir, &["update-ref", "refs/heads/autre", &tips[2]]);
    git(&dir, &["update-ref", "refs/remotes/origin/main", &tips[4]]);
    git(&dir, &["tag", "v1", &tips[1]]);

    let expected = git(&dir, &["log", "--topo-order", "--format=%H|%P|%D"]);
    let rows = log(&dir, 1000).unwrap();
    let shown: Vec<String> = rows
        .iter()
        .map(|row| {
            format!(
                "{}|{}|{}",
                row.id,
                row.parents.join(" "),
                row.refs.join(", ")
            )
        })
        .collect();
    assert_eq!(shown, expected.lines().collect::<Vec<_>>());
    // Page par page, rien ne manque et rien ne se répète.
    let mut paged = Vec::new();
    for page in 0.. {
        let rows = log_page(&dir, page * 7, 7).unwrap();
        if rows.is_empty() {
            break;
        }
        paged.extend(rows.into_iter().map(|row| row.id));
    }
    assert_eq!(
        paged,
        rows.into_iter().map(|row| row.id).collect::<Vec<_>>()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_remote_head_is_not_a_branch() {
    let dir = diverged("remote-head");
    git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(
        &dir,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    assert_eq!(remote_branches(&dir).unwrap(), ["origin/main"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_stash_conflict_keeps_the_entry() {
    let dir = diverged("stash");
    write(&dir, "a.txt", "de côté\n");
    stash_push(&dir, None).unwrap();
    write(&dir, "a.txt", "suite\n");
    commit_all(&dir, "feat: suite").unwrap();
    assert!(stash_pop(&dir).is_err());
    assert_eq!(stash_list(&dir).unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}
