//! Réglages de l'application (`git.userName`, `git.userEmail`, `git.defaultBranch`) et
//! `git.pullMode`. Binaire à part : ces réglages valent pour tout le processus.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use uf_git::*;

static CHOSEN: Mutex<Preferences> = Mutex::new(Preferences {
    name: None,
    email: None,
    branch: None,
});

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

fn commit_file(dir: &Path, name: &str) {
    std::fs::write(dir.join(name), "x\n").unwrap();
    commit_all(dir, &format!("feat: {name}")).unwrap();
}

#[test]
fn the_settings_come_before_the_configuration_of_git() {
    set_preferences(Box::new(|| CHOSEN.lock().unwrap().clone()));
    let root = std::env::temp_dir().join(format!("uf-git-preferences-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let one = root.join("one");

    CHOSEN.lock().unwrap().branch = Some("tronc".to_owned());
    init(&one).unwrap();
    assert_eq!(branch(&one).as_deref(), Some("tronc"));
    git(&one, &["config", "user.name", "Du dépôt"]);
    git(&one, &["config", "user.email", "depot@example.test"]);
    let author = |dir: &Path| git(dir, &["log", "-1", "--format=%an <%ae>"]);
    commit_file(&one, "a.txt");
    assert_eq!(author(&one), "Du dépôt <depot@example.test>");
    // Un seul des deux : l'autre reste celui de git.
    CHOSEN.lock().unwrap().name = Some("Ada".to_owned());
    commit_file(&one, "b.txt");
    assert_eq!(author(&one), "Ada <depot@example.test>");
    CHOSEN.lock().unwrap().email = Some("ada@example.test".to_owned());
    commit_file(&one, "c.txt");
    assert_eq!(author(&one), "Ada <ada@example.test>");

    // Deux copies divergent : pull par fusion, puis par rebase.
    let origin = root.join("origin.git");
    git(&root, &["init", "--bare", "--quiet", "origin.git"]);
    remote_add(&one, "origin", &origin.to_string_lossy()).unwrap();
    push(&one, None, true).unwrap();
    for (rebase, parents) in [(false, 2), (true, 1)] {
        let two = root.join(format!("two-{rebase}"));
        let url = origin.to_string_lossy();
        let name = two.to_string_lossy();
        git(
            &root,
            &["clone", "--quiet", "--branch", "tronc", &url, &name],
        );
        commit_file(&two, &format!("local-{rebase}.txt"));
        commit_file(&one, &format!("distant-{rebase}.txt"));
        push(&one, None, false).unwrap();
        pull(&two, rebase, None).unwrap();
        assert!(two.join(format!("distant-{rebase}.txt")).exists());
        assert_eq!(log(&two, 1).unwrap()[0].parents.len(), parents);
    }
    std::fs::remove_dir_all(&root).unwrap();
}
