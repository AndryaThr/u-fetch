//! `ufetch secrets` d'équipe : édition par éditeur et gestion des destinataires.

mod common;

use std::path::Path;

use common::{Cli, Ran};
use uf_core::secrets::MemSecretStore;
use uf_core::team;
use uf_store::storage::{FsStorage, Storage};

struct Shop {
    memory: MemSecretStore,
    identity: String,
    public_key: String,
}

/// Collection avec un environnement `dev` et deux variables secrètes, sans destinataire.
fn shop(cli: &Cli) -> Shop {
    cli.write("shop/ufetch.yaml", "format: 1\nid: SHOP\nname: Shop\n");
    cli.write(
        "shop/environments/dev.yaml",
        concat!(
            "format: 1\nid: E1\nname: dev\nvariables:\n",
            "  - name: token\n    secret: true\n",
            "  - name: alt\n    secret: true\n",
        ),
    );
    let memory = MemSecretStore::new();
    let identity = team::identity_secret(&memory).unwrap();
    let public_key = team::public_key(&memory).unwrap();
    Shop {
        memory,
        identity,
        public_key,
    }
}

fn with_identity(cli: &Cli, identity: &str, args: &[&str]) -> Ran {
    let mut command = cli.command(args);
    command.env("UFETCH_AGE_IDENTITY", identity);
    Ran::from(command.output().unwrap())
}

fn assert_no_temp(work: &Path) {
    let log = work.join("editor-path.txt");
    let path = std::fs::read_to_string(&log).unwrap();
    assert!(
        !Path::new(path.trim()).exists(),
        "le fichier clair temporaire n'a pas été supprimé : {path}"
    );
}

#[cfg(windows)]
fn editor(cli: &Cli) -> String {
    let script = cli.write(
        "editor.ps1",
        concat!(
            "param([string]$Path)\n",
            "[IO.File]::WriteAllText($env:UFETCH_TEST_EDIT_PATH_FILE, $Path)\n",
            "if ($env:UFETCH_TEST_EDITOR_FAIL -eq '1') { exit 7 }\n",
            "[IO.File]::WriteAllText($Path, $env:UFETCH_TEST_CONTENT,",
            " (New-Object Text.UTF8Encoding($false)))\n",
        ),
    );
    let script = script.display().to_string();
    assert!(!script.chars().any(char::is_whitespace), "{script}");
    format!("powershell -NoProfile -ExecutionPolicy Bypass -File {script}")
}

#[cfg(unix)]
fn editor(cli: &Cli) -> String {
    use std::os::unix::fs::PermissionsExt;

    let script = cli.write(
        "editor.sh",
        concat!(
            "#!/bin/sh\n",
            "printf '%s' \"$1\" > \"$UFETCH_TEST_EDIT_PATH_FILE\"\n",
            "if [ \"$UFETCH_TEST_EDITOR_FAIL\" = 1 ]; then exit 7; fi\n",
            "printf '%s' \"$UFETCH_TEST_CONTENT\" > \"$1\"\n",
        ),
    );
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let script = script.display().to_string();
    assert!(!script.chars().any(char::is_whitespace), "{script}");
    script
}

/// Lance `secrets edit dev` avec un éditeur scripté, isolé dans le dossier de travail.
fn edit(cli: &Cli, identity: &str, content: &str, fail: bool) -> Ran {
    let editor = editor(cli);
    let log = cli.work().join("editor-path.txt");
    let _ = std::fs::remove_file(&log);
    let mut command = cli.command(&[
        "secrets",
        "edit",
        "dev",
        "-c",
        "shop",
        "--output-format",
        "json",
    ]);
    command
        .env("UFETCH_AGE_IDENTITY", identity)
        .env_remove("VISUAL")
        .env("EDITOR", editor)
        .env("UFETCH_TEST_CONTENT", content)
        .env("UFETCH_TEST_EDIT_PATH_FILE", &log);
    if fail {
        command.env("UFETCH_TEST_EDITOR_FAIL", "1");
    }
    Ran::from(command.output().unwrap())
}

fn store(cli: &Cli) -> FsStorage {
    FsStorage::new(cli.work().join("shop"))
}

/// Ajoute alice (l'identité du test) comme destinataire via le cœur.
fn add_alice(cli: &Cli, shop: &Shop) {
    team::add_recipient(&store(cli), &shop.memory, "alice", &shop.public_key).unwrap();
}

#[test]
fn edit_creates_updates_and_clears_without_showing_or_logging_values() {
    let cli = Cli::new();
    let shop = shop(&cli);
    let no_recipient = edit(&cli, &shop.identity, "token: sans-destinataire\n", false);
    assert_eq!(no_recipient.code, 1, "{no_recipient:#?}");
    assert!(
        no_recipient.err.contains("secret-team-no-recipient"),
        "{no_recipient:#?}"
    );
    assert!(!cli.work().join("editor-path.txt").exists());
    assert!(!store(&cli).exists("environments/dev.secrets.age"));
    add_alice(&cli, &shop);

    let created = edit(
        &cli,
        &shop.identity,
        "token: s3cret-tres-confidentiel\nalt: deuxieme-valeur\n",
        false,
    );
    assert_eq!(created.code, 0, "{created:#?}");
    assert_eq!(
        created.json(),
        serde_json::json!({"environment": "dev", "secrets": 2})
    );
    assert!(!created.out.contains("s3cret-tres-confidentiel"));
    assert!(!created.err.contains("s3cret-tres-confidentiel"));
    assert!(!created.out.contains("deuxieme-valeur"));
    assert_no_temp(&cli.work());
    let map = team::read_team_map(&store(&cli), "environments/dev.yaml", &shop.memory)
        .unwrap()
        .unwrap();
    assert_eq!(map.len(), 2);
    assert_eq!(
        map.get("token").map(String::as_str),
        Some("s3cret-tres-confidentiel")
    );
    assert_eq!(map.get("alt").map(String::as_str), Some("deuxieme-valeur"));
    let ciphertext = std::fs::read(cli.work().join("shop/environments/dev.secrets.age")).unwrap();
    let text = String::from_utf8_lossy(&ciphertext);
    assert!(!text.contains("s3cret-tres-confidentiel"));
    assert!(!text.contains("deuxieme-valeur"));

    // Modifier une valeur et retirer l'autre entrée.
    let updated = edit(&cli, &shop.identity, "token: valeur-renouvelee\n", false);
    assert_eq!(updated.code, 0, "{updated:#?}");
    assert_eq!(updated.json()["secrets"], 1);
    assert!(!updated.out.contains("valeur-renouvelee"));
    let map = team::read_team_map(&store(&cli), "environments/dev.yaml", &shop.memory)
        .unwrap()
        .unwrap();
    assert_eq!(map.len(), 1);
    assert_eq!(
        map.get("token").map(String::as_str),
        Some("valeur-renouvelee")
    );

    // Une variable non déclarée secrète est refusée sans toucher au fichier chiffré.
    let ciphertext = std::fs::read(cli.work().join("shop/environments/dev.secrets.age")).unwrap();
    let undeclared = edit(&cli, &shop.identity, "token: garde\ninconnue: x\n", false);
    assert_eq!(undeclared.code, 1, "{undeclared:#?}");
    assert!(
        undeclared.err.contains("cli-secret-undeclared"),
        "{undeclared:#?}"
    );
    assert!(!undeclared.err.contains("garde"));
    assert_no_temp(&cli.work());
    assert_eq!(
        std::fs::read(cli.work().join("shop/environments/dev.secrets.age")).unwrap(),
        ciphertext
    );

    // Une valeur vide est refusée de la même manière.
    let empty = edit(&cli, &shop.identity, "token:\n", false);
    assert_eq!(empty.code, 1, "{empty:#?}");
    assert!(empty.err.contains("cli-secret-empty"), "{empty:#?}");
    assert_eq!(
        std::fs::read(cli.work().join("shop/environments/dev.secrets.age")).unwrap(),
        ciphertext
    );

    // Vider le fichier retire le fichier chiffré.
    let cleared = edit(&cli, &shop.identity, "", false);
    assert_eq!(cleared.code, 0, "{cleared:#?}");
    assert_eq!(cleared.json()["secrets"], 0);
    assert_no_temp(&cli.work());
    assert!(!store(&cli).exists("environments/dev.secrets.age"));
    assert!(
        team::read_team_map(&store(&cli), "environments/dev.yaml", &shop.memory)
            .unwrap()
            .is_none()
    );
}

#[test]
fn an_editor_failure_keeps_the_ciphertext_and_deletes_the_temporary_file() {
    let cli = Cli::new();
    let shop = shop(&cli);
    add_alice(&cli, &shop);
    edit(&cli, &shop.identity, "token: initial\n", false);
    let before = std::fs::read(cli.work().join("shop/environments/dev.secrets.age")).unwrap();

    let failed = edit(&cli, &shop.identity, "token: remplacement\n", true);
    assert_eq!(failed.code, 1, "{failed:#?}");
    assert!(failed.err.contains("cli-editor-failed"), "{failed:#?}");
    assert_no_temp(&cli.work());
    assert_eq!(
        std::fs::read(cli.work().join("shop/environments/dev.secrets.age")).unwrap(),
        before
    );
    let map = team::read_team_map(&store(&cli), "environments/dev.yaml", &shop.memory)
        .unwrap()
        .unwrap();
    assert_eq!(map.get("token").map(String::as_str), Some("initial"));
}

#[test]
fn recipients_add_and_remove_reencrypt_and_refuse_the_last_recipient() {
    let cli = Cli::new();
    let alice = shop(&cli);
    let bob = MemSecretStore::new();
    let bob_public = team::public_key(&bob).unwrap();

    let added = with_identity(
        &cli,
        &alice.identity,
        &[
            "secrets",
            "recipients",
            "add",
            "alice",
            &alice.public_key,
            "-c",
            "shop",
            "--output-format",
            "json",
        ],
    );
    assert_eq!(added.code, 0, "{added:#?}");

    // `secrets set --team` passe aussi par le fichier chiffré et ne montre pas la valeur.
    let mut set = cli.command(&[
        "secrets",
        "set",
        "token",
        "--team",
        "--from-env",
        "TEAM_TEST_VALUE",
        "-e",
        "dev",
        "-c",
        "shop",
    ]);
    let set = Ran::from(
        set.env("UFETCH_AGE_IDENTITY", &alice.identity)
            .env("TEAM_TEST_VALUE", "merveilleux")
            .output()
            .unwrap(),
    );
    assert_eq!(set.code, 0, "{set:#?}");
    assert!(!set.out.contains("merveilleux") && !set.err.contains("merveilleux"));
    assert!(team::read_team_map(&store(&cli), "environments/dev.yaml", &bob).is_err());

    let added_bob = with_identity(
        &cli,
        &alice.identity,
        &[
            "secrets",
            "recipients",
            "add",
            "bob",
            &bob_public,
            "-c",
            "shop",
        ],
    );
    assert_eq!(added_bob.code, 0, "{added_bob:#?}");
    let from_bob = team::read_team_map(&store(&cli), "environments/dev.yaml", &bob)
        .unwrap()
        .unwrap();
    assert_eq!(
        from_bob.get("token").map(String::as_str),
        Some("merveilleux")
    );
    assert_eq!(team::manifest(&store(&cli)).unwrap().recipients.len(), 2);

    let removed_bob = with_identity(
        &cli,
        &alice.identity,
        &["secrets", "recipients", "remove", &bob_public, "-c", "shop"],
    );
    assert_eq!(removed_bob.code, 0, "{removed_bob:#?}");
    assert!(team::read_team_map(&store(&cli), "environments/dev.yaml", &bob).is_err());
    let from_alice = team::read_team_map(&store(&cli), "environments/dev.yaml", &alice.memory)
        .unwrap()
        .unwrap();
    assert_eq!(
        from_alice.get("token").map(String::as_str),
        Some("merveilleux")
    );

    let last = with_identity(
        &cli,
        &alice.identity,
        &[
            "secrets",
            "recipients",
            "remove",
            &alice.public_key,
            "-c",
            "shop",
            "--output-format",
            "json",
        ],
    );
    assert_eq!(last.code, 1, "{last:#?}");
    assert!(last.err.contains("secret-team-no-recipient"), "{last:#?}");
    assert_eq!(team::manifest(&store(&cli)).unwrap().recipients.len(), 1);
    assert!(team::read_team_map(&store(&cli), "environments/dev.yaml", &alice.memory).is_ok());
}

#[test]
fn edit_takes_the_environment_as_its_only_positional_argument() {
    let cli = Cli::new();
    let help = cli.run(&["secrets", "edit", "--help"]);
    assert_eq!(help.code, 0, "{help:#?}");
    assert!(help.out.contains("Usage: ufetch secrets edit"), "{help:#?}");
    assert!(help.out.contains("<environment>"), "{help:#?}");
    assert!(help.out.contains("--collection"), "{help:#?}");

    let extra = cli.run(&["secrets", "edit", "dev", "valeur", "-c", "shop"]);
    assert_eq!(extra.code, 2, "{extra:#?}");
    let missing = cli.run(&["secrets", "edit", "-c", "shop"]);
    assert_eq!(missing.code, 2, "{missing:#?}");
}
