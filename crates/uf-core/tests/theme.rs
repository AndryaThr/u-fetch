//! Schémas de couleurs (plan 10, lot 2) : résolution d'`extends`, import VS Code,
//! écriture des schémas personnalisés et surveillance du dossier.

use std::time::Duration;

use uf_core::theme::{self, ThemeSet, ThemeSource};
use uf_model::theme::Theme;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-theme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn all_builtin_schemes_resolve_to_the_same_tokens() {
    let set = ThemeSet::new(temp("empty"));
    let ids: Vec<String> = theme::builtin_ids()
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(ids.len(), 42);
    for id in &ids {
        // Chaque schéma a ses deux modes, et chaque version porte bien le sien.
        let scheme = theme::scheme_of(id);
        for (mode, dark) in [("light", false), ("dark", true)] {
            let info = set
                .list()
                .into_iter()
                .find(|t| t.id == format!("{scheme}-{mode}"));
            assert_eq!(info.map(|t| t.dark), Some(dark), "{scheme}-{mode}");
        }
    }
    // Les anciens identifiants restent lus.
    for old in ["catppuccin-latte", "nord", "u-fetch-dark-cb"] {
        assert!(set.get(old).is_ok(), "{old}");
    }
    let reference = set.get("u-fetch-light").unwrap();
    for id in &ids {
        let resolved = set.get(id).unwrap_or_else(|e| panic!("{id} : {e}"));
        assert_eq!(
            resolved.colors.len(),
            reference.colors.len(),
            "{id} : jetons colors"
        );
        assert_eq!(
            resolved.syntax.len(),
            reference.syntax.len(),
            "{id} : jetons syntax"
        );
        assert!(resolved.extends.is_none());
    }
    let light_cb = set.get("u-fetch-cb-light").unwrap();
    assert_eq!(
        light_cb.shapes.get("method.get").map(String::as_str),
        Some("●")
    );
    assert_eq!(
        light_cb.labels.get("status.5xx").map(String::as_str),
        Some("5xx")
    );
    let dark_cb = set.get("u-fetch-cb-dark").unwrap();
    assert!(dark_cb.shapes.contains_key("method.delete"));
    assert_eq!(
        dark_cb.labels.get("method.get").map(String::as_str),
        Some("GET")
    );
}

#[test]
fn extends_chains_across_user_and_builtin_schemes() {
    let dir = temp("extends");
    std::fs::write(
        dir.join("base.yaml"),
        "name: Base\ncolors:\n  bg: \"#101010\"\n  fg: \"#f0f0f0\"\nsyntax:\n  string: \"#11aa11\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("mid.yaml"),
        "extends: base\ncolors:\n  fg: \"#eeeeee\"\n  accent: \"#123456\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("leaf.yaml"),
        "name: Feuille\nextends: mid\ncolors:\n  bg: \"#ffffff\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("child.yaml"),
        "extends: u-fetch-dark\ncolors:\n  accent: \"#abcdef\"\n",
    )
    .unwrap();
    let set = ThemeSet::new(&dir);
    let leaf = set.get("leaf").unwrap();
    assert_eq!(leaf.name.as_deref(), Some("Feuille"));
    assert_eq!(leaf.colors.get("bg").map(String::as_str), Some("#ffffff"));
    assert_eq!(leaf.colors.get("fg").map(String::as_str), Some("#eeeeee"));
    assert_eq!(
        leaf.colors.get("accent").map(String::as_str),
        Some("#123456")
    );
    assert_eq!(
        leaf.syntax.get("string").map(String::as_str),
        Some("#11aa11")
    );
    assert!(!leaf.colors.contains_key("fg-muted"));
    let child = set.get("child").unwrap();
    assert_eq!(
        child.colors.get("accent").map(String::as_str),
        Some("#abcdef")
    );
    let dark = ThemeSet::new(temp("builtin-dark"))
        .get("u-fetch-dark")
        .unwrap();
    assert_eq!(child.colors.len(), dark.colors.len());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn extends_cycle_is_a_theme_extends_cycle_error() {
    let dir = temp("cycle");
    std::fs::write(dir.join("a.yaml"), "extends: b\n").unwrap();
    std::fs::write(dir.join("b.yaml"), "extends: a\n").unwrap();
    let set = ThemeSet::new(&dir);
    let error = set.get("a").unwrap_err();
    assert_eq!(error.code, "theme-extends-cycle");
    let chain = error.args.get("chain").expect("chaîne");
    assert!(format!("{chain:?}").contains("a") && format!("{chain:?}").contains("b"));
    let self_cycle = std::fs::write(dir.join("me.yaml"), "extends: me\n");
    self_cycle.unwrap();
    assert_eq!(set.get("me").unwrap_err().code, "theme-extends-cycle");
    let missing = set.get("absent").unwrap_err();
    assert_eq!(missing.code, "theme-not-found");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn imports_the_popular_vscode_theme_fixture() {
    let theme = theme::from_vscode(&fixture("vscode-one-dark-pro.json")).unwrap();
    assert_eq!(theme.name.as_deref(), Some("One Dark Pro"));
    assert_eq!(theme.colors.get("bg").map(String::as_str), Some("#282c34"));
    assert_eq!(theme.colors.get("fg").map(String::as_str), Some("#abb2bf"));
    assert_eq!(
        theme.colors.get("accent").map(String::as_str),
        Some("#4d78cc")
    );
    assert_eq!(
        theme.colors.get("accent-fg").map(String::as_str),
        Some("#ffffff")
    );
    assert_eq!(
        theme.colors.get("method.get").map(String::as_str),
        Some("#98c379")
    );
    assert_eq!(
        theme.colors.get("status.5xx").map(String::as_str),
        Some("#e06c75")
    );
    assert_eq!(
        theme.colors.get("git.conflict").map(String::as_str),
        Some("#c678dd")
    );
    assert_eq!(
        theme.syntax.get("comment").map(String::as_str),
        Some("#5c6370")
    );
    assert_eq!(
        theme.syntax.get("string").map(String::as_str),
        Some("#98c379")
    );
    assert_eq!(
        theme.syntax.get("number").map(String::as_str),
        Some("#d19a66")
    );
    assert_eq!(
        theme.syntax.get("keyword").map(String::as_str),
        Some("#c678dd")
    );
    assert_eq!(
        theme.syntax.get("function").map(String::as_str),
        Some("#61afef")
    );
    assert_eq!(theme.syntax.get("tag").map(String::as_str), Some("#e06c75"));
    assert_eq!(
        theme.syntax.get("attribute").map(String::as_str),
        Some("#d19a66")
    );
    assert_eq!(
        theme.syntax.get("property").map(String::as_str),
        Some("#e06c75")
    );
    assert_eq!(
        theme.syntax.get("variable").map(String::as_str),
        Some("#e06c75")
    );
    assert_eq!(
        theme.syntax.get("punctuation").map(String::as_str),
        Some("#abb2bf")
    );
    let base = ThemeSet::new(temp("import-base"))
        .get("u-fetch-dark")
        .unwrap();
    assert_eq!(theme.colors.len(), base.colors.len());
    assert_eq!(theme.syntax.len(), base.syntax.len());
    assert!(theme.extends.is_none());
}

#[test]
fn invalid_vscode_json_is_a_core_error() {
    let error = theme::from_vscode("{ pas du json").unwrap_err();
    assert_eq!(error.code, "theme-vscode-invalid");
    assert!(error.args.contains_key("message"));
}

#[test]
fn export_writes_yaml_that_parses_back() {
    let yaml = theme::to_yaml(&theme::from_vscode(&fixture("vscode-one-dark-pro.json")).unwrap());
    assert!(yaml.contains("bg: \"#282c34\""), "{yaml}");
    assert!(yaml.contains("comment: \"#5c6370\""), "{yaml}");
    let parsed = theme::parse(&yaml).unwrap();
    assert_eq!(parsed.name.as_deref(), Some("One Dark Pro"));
    assert_eq!(parsed.colors.get("bg").map(String::as_str), Some("#282c34"));
    assert_eq!(parsed.syntax.len(), 10);
}

#[test]
fn saves_lists_exports_and_removes_user_schemes() {
    let dir = temp("user");
    let set = ThemeSet::new(&dir);
    let mut theme = set.get("u-fetch-dark").unwrap();
    theme.name = Some("Mon thème".into());
    theme.colors.insert("accent".into(), "#7c5cff".into());
    let info = set.save("mon-theme", &theme).unwrap();
    assert_eq!(info.source, ThemeSource::User);
    assert_eq!(info.id, "mon-theme");
    assert_eq!(info.name.as_str(), "Mon thème");
    assert!(info.dark);
    assert!(dir.join("mon-theme.yaml").is_file());
    let listed: Vec<String> = set.list().into_iter().map(|i| i.id).collect();
    assert!(listed.contains(&"mon-theme".to_owned()));
    assert_eq!(listed.len(), theme::builtin_ids().len() + 1);
    let loaded = set.get("mon-theme").unwrap();
    assert_eq!(
        loaded.colors.get("accent").map(String::as_str),
        Some("#7c5cff")
    );
    let exported = set.export("mon-theme").unwrap();
    assert!(exported.contains("accent: \"#7c5cff\""), "{exported}");
    // Un identifiant intégré n'est jamais écrasé par un schéma utilisateur.
    let error = set.save("u-fetch-dark", &theme).unwrap_err();
    assert_eq!(error.code, "theme-builtin-readonly");
    let error = set.save("../evasion", &theme).unwrap_err();
    assert_eq!(error.code, "theme-invalid-id");
    set.remove("mon-theme").unwrap();
    assert!(!dir.join("mon-theme.yaml").exists());
    assert_eq!(set.remove("mon-theme").unwrap_err().code, "theme-not-found");
    assert_eq!(
        set.remove("u-fetch-dark").unwrap_err().code,
        "theme-builtin-readonly"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn watches_the_themes_directory() {
    let dir = temp("watch");
    let (tx, rx) = std::sync::mpsc::channel();
    let _watcher = theme::watch(&dir, move || {
        let _ = tx.send(());
    })
    .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    std::fs::write(
        dir.join("veille.yaml"),
        "name: Veille\ncolors:\n  bg: \"#000000\"\n",
    )
    .unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let set = ThemeSet::new(&dir);
    assert_eq!(set.get("veille").unwrap().name.as_deref(), Some("Veille"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn partial_scheme_can_omit_optional_sections() {
    let theme: Theme = theme::parse("name: Nu\n").unwrap();
    assert_eq!(theme.name.as_deref(), Some("Nu"));
    assert!(theme.colors.is_empty());
    assert!(theme.syntax.is_empty());
}
