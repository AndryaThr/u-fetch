//! Plan 60 : rebase interactif sur de vrais dépôts temporaires.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use uf_git::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "uf-git-rebase-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn git_out(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_out(dir, args);
    assert!(
        out.status.success(),
        "git {args:?} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

fn repo(name: &str) -> PathBuf {
    let dir = temp(name);
    init(&dir).unwrap();
    git(&dir, &["config", "user.email", "test@example.test"]);
    git(&dir, &["config", "user.name", "Test"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    dir
}

fn write(dir: &Path, path: &str, text: &str) {
    let file = dir.join(path);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(file, text).unwrap();
}

fn commit(dir: &Path, message: &str) -> String {
    git(dir, &["add", "--all"]);
    git(dir, &["commit", "--quiet", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

/// Dépôt de référence : base puis A, B, C, D, E sur des fichiers distincts.
fn scenario(name: &str) -> (PathBuf, String) {
    let dir = repo(name);
    write(&dir, "base.txt", "base\n");
    let base = commit(&dir, "chore: base");
    write(&dir, "one.txt", "one\n");
    commit(&dir, "feat: add one");
    write(&dir, "two.txt", "two\n");
    commit(&dir, "feat: add two");
    write(&dir, "three.txt", "three\n");
    commit(&dir, "feat: add three");
    write(&dir, "one.txt", "one changed\n");
    commit(&dir, "fix: change one");
    write(&dir, "five.txt", "five\n");
    commit(&dir, "feat: add five");
    (dir, base)
}

fn messages(dir: &Path, base: &str) -> String {
    git(dir, &["log", "--format=%B", &format!("{base}..HEAD")])
}

#[test]
fn plan_les_commits_de_la_plage_du_plus_ancien_au_plus_recent() {
    let (dir, base) = scenario("plan");
    let plan = rebase_plan(&dir, &base).unwrap();
    assert_eq!(plan.len(), 5);
    assert!(plan.iter().all(|item| item.action == TodoAction::Pick));
    let subjects: Vec<String> = plan
        .iter()
        .map(|item| git(&dir, &["show", "-s", "--format=%s", &item.commit]))
        .collect();
    assert_eq!(
        subjects,
        [
            "feat: add one",
            "feat: add two",
            "feat: add three",
            "fix: change one",
            "feat: add five",
        ]
    );
    // La plage suit la base choisie, même réordonnée.
    let last = rebase_plan(&dir, "HEAD~1").unwrap();
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].commit, plan[4].commit);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apercu_donne_les_commits_et_messages_finaux() {
    let (dir, base) = scenario("preview");
    let plan = rebase_plan(&dir, &base).unwrap();
    let [a, b, c, d, e] = [0usize, 1, 2, 3, 4].map(|i| plan[i].clone());
    let todo = vec![
        TodoItem {
            commit: a.commit.clone(),
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: b.commit.clone(),
            action: TodoAction::Reword("feat: two renamed".into()),
        },
        TodoItem {
            commit: c.commit.clone(),
            action: TodoAction::Squash,
        },
        TodoItem {
            commit: d.commit.clone(),
            action: TodoAction::Fixup,
        },
        TodoItem {
            commit: e.commit.clone(),
            action: TodoAction::Drop,
        },
    ];
    let preview = rebase_preview(&dir, &base, &todo).unwrap();
    assert_eq!(preview.commits.len(), 2);
    assert_eq!(preview.commits[0].commit, a.commit);
    assert_eq!(preview.commits[0].message, "feat: add one");
    assert_eq!(preview.commits[1].commit, b.commit);
    assert_eq!(
        preview.commits[1].message,
        "feat: two renamed\n\nfeat: add three"
    );
    assert_eq!(
        preview.commits[1].merged,
        vec![c.commit.clone(), d.commit.clone()]
    );
    assert_eq!(preview.dropped, vec![e.commit.clone()]);
    // L'aperçu ne touche pas au dépôt.
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), e.commit);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rebase_interactif_donne_le_meme_arbre_et_les_memes_messages_que_git() {
    let (ours, base) = scenario("compare-ours");
    let (reference, ref_base) = scenario("compare-ref");
    let plan = rebase_plan(&ours, &base).unwrap();
    let [a, b, c, d, e] = [0usize, 1, 2, 3, 4].map(|i| plan[i].clone());
    let rplan = rebase_plan(&reference, &ref_base).unwrap();
    let [ra, rb, rc, rd, re] = [0usize, 1, 2, 3, 4].map(|i| rplan[i].clone());
    // Réordonne (C avant A), fusionne (squash D, fixup B) et supprime E.
    let todo = vec![
        TodoItem {
            commit: c.commit.clone(),
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: a.commit.clone(),
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: d.commit.clone(),
            action: TodoAction::Squash,
        },
        TodoItem {
            commit: b.commit.clone(),
            action: TodoAction::Fixup,
        },
        TodoItem {
            commit: e.commit.clone(),
            action: TodoAction::Drop,
        },
    ];
    rebase_interactive(&ours, &base, &todo).unwrap();

    // Même todo list, passée directement à git.
    let todo_file = reference.join("todo.txt");
    std::fs::write(
        &todo_file,
        format!(
            "pick {}\npick {}\nsquash {}\nfixup {}\ndrop {}\n",
            rc.commit, ra.commit, rd.commit, rb.commit, re.commit
        ),
    )
    .unwrap();
    let quoted = todo_file.to_string_lossy().replace('\\', "/");
    let out = Command::new("git")
        .current_dir(&reference)
        .args(["rebase", "-i", &ref_base])
        .env("LC_ALL", "C")
        .env("GIT_SEQUENCE_EDITOR", format!("cp '{quoted}'"))
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(messages(&ours, &base), messages(&reference, &ref_base));
    assert_eq!(
        git(&ours, &["rev-parse", "HEAD^{tree}"]),
        git(&reference, &["rev-parse", "HEAD^{tree}"])
    );
    let log = git(&ours, &["log", "--format=%s", &format!("{base}..HEAD")]);
    assert_eq!(log, "feat: add one\nfeat: add three");
    assert!(!ours.join("five.txt").exists(), "le drop est bien appliqué");
    assert_eq!(
        git(&ours, &["rev-parse", "HEAD~1"]),
        git(
            &ours,
            &["log", "--format=%H", "--grep=feat: add three", "-1"]
        )
    );
    assert!(operation(&ours).is_none());
    let _ = std::fs::remove_dir_all(&ours);
    let _ = std::fs::remove_dir_all(&reference);
}

#[test]
fn reword_ecrit_le_message_demande_et_fixup_garde_celui_du_groupe() {
    let dir = repo("reword");
    write(&dir, "f.txt", "base\n");
    let base = commit(&dir, "base");
    write(&dir, "f.txt", "one\n");
    commit(&dir, "first");
    write(&dir, "f.txt", "two\n");
    commit(&dir, "second");
    write(&dir, "g.txt", "three\n");
    commit(&dir, "third");
    let plan = rebase_plan(&dir, &base).unwrap();
    let todo = vec![
        TodoItem {
            commit: plan[0].commit.clone(),
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: plan[1].commit.clone(),
            action: TodoAction::Reword("feat: second renamed".into()),
        },
        TodoItem {
            commit: plan[2].commit.clone(),
            action: TodoAction::Fixup,
        },
    ];
    rebase_interactive(&dir, &base, &todo).unwrap();
    assert_eq!(
        git(&dir, &["log", "--format=%s", &format!("{base}..HEAD")]),
        "feat: second renamed\nfirst"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Base commune, puis `other` modifie la ligne `a` ; `main` la modifie aussi.
fn conflit(name: &str) -> (PathBuf, String) {
    let dir = repo(name);
    write(&dir, "shared.txt", "a: 1\nb: 1\nc: 1\n");
    let base = commit(&dir, "base");
    git(&dir, &["switch", "-q", "-c", "other"]);
    write(&dir, "shared.txt", "a: other\nb: 1\nc: 1\n");
    commit(&dir, "other change");
    git(&dir, &["switch", "-q", "-"]);
    (dir, base)
}

#[test]
fn conflit_laisse_le_rebase_en_cours_puis_continue_ou_abandonne() {
    let (dir, base) = conflit("conflict");
    write(&dir, "shared.txt", "a: main\nb: 1\nc: 1\n");
    commit(&dir, "main change");
    let plan = rebase_plan(&dir, "other").unwrap();
    assert_eq!(plan.len(), 1);
    let error = rebase_interactive(&dir, "other", &plan).unwrap_err();
    assert_eq!(error.code, "git-failed");
    assert_eq!(operation(&dir).as_deref(), Some("rebase"));
    assert_eq!(unmerged(&dir).unwrap().len(), 1);
    // Résolution manuelle, puis --continue.
    write(&dir, "shared.txt", "a: resolved\nb: 1\nc: 1\n");
    stage(&dir, &["shared.txt".into()]).unwrap();
    proceed(&dir, "rebase").unwrap();
    assert!(operation(&dir).is_none());
    assert_eq!(
        std::fs::read_to_string(dir.join("shared.txt")).unwrap(),
        "a: resolved\nb: 1\nc: 1\n"
    );
    assert_eq!(
        git(&dir, &["log", "--format=%s", &format!("{base}..HEAD")]),
        "main change\nother change"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Même histoire : on abandonne, le dépôt revient à son état d'avant.
    let (dir, _) = conflit("abort");
    write(&dir, "shared.txt", "a: main\nb: 1\nc: 1\n");
    let before = commit(&dir, "main change");
    let plan = rebase_plan(&dir, "other").unwrap();
    rebase_interactive(&dir, "other", &plan).unwrap_err();
    assert_eq!(operation(&dir).as_deref(), Some("rebase"));
    abort(&dir).unwrap();
    assert!(operation(&dir).is_none());
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), before);
    assert_eq!(
        std::fs::read_to_string(dir.join("shared.txt")).unwrap(),
        "a: main\nb: 1\nc: 1\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn le_message_d_un_reword_attend_sa_place_apres_un_conflit() {
    let (dir, _) = conflit("queue");
    // Commit qui entre en conflit, puis un second commit à renommer.
    write(&dir, "shared.txt", "a: main\nb: 1\nc: 1\n");
    commit(&dir, "conflicting");
    write(&dir, "note.txt", "note\n");
    commit(&dir, "to rename");
    let plan = rebase_plan(&dir, "other").unwrap();
    assert_eq!(plan.len(), 2);
    let todo = vec![
        TodoItem {
            commit: plan[0].commit.clone(),
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: plan[1].commit.clone(),
            action: TodoAction::Reword("feat: renamed after conflict".into()),
        },
    ];
    assert!(rebase_interactive(&dir, "other", &todo).is_err());
    assert_eq!(operation(&dir).as_deref(), Some("rebase"));
    // Résolution avec une valeur propre au commit : il n'est pas vide.
    write(&dir, "shared.txt", "a: resolved\nb: 1\nc: 1\n");
    stage(&dir, &["shared.txt".into()]).unwrap();
    proceed(&dir, "rebase").unwrap();
    let log = git(&dir, &["log", "--format=%s", "-3"]);
    assert_eq!(
        log,
        "feat: renamed after conflict\nconflicting\nother change"
    );
    assert!(operation(&dir).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn annulation_par_reflog_restaure_le_head_et_l_arbre_d_avant() {
    let (dir, base) = scenario("undo");
    let before = git(&dir, &["rev-parse", "HEAD"]);
    let tree = git(&dir, &["rev-parse", "HEAD^{tree}"]);
    let plan = rebase_plan(&dir, &base).unwrap();
    let [a, b, c, _d, _e] = [0usize, 1, 2, 3, 4].map(|i| plan[i].clone());
    // B et A ne touchent pas les mêmes fichiers : l'échange passe sans conflit.
    let todo = vec![
        TodoItem {
            commit: b.commit,
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: a.commit,
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: c.commit,
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: _d.commit,
            action: TodoAction::Pick,
        },
        TodoItem {
            commit: _e.commit,
            action: TodoAction::Pick,
        },
    ];
    rebase_interactive(&dir, &base, &todo).unwrap();
    assert_ne!(git(&dir, &["rev-parse", "HEAD"]), before);
    let preview = undo_preview(&dir).unwrap();
    assert_eq!(preview.target, before);
    undo(&dir).unwrap();
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), before);
    assert_eq!(git(&dir, &["rev-parse", "HEAD^{tree}"]), tree);
    assert!(operation(&dir).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn plan_invalide_est_refuse_avec_un_code_stable() {
    let (dir, base) = scenario("invalid");
    let plan = rebase_plan(&dir, &base).unwrap();
    let mut duplicate = plan.clone();
    duplicate[1].commit = duplicate[0].commit.clone();
    assert_eq!(
        rebase_preview(&dir, &base, &duplicate).unwrap_err().code,
        "git-rebase-duplicate-commit"
    );
    assert_eq!(
        rebase_interactive(&dir, &base, &plan[1..])
            .unwrap_err()
            .code,
        "git-rebase-incomplete"
    );
    let mut first_squash = plan.clone();
    first_squash[0].action = TodoAction::Squash;
    assert_eq!(
        rebase_preview(&dir, &base, &first_squash).unwrap_err().code,
        "git-rebase-squash-first"
    );
    let mut unknown = plan.clone();
    unknown[0].commit = "deadbeef".repeat(5);
    assert_eq!(
        rebase_preview(&dir, &base, &unknown).unwrap_err().code,
        "git-rebase-unknown-commit"
    );
    let mut empty = plan.clone();
    empty[0].action = TodoAction::Reword("  ".into());
    assert_eq!(
        rebase_preview(&dir, &base, &empty).unwrap_err().code,
        "git-rebase-empty-message"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
