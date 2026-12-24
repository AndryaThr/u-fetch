//! Merge, résolution et historique par champ sur de vrais dépôts (plan 36).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use uf_core::git;
use uf_core::git_semantic::{self as semantic, Choice, Resolution, Side};

const PATH: &str = "collection/get.req.yaml";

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

fn request(method: &str, url: &str) -> String {
    format!("format: 1\nid: R1\nname: Get\nmethod: {method}\nurl: {url}\n")
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

fn commit(root: &Path, message: &str) {
    ok(root, &["add", "--all"]);
    ok(root, &["commit", "-qm", message]);
}

/// Dépôt dont la collection est le sous-dossier `api`.
fn repo(name: &str) -> PathBuf {
    let top = std::env::temp_dir().join(format!("uf-core-semantic-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let root = top.join("api");
    write(&root, "ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    write(&root, PATH, &request("GET", "/v1"));
    ok(&top, &["init", "-q", "-b", "main"]);
    ok(&top, &["config", "core.autocrlf", "false"]);
    commit(&root, "base");
    root
}

/// `main` porte `mine`, `other` porte `theirs`.
fn diverge(root: &Path, mine: &str, theirs: &str) {
    ok(root, &["switch", "-qc", "other"]);
    write(root, PATH, theirs);
    commit(root, "theirs");
    ok(root, &["switch", "-q", "main"]);
    write(root, PATH, mine);
    commit(root, "mine");
}

fn clean(root: &Path) -> bool {
    git::unmerged(root).unwrap().is_empty()
        && git::operation(root).is_none()
        && git::status(root).unwrap().is_empty()
}

fn repo_path() -> String {
    format!("api/{PATH}")
}

fn drop_repo(root: &Path) {
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[test]
fn different_fields_merge_in_the_app() {
    let root = repo("merge");
    diverge(&root, &request("GET", "/v2"), &request("POST", "/v1"));
    semantic::operate(&root, || git::merge(&root, "other", false)).unwrap();
    assert_eq!(read(&root, PATH), request("POST", "/v2"));
    assert!(clean(&root));
    let last = git::log(&root, 1).unwrap().remove(0);
    assert_eq!(last.parents.len(), 2);
    let body = git(&root, &["log", "-1", "--format=%B"]);
    let body = String::from_utf8(body.stdout).unwrap();
    assert!(!body.contains("Conflicts"), "{body}");
    drop_repo(&root);
}

#[test]
fn a_rebase_continues_through_every_commit() {
    let root = repo("rebase");
    diverge(&root, &request("GET", "/v2"), &request("POST", "/v1"));
    write(&root, PATH, &request("GET", "/v3"));
    commit(&root, "mine again");
    semantic::operate(&root, || {
        let out = git(&root, &["rebase", "other"]);
        if out.status.success() {
            return Ok(());
        }
        Err(uf_model::CoreError::new("git-failed"))
    })
    .unwrap();
    assert_eq!(read(&root, PATH), request("POST", "/v3"));
    assert!(clean(&root));
    assert_eq!(git::log(&root, 10).unwrap().len(), 4);
    drop_repo(&root);
}

#[test]
fn a_conflict_is_resolved_field_by_field() {
    let root = repo("resolve");
    diverge(
        &root,
        &request("GET", "/v2"),
        &format!("{}docs: hi\n", request("POST", "/v3")),
    );
    semantic::operate(&root, || git::merge(&root, "other", false)).unwrap();
    assert_eq!(git::operation(&root).as_deref(), Some("merge"));
    let conflicts = semantic::conflicts(&root).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].path, repo_path());
    let fields = conflicts[0].fields.as_ref().unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].path, "url");
    assert_eq!(fields[0].base.as_deref(), Some("/v1"));
    assert_eq!(fields[0].mine.as_deref(), Some("/v2"));
    assert_eq!(fields[0].theirs.as_deref(), Some("/v3"));

    let fail = |resolution: &Resolution| {
        semantic::resolve(&root, &repo_path(), resolution)
            .unwrap_err()
            .code
    };
    let none = BTreeMap::new();
    assert_eq!(
        fail(&Resolution::Fields { choices: none }),
        "merge-unresolved"
    );
    let text = read(&root, PATH);
    assert_eq!(fail(&Resolution::Text { text }), "merge-markers");
    assert_eq!(
        semantic::proceed(&root).unwrap_err().code,
        "merge-unresolved"
    );
    let outside = semantic::resolve(&root, "../x", &Resolution::File { side: Side::Mine });
    assert_eq!(outside.unwrap_err().code, "merge-not-conflicted");

    let text = "/v4".to_owned();
    let choices = BTreeMap::from([("url".to_owned(), Choice::Edit { text })]);
    semantic::resolve(&root, &repo_path(), &Resolution::Fields { choices }).unwrap();
    semantic::proceed(&root).unwrap();
    assert_eq!(
        read(&root, PATH),
        format!("{}docs: hi\n", request("POST", "/v4"))
    );
    assert!(clean(&root));
    drop_repo(&root);
}

#[test]
fn mine_stays_mine_during_a_rebase_and_abort_restores() {
    let root = repo("sides");
    diverge(&root, &request("GET", "/mine"), &request("GET", "/theirs"));
    let rebase = || {
        semantic::operate(&root, || {
            git(&root, &["rebase", "other"]);
            Ok(())
        })
        .unwrap();
    };
    rebase();
    let conflicts = semantic::conflicts(&root).unwrap();
    let field = &conflicts[0].fields.as_ref().unwrap()[0];
    assert_eq!(field.mine.as_deref(), Some("/mine"));
    git::abort(&root).unwrap();
    assert_eq!(read(&root, PATH), request("GET", "/mine"));
    assert!(clean(&root));

    rebase();
    let side = Side::Theirs;
    semantic::resolve(&root, &repo_path(), &Resolution::File { side }).unwrap();
    semantic::proceed(&root).unwrap();
    assert_eq!(read(&root, PATH), request("GET", "/theirs"));
    assert!(clean(&root));
    drop_repo(&root);
}

#[test]
fn a_file_deleted_on_one_side_asks_for_a_side() {
    let root = repo("deleted");
    ok(&root, &["switch", "-qc", "other"]);
    std::fs::remove_file(root.join(PATH)).unwrap();
    commit(&root, "theirs");
    ok(&root, &["switch", "-q", "main"]);
    write(&root, PATH, &request("GET", "/v2"));
    commit(&root, "mine");
    semantic::operate(&root, || git::merge(&root, "other", false)).unwrap();
    let conflicts = semantic::conflicts(&root).unwrap();
    assert_eq!(conflicts[0].deleted_by, Some(Side::Theirs));
    assert_eq!(conflicts[0].fields, None);
    let side = Side::Theirs;
    semantic::resolve(&root, &repo_path(), &Resolution::File { side }).unwrap();
    semantic::proceed(&root).unwrap();
    assert!(!root.join(PATH).exists());
    assert!(clean(&root));
    drop_repo(&root);
}

#[test]
fn a_stash_merges_and_is_dropped() {
    let root = repo("stash");
    write(&root, PATH, &request("GET", "/v2"));
    git::stash_push(&root, None).unwrap();
    write(&root, PATH, &request("POST", "/v1"));
    commit(&root, "method");
    semantic::stash_pop(&root).unwrap();
    assert_eq!(read(&root, PATH), request("POST", "/v2"));
    assert!(git(&root, &["stash", "list"]).stdout.is_empty());
    assert_eq!(git::status(&root).unwrap()[0].index, " ");
    drop_repo(&root);
}

#[test]
fn diffs_are_told_field_by_field() {
    let root = repo("diff");
    write(&root, PATH, &request("GET", "/v2"));
    let diff = semantic::compare(&root, "HEAD", None).unwrap();
    assert_eq!(diff.len(), 1);
    let changes = diff[0].changes.as_ref().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].field, "url");
    commit(&root, "url");
    std::fs::rename(root.join(PATH), root.join("collection/b.req.yaml")).unwrap();
    commit(&root, "move");
    let diff = semantic::commit_diff(&root, "HEAD").unwrap();
    assert_eq!(diff[0].file.status, "R");
    assert_eq!(diff[0].changes, Some(Vec::new()));
    let diff = semantic::compare(&root, "HEAD~2", Some("HEAD")).unwrap();
    assert_eq!(diff[0].changes.as_ref().unwrap().len(), 1);
    drop_repo(&root);
}

#[test]
fn history_follows_an_item_by_its_id() {
    let root = repo("history");
    write(&root, PATH, &request("GET", "/v2"));
    commit(&root, "url");
    // Renommé et réécrit : git n'y voit pas un renommage. L'ancien chemin est repris
    // par un autre élément.
    let moved = "collection/users/list.req.yaml";
    let long = format!(
        "{}docs: |\n{}",
        request("POST", "/v9"),
        "  a line of documentation\n".repeat(60)
    );
    write(&root, moved, &long);
    write(&root, PATH, &request("GET", "/other").replace("R1", "R2"));
    commit(&root, "rewrite");
    write(&root, moved, &long.replace("/v9", "/v10"));
    commit(&root, "last");

    let messages = |path: &str| -> Vec<String> {
        semantic::item_history(&root, path, 50)
            .unwrap()
            .into_iter()
            .map(|version| version.commit.message)
            .collect()
    };
    assert_eq!(messages(moved), ["last", "rewrite", "url", "base"]);
    assert_eq!(messages(PATH), ["rewrite"]);

    let versions = semantic::item_history(&root, moved, 50).unwrap();
    assert_eq!(versions[2].path, repo_path());
    let first = &versions[3].commit.id;
    let compared = semantic::item_compare(&root, moved, first, None).unwrap();
    assert_eq!(compared.changes.unwrap().len(), 3);
    semantic::item_restore(&root, moved, first).unwrap();
    assert_eq!(read(&root, moved), request("GET", "/v1"));
    let escape = semantic::item_restore(&root, "collection/../../x.req.yaml", first);
    assert_eq!(escape.unwrap_err().code, "file-unsupported");
    drop_repo(&root);
}

#[test]
fn blame_d_un_header_suit_les_renommages_par_ulid() {
    let root = repo("blame");
    let with_header = |token: &str| {
        format!(
            "{}headers:\n  - name: Authorization\n    value: {token}\n",
            request("GET", "/v1")
        )
    };
    write(&root, PATH, &with_header("Bearer one"));
    ok(&root, &["add", "--all"]);
    let out = git(
        &root,
        &["-c", "user.name=Alice", "commit", "-qm", "header one"],
    );
    assert!(out.status.success());
    let header_one = git(&root, &["rev-parse", "HEAD"]);
    let header_one = String::from_utf8_lossy(&header_one.stdout)
        .trim()
        .to_owned();

    // Déplacé et réécrit : git n'y voit pas un renommage, l'ancien chemin est repris.
    let moved = "collection/users/get.req.yaml";
    let long = format!(
        "{}docs: |\n{}",
        with_header("Bearer one"),
        "  a line of documentation\n".repeat(60)
    );
    write(&root, moved, &long);
    write(&root, PATH, &request("GET", "/other").replace("R1", "R2"));
    commit(&root, "move and rewrite");
    write(&root, moved, &long.replace("/v1", "/v2"));
    commit(&root, "url v2");
    write(
        &root,
        moved,
        &long
            .replace("/v1", "/v2")
            .replace("Bearer one", "Bearer two"),
    );
    ok(&root, &["add", "--all"]);
    let out = git(
        &root,
        &[
            "-c",
            "user.name=Charlie",
            "-c",
            "user.email=c@example.test",
            "commit",
            "-qm",
            "header two",
        ],
    );
    assert!(out.status.success());
    let two = String::from_utf8_lossy(&git(&root, &["rev-parse", "HEAD"]).stdout)
        .trim()
        .to_owned();

    let versions = semantic::field_blame(&root, "R1", "headers[Authorization].value").unwrap();
    assert_eq!(versions.len(), 2, "{versions:?}");
    assert_eq!(versions[0].commit, two);
    assert_eq!(versions[0].author, "Charlie");
    assert_eq!(versions[0].message, "header two");
    assert_eq!(versions[0].value, "Bearer two");
    assert_eq!(versions[1].commit, header_one);
    assert_eq!(versions[1].author, "Alice");
    assert_eq!(versions[1].message, "header one");
    assert_eq!(versions[1].value, "Bearer one");
    assert!(versions[0].date >= versions[1].date);

    // L'élément entier : même historique, valeur plus large.
    let whole = semantic::field_blame(&root, "R1", "headers[Authorization]").unwrap();
    assert_eq!(whole.len(), 2);
    assert!(whole[0].value.contains("Bearer two"), "{}", whole[0].value);
    // L'URL n'a changé qu'une fois après sa création, dans un autre fichier.
    let url = semantic::field_blame(&root, "R1", "url").unwrap();
    assert_eq!(url.len(), 2, "{url:?}");
    assert_eq!(url[0].message, "url v2");
    assert_eq!(url[0].value, "/v2");
    assert_eq!(url[1].value, "/v1");
    // Un champ inconnu n'a pas d'historique ; un identifiant inconnu est une erreur.
    assert!(
        semantic::field_blame(&root, "R1", "doesNotExist")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        semantic::field_blame(&root, "NOPE", "url")
            .unwrap_err()
            .code,
        "version-not-found"
    );
    drop_repo(&root);
}

#[test]
fn rebase_interactif_semantique_continue_avec_un_reword() {
    let root = repo("irebase");
    diverge(&root, &request("GET", "/v2"), &request("POST", "/v1"));
    write(&root, PATH, &request("GET", "/v3"));
    commit(&root, "mine again");
    let plan = git::rebase_plan(&root, "other").unwrap();
    assert_eq!(plan.len(), 2);
    let todo = vec![
        git::TodoItem {
            commit: plan[0].commit.clone(),
            action: git::TodoAction::Reword("feat: vers v2".into()),
        },
        plan[1].clone(),
    ];
    semantic::operate(&root, || git::rebase_interactive(&root, "other", &todo)).unwrap();
    assert_eq!(read(&root, PATH), request("POST", "/v3"));
    assert!(clean(&root));
    let subjects = git(&root, &["log", "--format=%s", "-4"]);
    let subjects = String::from_utf8_lossy(&subjects.stdout)
        .trim_end()
        .to_owned();
    assert_eq!(subjects, "mine again\nfeat: vers v2\ntheirs\nbase");
    drop_repo(&root);
}
