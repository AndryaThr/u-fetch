//! Secrets d'équipe `age` (plan 15, lot P2).

use uf_core::secrets::{MemSecretStore, SecretStore};
use uf_core::team;
use uf_core::variables::{load_variables, set_active_environment};
use uf_store::storage::{FsStorage, Storage};

fn storage(name: &str) -> FsStorage {
    let root = std::env::temp_dir().join(format!("uf-core-team-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    storage
        .write("ufetch.yaml", b"format: 1\nid: C1\nname: Shop\n")
        .unwrap();
    storage
        .write(
            "environments/dev.yaml",
            b"format: 1\nid: ENV1\nname: dev\nvariables:\n  - name: token\n    secret: true\n",
        )
        .unwrap();
    storage
        .write(
            "collection/x.req.yaml",
            b"format: 1\nid: R1\nname: X\nmethod: GET\nurl: https://example.test/\n",
        )
        .unwrap();
    storage
}

#[test]
fn encrypted_for_two_recipients_readable_by_both_not_the_third() {
    let alice = MemSecretStore::new();
    let bob = MemSecretStore::new();
    let carol = MemSecretStore::new();
    let alice_pub = team::public_key(&alice).unwrap();
    let bob_pub = team::public_key(&bob).unwrap();
    let _carol_pub = team::public_key(&carol).unwrap();
    // L'identité est générée une fois puis relue.
    assert_eq!(board_key(&alice), alice_pub);

    let plaintext = b"token: super-valeur-secrete\n";
    let ciphertext = team::encrypt(&[alice_pub, bob_pub], plaintext).unwrap();
    assert!(!String::from_utf8_lossy(&ciphertext).contains("super-valeur-secrete"));

    let alice_secret = team::identity_secret(&alice).unwrap();
    let bob_secret = team::identity_secret(&bob).unwrap();
    let carol_secret = team::identity_secret(&carol).unwrap();
    assert_eq!(
        team::decrypt(&alice_secret, &ciphertext).unwrap(),
        plaintext
    );
    assert_eq!(team::decrypt(&bob_secret, &ciphertext).unwrap(), plaintext);
    let refused = team::decrypt(&carol_secret, &ciphertext).unwrap_err();
    assert_eq!(refused.code, "secret-team-decrypt");
}

fn board_key(secrets: &dyn SecretStore) -> String {
    team::public_key(secrets).unwrap()
}

#[test]
fn team_file_roundtrip_recipients_reencryption_and_resolution() {
    let store = storage("flow");
    let alice = MemSecretStore::new();
    let bob = MemSecretStore::new();
    let carol = MemSecretStore::new();
    let alice_pub = team::public_key(&alice).unwrap();
    let bob_pub = team::public_key(&bob).unwrap();
    let _carol_pub = team::public_key(&carol).unwrap();

    team::add_recipient(&store, &alice, "alice", &alice_pub).unwrap();
    team::add_recipient(&store, &alice, "bob", &bob_pub).unwrap();
    let manifest = team::manifest(&store).unwrap();
    assert_eq!(manifest.recipients.len(), 2);
    assert_eq!(manifest.recipients[1].name, "bob");
    // Ajout idempotent.
    team::add_recipient(&store, &alice, "bob", &bob_pub).unwrap();
    assert_eq!(team::manifest(&store).unwrap().recipients.len(), 2);

    team::set_team_secret(
        &store,
        &alice,
        "environments/dev.yaml",
        "token",
        Some("equipe-secrete"),
    )
    .unwrap();
    assert!(store.exists("environments/dev.secrets.age"));
    let ciphertext = store.read("environments/dev.secrets.age").unwrap();
    assert!(!String::from_utf8_lossy(&ciphertext).contains("equipe-secrete"));

    let from_alice = team::read_team_map(&store, "environments/dev.yaml", &alice)
        .unwrap()
        .unwrap();
    assert_eq!(
        from_alice.get("token").map(String::as_str),
        Some("equipe-secrete")
    );
    let from_bob = team::read_team_map(&store, "environments/dev.yaml", &bob)
        .unwrap()
        .unwrap();
    assert_eq!(
        from_bob.get("token").map(String::as_str),
        Some("equipe-secrete")
    );
    assert!(
        team::read_team_map(&store, "environments/dev.yaml", &carol).is_err(),
        "un tiers ne doit pas déchiffrer"
    );

    // La résolution de variable utilise le fichier d'équipe si le trousseau n'a rien.
    set_active_environment(&store, Some("ENV1")).unwrap();
    let loaded = load_variables(
        &store,
        "collection/x.req.yaml",
        &[],
        &alice,
        "C1",
        Vec::new(),
    )
    .unwrap();
    let resolved = loaded.resolver.resolve("token").unwrap();
    assert_eq!(resolved.value, "equipe-secrete");
    assert!(resolved.secret);
    assert!(loaded.missing_secrets.is_empty());
    let state = uf_core::variables::state(&store, "C1", &[], &alice).unwrap();
    assert!(state.environments[0].variables[0].defined);

    let before = team::state(&store, &alice).unwrap();
    assert_eq!(before.recipients.len(), 2);
    assert_eq!(before.files, vec!["environments/dev.secrets.age"]);
    assert_eq!(before.public_key, alice_pub);

    // Retirer bob re-chiffre le fichier : il ne peut plus le lire.
    team::remove_recipient(&store, &alice, "bob").unwrap();
    assert_eq!(team::manifest(&store).unwrap().recipients.len(), 1);
    assert!(team::read_team_map(&store, "environments/dev.yaml", &bob).is_err());
    let still = team::read_team_map(&store, "environments/dev.yaml", &alice)
        .unwrap()
        .unwrap();
    assert_eq!(
        still.get("token").map(String::as_str),
        Some("equipe-secrete")
    );

    // Une valeur None retire le secret ; le fichier disparaît quand il est vide.
    team::set_team_secret(&store, &alice, "environments/dev.yaml", "token", None).unwrap();
    assert!(!store.exists("environments/dev.secrets.age"));
    let loaded = load_variables(
        &store,
        "collection/x.req.yaml",
        &[],
        &alice,
        "C1",
        Vec::new(),
    )
    .unwrap();
    assert!(loaded.resolver.resolve("token").is_none());
    assert_eq!(loaded.missing_secrets.len(), 1);

    let _ = std::fs::remove_dir_all(store_root(&store));
}

fn store_root(store: &FsStorage) -> std::path::PathBuf {
    // Le chemin est le parent du répertoire courant de test ; on le retrouve par le fichier témoin.
    let _ = store;
    std::env::temp_dir().join(format!("uf-core-team-flow-{}", std::process::id()))
}

#[test]
fn team_file_requires_recipients_and_valid_keys() {
    let store = storage("errors");
    let alice = MemSecretStore::new();
    let error = team::set_team_secret(&store, &alice, "environments/dev.yaml", "token", Some("x"))
        .unwrap_err();
    assert_eq!(error.code, "secret-team-no-recipient");
    let error = team::add_recipient(&store, &alice, "mauvais", "pas-une-cle-age").unwrap_err();
    assert_eq!(error.code, "secret-recipient-invalid");
    let _ = std::fs::remove_dir_all(
        std::env::temp_dir().join(format!("uf-core-team-errors-{}", std::process::id())),
    );
}
