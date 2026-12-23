//! Scan de secrets (plan 38) : allowlist du manifeste et conversion d'un secret
//! en variable secrète (valeur au trousseau, `{{nom}}` dans le fichier).

use uf_core::secret_scan::{self, convert_to_secret};
use uf_core::secrets::{MemSecretStore, SecretStore, secret_key};
use uf_core::variables;
use uf_store::storage::{MemStorage, Storage};

const TOKEN: &str = "ghp_aB3dE7gH1jK5mN9pQ2rS6tU0vW4xY8zAbC3d";

fn storage() -> MemStorage {
    let storage = MemStorage::new();
    storage
        .write("ufetch.yaml", b"format: 1\nid: C1\nname: Shop\n")
        .unwrap();
    storage
        .write(
            "environments/dev.yaml",
            b"format: 1\nid: ENV1\nname: dev\nvariables:\n  - name: baseUrl\n    value: https://api.example.test\n",
        )
        .unwrap();
    let request = format!(
        "format: 1\nid: R1\nname: Users\nmethod: GET\nurl: \"{{{{baseUrl}}}}/users\"\nheaders:\n  - name: Authorization\n    value: \"Bearer {TOKEN}\"\n"
    );
    storage
        .write("collection/users.req.yaml", request.as_bytes())
        .unwrap();
    storage
}

#[test]
fn allowlist_from_the_manifest_filters_findings_and_survives_canonical_save() {
    let storage = storage();
    let report = secret_scan::scan_collection(&storage).unwrap();
    assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
    assert_eq!(report.findings[0].rule, "github-pat");
    assert_eq!(report.findings[0].line, 8);
    assert_eq!(report.files, 3);
    assert!(secret_scan::set_allowed(&storage, "pas-une-empreinte", true).is_err());

    let fingerprint = report.findings[0].fingerprint.clone();
    let allow = secret_scan::set_allowed(&storage, &fingerprint, true).unwrap();
    assert_eq!(allow, vec![fingerprint.clone()]);
    let again = secret_scan::scan_collection(&storage).unwrap();
    assert!(
        again.findings.is_empty(),
        "allow={:?} findings={:?} manifest={:?}",
        secret_scan::allowlist(&storage),
        again.findings,
        String::from_utf8(storage.read("ufetch.yaml").unwrap()).unwrap()
    );
    let manifest = String::from_utf8(storage.read("ufetch.yaml").unwrap()).unwrap();
    assert!(manifest.contains("secretScan:\n  allow:\n"), "{manifest}");
    assert_eq!(secret_scan::allowlist(&storage), vec![fingerprint.clone()]);

    let allow = secret_scan::set_allowed(&storage, &fingerprint, false).unwrap();
    assert!(allow.is_empty());
    let manifest = String::from_utf8(storage.read("ufetch.yaml").unwrap()).unwrap();
    assert!(!manifest.contains("secretScan"), "{manifest}");
    assert_eq!(
        secret_scan::scan_collection(&storage)
            .unwrap()
            .findings
            .len(),
        1
    );
}

#[test]
fn conversion_removes_the_value_from_the_file_and_stores_it_in_the_keychain() {
    let storage = storage();
    let secrets = MemSecretStore::new();
    let report = secret_scan::scan_collection(&storage).unwrap();
    let finding = &report.findings[0];
    let converted = convert_to_secret(&storage, &secrets, "C1", "dev", finding, None).unwrap();
    assert_eq!(converted.name, "GITHUB_PAT");
    assert_eq!(converted.environment, "ENV1");
    assert_eq!(converted.environment_path, "environments/dev.yaml");

    let text = String::from_utf8(storage.read(&finding.path).unwrap()).unwrap();
    assert!(
        !text.contains(TOKEN),
        "la valeur est restée dans le fichier"
    );
    assert!(text.contains("value: \"Bearer {{GITHUB_PAT}}\""), "{text}");
    assert!(
        uf_store::file::read(uf_store::file::Kind::of(&finding.path).unwrap(), &text).is_ok(),
        "le fichier doit rester lisible après la conversion"
    );

    let key = secret_key("C1", "ENV1", "GITHUB_PAT");
    assert_eq!(secrets.get(&key).as_deref(), Some(TOKEN));
    let entries = variables::environment_entries(&storage);
    let variable = entries[0]
        .env
        .variables
        .iter()
        .find(|variable| variable.name == "GITHUB_PAT")
        .expect("variable secrète ajoutée");
    assert!(variable.secret);
    assert_eq!(variable.value, None);
    assert!(
        entries[0]
            .env
            .variables
            .iter()
            .any(|variable| variable.name == "baseUrl"),
        "les variables existantes sont conservées"
    );
    let env_file = String::from_utf8(storage.read("environments/dev.yaml").unwrap()).unwrap();
    assert!(!env_file.contains(TOKEN), "{env_file}");
    assert!(env_file.contains("secret: true"), "{env_file}");
    assert!(
        secret_scan::scan_collection(&storage)
            .unwrap()
            .findings
            .is_empty(),
        "plus aucun secret en clair après conversion"
    );

    // Le scan suivant ne retrouve plus rien, et la conversion d'une empreinte
    // périmée est refusée sans toucher au trousseau.
    let stale = convert_to_secret(&storage, &secrets, "C1", "dev", finding, None).unwrap_err();
    assert_eq!(stale.code, "secret-scan-stale");
}

#[test]
fn a_second_conversion_does_not_overwrite_an_existing_variable() {
    let storage = MemStorage::new();
    storage
        .write("ufetch.yaml", b"format: 1\nid: C1\nname: Shop\n")
        .unwrap();
    storage
        .write(
            "environments/dev.yaml",
            b"format: 1\nid: ENV1\nname: dev\nvariables: []\n",
        )
        .unwrap();
    let other = "ghp_Zz9Yy8Xx7Ww6Vv5Uu4Tt3Ss2Rr1Qq0PpOoNnMm";
    let first = format!("token: {TOKEN}\n");
    let second = format!("token: {other}\n");
    storage.write("a.txt", first.as_bytes()).unwrap();
    storage.write("b.txt", second.as_bytes()).unwrap();
    let secrets = MemSecretStore::new();
    let report = secret_scan::scan_collection(&storage).unwrap();
    assert_eq!(report.findings.len(), 2);
    let one = convert_to_secret(
        &storage,
        &secrets,
        "C1",
        "ENV1",
        &report.findings[0],
        Some("API_TOKEN"),
    )
    .unwrap();
    let two = convert_to_secret(
        &storage,
        &secrets,
        "C1",
        "ENV1",
        &report.findings[1],
        Some("API_TOKEN"),
    )
    .unwrap();
    assert_eq!(
        (one.name.as_str(), two.name.as_str()),
        ("API_TOKEN", "API_TOKEN_2")
    );
    assert_eq!(
        secrets
            .get(&secret_key("C1", "ENV1", "API_TOKEN"))
            .as_deref(),
        Some(TOKEN)
    );
    assert_eq!(
        secrets
            .get(&secret_key("C1", "ENV1", "API_TOKEN_2"))
            .as_deref(),
        Some(other)
    );
    let text = String::from_utf8(storage.read("b.txt").unwrap()).unwrap();
    assert_eq!(text, "token: \"{{API_TOKEN_2}}\"\n");
}

#[test]
fn conversion_rejects_a_finding_outside_the_collection_or_for_an_unknown_environment() {
    let storage = storage();
    let secrets = MemSecretStore::new();
    let report = secret_scan::scan_collection(&storage).unwrap();
    let finding = &report.findings[0];
    let missing = convert_to_secret(&storage, &secrets, "C1", "nope", finding, None).unwrap_err();
    assert_eq!(missing.code, "environment-unknown");
    let mut outside = finding.clone();
    outside.path = "../secret.txt".into();
    let refused = convert_to_secret(&storage, &secrets, "C1", "dev", &outside, None).unwrap_err();
    assert_eq!(refused.code, "secret-scan-path-invalid");
    assert!(
        secrets
            .get(&secret_key("C1", "ENV1", "GITHUB_PAT"))
            .is_none()
    );
}

#[test]
fn commit_checked_blocks_a_staged_secret_then_allows_it_with_the_flag_off() {
    use uf_store::storage::FsStorage;

    let root = std::env::temp_dir().join(format!("uf-core-scan-commit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let storage = FsStorage::new(&root);
    uf_core::git::init(&root).unwrap();
    storage
        .write("ufetch.yaml", b"format: 1\nid: C1\nname: Shop\n")
        .unwrap();
    storage
        .write(
            "environments/dev.yaml",
            b"format: 1\nid: ENV1\nname: dev\nvariables: []\n",
        )
        .unwrap();
    let request = format!(
        "format: 1\nid: R1\nname: Leak\nmethod: GET\nurl: https://api.example.test/\nheaders:\n  - name: Authorization\n    value: \"Bearer {TOKEN}\"\n"
    );
    storage
        .write("collection/leak.req.yaml", request.as_bytes())
        .unwrap();
    uf_core::git::stage(
        &root,
        &[
            "ufetch.yaml".to_owned(),
            "environments/dev.yaml".to_owned(),
            "collection/leak.req.yaml".to_owned(),
        ],
    )
    .unwrap();

    let blocked =
        secret_scan::commit_checked(&root, &storage, "feat: leak", false, true).unwrap_err();
    assert_eq!(blocked.code, "git-secret-scan");
    assert!(
        uf_core::git::log(&root, 1).unwrap().is_empty(),
        "aucun commit ne doit être créé"
    );

    // Réglage désactivé : le commit passe, comme avant le plan 38.
    secret_scan::commit_checked(&root, &storage, "feat: leak", false, false).unwrap();
    assert_eq!(
        uf_core::git::log(&root, 1).unwrap()[0].message,
        "feat: leak"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn scan_before_commit_is_enabled_by_default() {
    let settings = uf_model::settings::builtin("test");
    let git = settings.git.expect("réglages git par défaut");
    assert_eq!(git.scan_before_commit, Some(true));
}
