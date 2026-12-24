//! Contrats OpenAPI (plan 54) : chaque écart volontaire de `/v2/…` est
//! détecté, les routes documentées passent, et le diff GraphQL v1/v2 classe
//! chaque changement.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use uf_convert::Input;
use uf_core::collections::Collections;
use uf_core::convert::graphql_schema;
use uf_core::exec::HttpEngine;
use uf_core::graphql_diff::{Severity, graphql_schema_diff};
use uf_core::runner::{ItemResult, Pipeline, RunPlan, plan_items};
use uf_core::script::ScriptPool;
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_core::{graphql, import};
use uf_testkit::TestServer;

struct Fixture {
    root: PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: MemSecretStore,
    collections: Collections,
    collection_id: String,
    engine: Arc<HttpEngine>,
    pool: ScriptPool,
}

fn open(server: &TestServer, name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("uf-core-contract-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let text = Command::new("curl")
        .args(["-s", &format!("{}/openapi.json", server.url())])
        .output()
        .unwrap();
    let text = String::from_utf8(text.stdout).unwrap();
    let import = import::preview_one(&Input::new("openapi.json", text)).unwrap();
    import::apply_new(&import, &root).unwrap();
    let tree = Tree::open(&root);
    tree.reconcile().unwrap();
    let collections = Collections::in_memory().unwrap();
    let added = collections.add(&root).unwrap();
    let collection_id = added.collection.row.id.clone();
    Fixture {
        settings: SettingsStore::new(SettingsFiles {
            install: None,
            user: root.join("absent.yaml"),
        }),
        secrets: MemSecretStore::new(),
        collections,
        collection_id,
        engine: Arc::new(HttpEngine::start()),
        pool: ScriptPool::new(Some(1)),
        tree,
        root,
    }
}

fn path_of(tree: &Tree, name: &str) -> String {
    tree.snapshot()
        .entries
        .iter()
        .find(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("requête {name} absente"))
        .path
        .clone()
}

fn play(fixture: &Fixture, paths: &[String]) -> Vec<ItemResult> {
    let engine = fixture.engine.clone();
    let pipeline = Pipeline {
        tree: &fixture.tree,
        settings: &fixture.settings,
        collections: Some(&fixture.collections),
        pool: &fixture.pool,
        secrets: &fixture.secrets,
        send: Arc::new(move |request| uf_core::send::wait(&engine, request)),
        realtime: None,
        collection_id: fixture.collection_id.clone(),
        overrides: Default::default(),
    };
    let items = plan_items(&fixture.tree, paths).unwrap();
    let plan = RunPlan::new(items);
    uf_core::runner::run(
        &pipeline,
        &plan,
        "RUN1",
        Arc::new(AtomicBool::new(false)),
        Arc::default(),
        |_| {},
    )
    .results
}

fn contract_of<'a>(result: &'a ItemResult) -> &'a uf_core::runner::RunnerTest {
    result
        .tests
        .iter()
        .find(|test| test.name == "contract")
        .unwrap_or_else(|| {
            panic!(
                "pas de test contract pour {}: {:?}",
                result.name, result.tests
            )
        })
}

#[test]
fn every_deliberate_mismatch_is_reported_without_false_positive() {
    let server = TestServer::start().unwrap();
    let fixture = open(&server, "mismatch");
    let cases = [
        ("Contrat : champ manquant", "field-missing"),
        ("Contrat : type différent", "type"),
        ("Contrat : statut non documenté", "status-undocumented"),
        ("Contrat : propriété en trop", "property-extra"),
    ];
    let mut paths: Vec<String> = cases
        .iter()
        .map(|(name, _)| path_of(&fixture.tree, name))
        .collect();
    paths.push(path_of(&fixture.tree, "Health"));
    let results = play(&fixture, &paths);
    for (at, (name, code)) in cases.iter().enumerate() {
        let test = contract_of(&results[at]);
        assert!(!test.passed, "{name}: {test:?}");
        // Sans failOnMismatch, l'écart est signalé mais le test est ignoré du bilan.
        assert!(test.skipped, "{name}: {test:?}");
        let error = test.error.as_deref().unwrap_or_default();
        assert!(error.contains(code), "{name}: {error}");
    }
    let health = contract_of(&results[4]);
    assert!(health.passed, "faux positif sur /health: {health:?}");

    // `contracts.failOnMismatch` fait échouer le test.
    let manifest = fixture.root.join("ufetch.yaml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text.push_str("settings:\n  contracts:\n    failOnMismatch: true\n");
    std::fs::write(&manifest, text).unwrap();
    let results = play(
        &fixture,
        &[path_of(&fixture.tree, "Contrat : champ manquant")],
    );
    let test = contract_of(&results[0]);
    assert!(!test.passed && !test.skipped, "{test:?}");
    let _ = std::fs::remove_dir_all(&fixture.root);
}

fn post_graphql(url: &str, query: &str) -> String {
    let body = serde_json::json!({ "query": query }).to_string();
    let mut child = Command::new("curl")
        .args([
            "-s",
            "-X",
            "POST",
            "-H",
            "content-type: application/json",
            "-H",
            "authorization: Bearer test-graphql-admin",
            "--data-binary",
            "@-",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(body.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn graphql_v1_to_v2_diff_classifies_each_change() {
    let server = TestServer::start().unwrap();
    let v1 = post_graphql(
        &format!("{}/graphql", server.url()),
        graphql_schema::INTROSPECTION_QUERY,
    );
    let v2 = post_graphql(
        &format!("{}/graphql/v2", server.url()),
        graphql_schema::INTROSPECTION_QUERY,
    );
    let sdl1 = graphql::schema_from_introspection(v1.as_bytes()).unwrap();
    let sdl2 = graphql::schema_from_introspection(v2.as_bytes()).unwrap();
    let changes = graphql_schema_diff(&sdl1, &sdl2).unwrap();
    let at = |kind: &str, needle: &str| {
        changes
            .iter()
            .find(|change| change.kind == kind && change.path.contains(needle))
            .unwrap_or_else(|| panic!("{kind} {needle}: {changes:#?}"))
            .severity
    };
    assert_eq!(at("ENUM_VALUE_ADDED", "ELECTRONICS"), Severity::Dangerous);
    assert_eq!(at("FIELD_REMOVED", "oldPrice"), Severity::Breaking);
    assert_eq!(at("FIELD_ADDED", "rating"), Severity::Safe);
    assert_eq!(
        at("ARG_REQUIRED_ADDED", "includeHidden"),
        Severity::Breaking
    );
    assert_eq!(at("ARG_DEFAULT_CHANGED", "first"), Severity::Dangerous);
}
