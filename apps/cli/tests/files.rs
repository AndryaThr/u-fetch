//! Commandes sans réseau : fichiers, paramètres, liste, profils.

mod common;

use common::Cli;

const UNSORTED: &str = "name: Echo\nformat: 1\nid: R1\nurl: https://example.test\nmethod: GET\n";

fn shop(cli: &Cli) {
    cli.write("shop/ufetch.yaml", "format: 1\nid: SHOP\nname: Shop\n");
    cli.write("shop/collection/_folder.yaml", "format: 1\nid: ROOT\n");
    cli.write("shop/collection/echo.req.yaml", UNSORTED);
}

#[test]
fn fmt_checks_then_rewrites() {
    let cli = Cli::new();
    shop(&cli);
    let checked = cli.run(&["fmt", "shop", "--check"]).expect(1);
    assert_eq!(checked.out.trim(), "collection/echo.req.yaml");
    assert_eq!(cli.read("shop/collection/echo.req.yaml"), UNSORTED);
    cli.run(&["fmt", "shop"]).expect(0);
    assert!(
        cli.read("shop/collection/echo.req.yaml")
            .starts_with("format: 1\nid: R1\n")
    );
    cli.run(&["fmt", "shop", "--check"]).expect(0);
    // Une note est remise en ordre comme les autres fichiers.
    let note = "shop/notes/01JFQ40N0TE000000000000001.note.yaml";
    cli.write(
        note,
        "text: Bonjour\nid: 01JFQ40N0TE000000000000001\nformat: 1\n",
    );
    cli.run(&["fmt", "shop"]).expect(0);
    assert!(
        cli.read(note)
            .starts_with("format: 1\nid: 01JFQ40N0TE000000000000001\n")
    );

    cli.write("shop/collection/broken.req.yaml", "format: 1\nid: [\n");
    let broken = cli.run(&["fmt", "shop"]).expect(1);
    assert!(broken.err.contains("broken.req.yaml"), "{broken:#?}");
}

#[test]
fn export_convert_and_import_keep_the_requests() {
    let cli = Cli::new();
    shop(&cli);
    cli.run(&["export", "shop", "-o", "shop.json"]).expect(0);
    cli.run(&["convert", "shop.json", "-o", "copy"]).expect(0);
    assert!(
        cli.read("copy/collection/echo.req.yaml")
            .contains("https://example.test")
    );
    let imported = cli.run(&[
        "import",
        "shop.json",
        "--into",
        "copy",
        "--output-format",
        "json",
    ]);
    assert_eq!(imported.expect(0).json()["import"]["requests"], 1);
    cli.run(&["import", "shop.json", "--directory", "new"])
        .expect(0);
    assert!(cli.work().join("new/.git").is_dir());
    let list = cli
        .run(&["collections", "list", "--output-format", "json"])
        .expect(0)
        .json();
    assert_eq!(list[0]["name"], "Shop");
    assert_eq!(list[0]["trusted"], false);
    cli.run(&["convert", "shop", "-o", "x"]).expect(1);
}

#[test]
fn settings_are_written_where_asked() {
    let cli = Cli::new();
    shop(&cli);
    let key = "requestDefaults.timeoutMs";
    cli.run(&["settings", "set", key, "1234"]).expect(0);
    assert_eq!(
        cli.run(&["settings", "get", key]).expect(0).out.trim(),
        "1234"
    );
    let at = ["--scope", "collection", "-c", "shop"];
    cli.run(&[&["settings", "set", key, "99"], &at[..]].concat())
        .expect(0);
    assert!(cli.read("shop/ufetch.yaml").contains("timeoutMs: 99"));
    assert_eq!(
        cli.run(&["settings", "get", key]).expect(0).out.trim(),
        "1234"
    );
    let refused = cli
        .run(&["settings", "set", "requestDefaults.timeoutMS", "1"])
        .expect(2);
    assert!(refused.err.contains(key), "{refused:#?}");
    cli.run(&["settings", "set", key, "soon"]).expect(2);
    cli.run(&["settings", "reset", key]).expect(0);
    let path = cli.run(&["settings", "path"]).expect(0);
    assert!(
        path.out
            .trim()
            .starts_with(&cli.data().display().to_string()),
        "{path:#?}"
    );
}

#[test]
fn the_list_of_collections_is_managed() {
    let cli = Cli::new();
    cli.run(&["collections", "new", "Pets"]).expect(0);
    cli.run(&["collections", "tag", "Pets", "demo", "test"])
        .expect(0);
    cli.run(&["collections", "fav", "pets"]).expect(0);
    let list = cli.run(&["collections", "list"]).expect(0);
    assert!(
        list.out.contains("★ Pets") && list.out.contains("#demo"),
        "{list:#?}"
    );
    cli.run(&["collections", "export", "-o", "list.yaml"])
        .expect(0);
    // Aucun dépôt distant : supprimer les fichiers perdrait le travail.
    let refused = cli
        .run(&["collections", "remove", "Pets", "--delete-files"])
        .expect(1);
    assert!(refused.err.contains("Pets"), "{refused:#?}");
    cli.run(&["collections", "remove", "Pets"]).expect(0);
    let unknown = cli.run(&["collections", "remove", "Pets"]).expect(1);
    assert!(unknown.err.contains("Pets"), "{unknown:#?}");
    cli.run(&["collections", "import", "list.yaml"]).expect(0);
    let list = cli.run(&["collections", "list"]).expect(0);
    assert!(list.out.contains("★ Pets"), "{list:#?}");
}

#[test]
fn configure_writes_a_profile_that_can_be_used() {
    let cli = Cli::new();
    shop(&cli);
    let words = [
        "configure",
        "ci.profile.yaml",
        "--command",
        "fmt",
        "--target",
        "shop",
        "--check",
    ];
    cli.run(&words).expect(0);
    assert_eq!(
        cli.read("ci.profile.yaml"),
        "command: fmt\ntarget: ./shop\ncheck: true\n"
    );
    cli.run(&["-p", "ci.profile.yaml"]).expect(1);
    cli.run(&["-p", "ci.profile.yaml", "--check=false"])
        .expect(0);
    // Un profil existant est complété, sans redonner la commande.
    cli.run(&[
        "configure",
        "copy.json",
        "--from",
        "ci.profile.yaml",
        "--quiet",
    ])
    .expect(0);
    let copy: serde_json::Value = serde_json::from_str(&cli.read("copy.json")).unwrap();
    assert_eq!(copy["quiet"], true);
    assert_eq!(copy["check"], true);
    let token = format!("env-var=key=ghp_{}", "a1B2".repeat(9));
    let words = [
        "configure",
        "bad.yaml",
        "--command",
        "run",
        &format!("--{token}"),
    ];
    cli.run(&words).expect(2);
    assert!(!cli.work().join("bad.yaml").exists());
    // Profil par défaut : appliqué sans `-p`, quand la commande connaît l'option.
    cli.run(&["configure", "--default", "--command", "fmt", "--check"])
        .expect(0);
    cli.write("shop/collection/echo.req.yaml", UNSORTED);
    cli.run(&["fmt", "shop"]).expect(1);
    cli.run(&["migrate", "shop"]).expect(0);
}

#[test]
fn errors_are_stable_for_machines() {
    let cli = Cli::new();
    let failed = cli
        .run(&["run", "nowhere", "--output-format", "json"])
        .expect(1);
    let error: serde_json::Value = serde_json::from_str(&failed.err).unwrap();
    assert_eq!(error["code"], "cli-target-unknown");
    let failed = cli.run(&["rnu", "--output-format", "json"]).expect(2);
    let error: serde_json::Value = serde_json::from_str(&failed.err).unwrap();
    assert_eq!(error["code"], "cli-command-unknown");
    cli.run(&["--version"]).expect(0);
    let french = cli.run(&["run", "nowhere", "--lang", "fr"]).expect(1);
    assert!(french.err.contains("Erreur"), "{french:#?}");
    let output = cli
        .command(&["fmt", "nowhere"])
        .env("UFETCH_LANG", "es")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("colección"));
}

/// Chaque format écrit par `export` se relit, et la collection entière emporte ses
/// environnements ; un fichier voisin n'est jamais remplacé.
#[test]
fn every_export_format_reads_back() {
    let cli = Cli::new();
    shop(&cli);
    cli.write(
        "shop/environments/dev.yaml",
        "format: 1\nid: E1\nname: dev\nvariables:\n  - name: who\n    value: dev\n",
    );
    for (format, file) in [
        ("postman", "a/shop.json"),
        ("opencollection", "b/shop.yml"),
        ("insomnia-v5", "c/shop.yaml"),
        ("hoppscotch", "d/shop.json"),
        ("httpie", "e/shop.json"),
        ("http-file", "f/shop.http"),
    ] {
        let args = ["export", "shop", "--format", format, "-o", file];
        cli.run(&args).expect(0);
        let copy = format!("copy-{format}");
        cli.run(&["convert", file, "-o", &copy]).expect(0);
        let found = std::fs::read_dir(cli.work().join(&copy).join("collection")).unwrap();
        let texts: Vec<String> = found
            .flatten()
            .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
            .collect();
        assert!(
            texts
                .iter()
                .any(|text| text.contains("https://example.test")),
            "{format}: {texts:?}"
        );
    }
    assert!(cli.read("f/http-client.env.json").contains("dev"));
    let again = [
        "export",
        "shop",
        "--format",
        "http-file",
        "-o",
        "f/other.http",
    ];
    let refused = cli.run(&again).expect(1);
    assert!(refused.err.contains("already exists"), "{refused:?}");
    assert!(!cli.work().join("f/other.http").exists());
    let alone = ["export", "shop/environments/dev.yaml", "--format", "httpie"];
    cli.run(&alone).expect(1);
}

/// Un export de compte Postman crée une collection par collection.
#[test]
fn an_account_export_creates_several_collections() {
    let cli = Cli::new();
    let dump = include_str!("../../../crates/uf-convert/tests/corpus/postman-dump/compte.json");
    cli.write("dump.json", dump);
    let args = ["import", "dump.json", "--output-format", "json"];
    let out = cli.run(&args).expect(0).json();
    let count = out["import"]["collections"].as_u64().unwrap();
    assert!(count > 1);
    let list = ["collections", "list", "--output-format", "json"];
    let list = cli.run(&list).expect(0).json();
    assert_eq!(list.as_array().unwrap().len() as u64, count);
    let refused = cli.run(&["convert", "dump.json", "-o", "x"]).expect(1);
    assert!(refused.err.contains("collections"), "{refused:?}");
}

#[test]
fn docs_writes_the_site_and_says_where() {
    let cli = Cli::new();
    shop(&cli);
    let done = cli.run(&["docs", "shop", "-o", "site"]).expect(0);
    assert!(done.out.contains("site"), "{done:#?}");
    assert!(
        !done.out.contains("cli-"),
        "message non traduit : {done:#?}"
    );
    assert!(cli.read("site/index.html").contains("Echo"));
}
