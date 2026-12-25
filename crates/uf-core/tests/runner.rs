//! Collection Runner branché sur l'hôte (plan 30) : envoi réel, scripts et
//! tests, données d'itération, `setNextRequest`, annulation et historique.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use uf_core::collections::Collections;
use uf_core::db::LocalDb;
use uf_core::exec::HttpEngine;
use uf_core::history::{HistoryQuery, query as history_query};
use uf_core::runner::{DataSet, Pipeline, RunPlan, RunReport, plan_items};
use uf_core::script::ScriptPool;
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_store::storage::{FsStorage, Storage};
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

/// Collection de trois requêtes : deux qui passent, une qui échoue (`expect:`).
fn fixture(url: impl AsRef<str>, name: &str) -> Fixture {
    let url = url.as_ref();
    let root = std::env::temp_dir().join(format!("uf-core-runner-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: String| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n".to_owned());
    write(".gitignore", ".ufetch/\n".to_owned());
    write(
        "collection/_folder.yaml",
        format!("format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {url}\n"),
    );
    write(
        "collection/echo.req.yaml",
        concat!(
            "format: 1\nid: R1\nname: Echo\nmethod: GET\n",
            "url: \"{{baseUrl}}/anything?name={{name}}\"\n",
            "scripts:\n  postResponse: |\n",
            "    pm.test(\"donnée de l'itération\", () => pm.expect(pm.response.json().query.name)",
            ".to.eql(pm.iterationData.get(\"name\")));\n",
        )
        .to_owned(),
    );
    write(
        "collection/ok.req.yaml",
        concat!(
            "format: 1\nid: R2\nname: Ok\nmethod: GET\nurl: \"{{baseUrl}}/status/200\"\n",
            "scripts:\n  postResponse: |\n",
            "    pm.test(\"statut\", () => pm.response.to.have.status(200));\n",
        )
        .to_owned(),
    );
    write(
        "collection/bad.req.yaml",
        concat!(
            "format: 1\nid: R3\nname: Bad\nmethod: GET\nurl: \"{{baseUrl}}/status/500\"\n",
            "expect:\n  status:\n    - 200\n",
        )
        .to_owned(),
    );
    let collections = Collections::in_memory().unwrap();
    let added = collections.add(&root).unwrap();
    let collection_id = added.collection.row.id.clone();
    collections.set_trusted(&collection_id, true).unwrap();
    let tree = Tree::open(&root);
    tree.reconcile().unwrap();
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

impl Fixture {
    fn pipeline(&self) -> Pipeline<'_> {
        let engine = self.engine.clone();
        Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: &self.secrets,
            send: Arc::new(move |request| uf_core::send::wait(&engine, request)),
            realtime: None,
            collection_id: self.collection_id.clone(),
            overrides: Default::default(),
        }
    }

    fn local_db(&self) -> LocalDb {
        LocalDb::open(&self.root.join(".ufetch").join("local.db")).unwrap()
    }
}

#[test]
fn iterations_data_and_tests_run_through_the_real_engine_and_reach_the_history() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "data");
    let pipeline = fixture.pipeline();
    let items = plan_items(
        &fixture.tree,
        &[
            "collection/echo.req.yaml".to_owned(),
            "collection/ok.req.yaml".to_owned(),
        ],
    )
    .unwrap();
    assert_eq!(items[0].name, "Echo");
    let mut plan = RunPlan::new(items);
    plan.iterations = 2;
    plan.data = Some(DataSet::csv("name\nAda\nBob\n").unwrap());
    let mut events = Vec::new();
    let report = uf_core::runner::run(
        &pipeline,
        &plan,
        "RUN1",
        Arc::new(AtomicBool::new(false)),
        Arc::default(),
        |event| events.push(event.clone()),
    );
    assert_eq!(report.summary.requests, 4, "{:?}", report.results);
    assert_eq!(report.summary.failed, 0, "{:?}", report.results);
    assert_eq!(report.summary.tests, 4);
    assert_eq!(report.summary.failed_tests, 0);
    assert_eq!(report.summary.iterations, 2);
    assert!(matches!(
        events.first(),
        Some(uf_core::runner::RunEvent::Started { iterations: 2, .. })
    ));

    // Les envois de l'exécution sont dans l'historique sous le même `run_id`.
    let db = fixture.local_db();
    let rows = history_query(
        &db,
        &HistoryQuery {
            run: Some("RUN1".to_owned()),
            limit: 20,
            ..HistoryQuery::default()
        },
    )
    .unwrap();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.run_id.as_deref() == Some("RUN1")));
    assert!(
        rows.iter()
            .any(|row| row.url.contains("name=Ada") || row.url.contains("name=Bob"))
    );
    // Un envoi manuel n'appartient à aucune exécution.
    let all = history_query(
        &db,
        &HistoryQuery {
            limit: 20,
            ..HistoryQuery::default()
        },
    )
    .unwrap();
    assert_eq!(all.len(), 4);
}

#[test]
fn expect_failure_stops_the_run_when_bail_is_set() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "bail");
    let pipeline = fixture.pipeline();
    let items = plan_items(
        &fixture.tree,
        &[
            "collection/bad.req.yaml".to_owned(),
            "collection/ok.req.yaml".to_owned(),
        ],
    )
    .unwrap();
    let mut plan = RunPlan::new(items);
    plan.bail = true;
    let report = uf_core::runner::run(
        &pipeline,
        &plan,
        "RUN2",
        Arc::new(AtomicBool::new(false)),
        Arc::default(),
        |_| {},
    );
    assert!(report.summary.stopped);
    assert_eq!(report.summary.requests, 1);
    assert_eq!(report.summary.failed, 1);
    assert_eq!(report.results[0].name, "Bad");
    assert!(report.results[0].tests.iter().any(|test| !test.passed));
    let words = uf_core::i18n::Localizer::new(uf_core::i18n::Lang::Fr);
    assert!(uf_core::runner::report::junit(&report, &words).contains("failures=\"1\""));
}

#[test]
fn cancellation_stops_the_run_without_sending() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "cancel");
    let pipeline = fixture.pipeline();
    let items = plan_items(&fixture.tree, &["collection/ok.req.yaml".to_owned()]).unwrap();
    let cancel = Arc::new(AtomicBool::new(true));
    let report = uf_core::runner::run(
        &pipeline,
        &RunPlan::new(items),
        "RUN3",
        cancel.clone(),
        Arc::default(),
        |_| {},
    );
    assert!(report.summary.stopped);
    assert_eq!(report.summary.requests, 0);
    cancel.store(false, Ordering::Relaxed);
}

impl Fixture {
    /// Ajoute les requêtes `(fichier, texte)` et les exécute dans l'ordre.
    fn play(&self, pipeline: &Pipeline<'_>, files: &[(&str, &str)]) -> RunReport {
        let storage = FsStorage::new(&self.root);
        let paths: Vec<String> = files
            .iter()
            .map(|(name, text)| {
                let path = format!("collection/{name}.req.yaml");
                storage.write(&path, text.as_bytes()).unwrap();
                path
            })
            .collect();
        self.tree.reconcile().unwrap();
        uf_core::runner::run(
            pipeline,
            &RunPlan::new(plan_items(&self.tree, &paths).unwrap()),
            "RUN",
            Arc::new(AtomicBool::new(false)),
            Arc::default(),
            |_| {},
        )
    }
}

const LOGIN: &str = "format: 1\nid: L1\nname: Login\nmethod: GET\nurl: \"{{baseUrl}}/status/200\"\n\
scripts:\n  postResponse: pm.collectionVariables.set('token', 'abc')\n";
const USE: &str = "format: 1\nid: L2\nname: Use\nmethod: GET\nurl: \"{{baseUrl}}/anything?t={{token}}\"\n\
scripts:\n  postResponse: pm.test('t', () => pm.expect(pm.response.json().query.t).to.eql('abc'))\n";

/// Sans persistance, une variable posée par un script sert aux requêtes
/// suivantes, puis disparaît.
#[test]
fn script_variables_last_for_the_run_only() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "kept");
    let pipeline = fixture.pipeline();
    let report = fixture.play(&pipeline, &[("login", LOGIN), ("use", USE)]);
    assert_eq!(report.summary.failed, 0, "{report:#?}");
    assert_eq!(report.results[1].status, Some(200));
    assert!(!fixture.root.join(".ufetch/overrides.yaml").exists());
    let again = fixture.play(&pipeline, &[("use", USE)]);
    assert_eq!(again.summary.failed, 1);
}

/// Une collection non approuvée ou un script qui lève une exception ne passent
/// pas pour une réussite.
#[test]
fn blocked_and_broken_scripts_fail_the_request() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "blocked");
    let broken = LOGIN.replace("pm.collectionVariables.set('token', 'abc')", "nope()");
    let report = fixture.play(&fixture.pipeline(), &[("broken", &broken)]);
    assert_eq!(
        report.results[0].error.as_ref().unwrap().code,
        "automation-script-failed"
    );

    let id = &fixture.collection_id;
    fixture.collections.set_trusted(id, false).unwrap();
    let report = fixture.play(&fixture.pipeline(), &[("login", LOGIN)]);
    assert_eq!(
        report.results[0].error.as_ref().unwrap().code,
        "automation-scripts-blocked"
    );
    let mut pipeline = fixture.pipeline();
    pipeline.overrides.trust = true;
    let report = fixture.play(&pipeline, &[("login", LOGIN), ("use", USE)]);
    assert_eq!(report.summary.failed, 0, "{report:#?}");
}

#[test]
fn updating_snapshots_keeps_their_rules() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "snapshots");
    let storage = FsStorage::new(&fixture.root);
    let path = "collection/s.snapshots/renamed.yaml";
    storage
        .write(
            path,
            b"format: 1\nid: SNAP\nname: Main\nignore:\n  - $.headers\nresponse:\n  status: 404\n",
        )
        .unwrap();
    let request = [(
        "s",
        "format: 1\nid: S\nname: S\nmethod: GET\nurl: \"{{baseUrl}}/anything\"\n",
    )];
    assert_eq!(
        fixture.play(&fixture.pipeline(), &request).summary.failed,
        1
    );
    let mut pipeline = fixture.pipeline();
    pipeline.overrides.update_snapshots = true;
    assert_eq!(fixture.play(&pipeline, &request).summary.failed, 0);
    let text = String::from_utf8(storage.read(path).unwrap()).unwrap();
    assert!(
        text.contains("status: 200") && text.contains("$.headers"),
        "{text}"
    );
    assert!(!storage.exists("collection/s.snapshots/main.yaml"));
    let report = fixture.play(&fixture.pipeline(), &request);
    assert_eq!(report.summary.failed, 0, "{report:#?}");
}

/// `pm.cookies.jar()` : le script d'avant l'envoi change les cookies envoyés,
/// celui d'après voit ceux de la réponse, et chaque collection a les siens.
#[test]
fn scripts_read_and_change_the_cookies_of_the_collection() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "cookie-jar");
    let request = "format: 1\nid: K1\nname: Jar\nmethod: GET\nurl: \"{{baseUrl}}/cookies/set?fromServer=1\"\n\
settings: { followRedirects: false }\nscripts:\n  preRequest: |\n\
\x20   const jar = pm.cookies.jar();\n\
\x20   jar.set('{{baseUrl}}/', 'mine', 'a1', (error, cookie) => pm.test('posé', () => pm.expect([error, cookie.value]).to.eql([null, 'a1'])));\n\
\x20   jar.set('{{baseUrl}}/', { name: 'gone', value: 'x', path: '/', httpOnly: true });\n\
\x20   jar.unset('{{baseUrl}}/', 'gone');\n\
\x20   jar.set('{{baseUrl}}/', { name: 'other', value: 'x', domain: 'elsewhere.test' }, (error) => pm.test('refusé', () => pm.expect(error).to.be.an('error')));\n\
\x20 postResponse: |\n\
\x20   const jar = pm.cookies.jar();\n\
\x20   jar.getAll('{{baseUrl}}/', (error, cookies) => pm.test('tous', () => pm.expect(cookies.map((c) => c.name).sort()).to.eql(['fromServer', 'mine'])));\n\
\x20   jar.get('{{baseUrl}}/', 'absent', (error, value) => pm.test('absent', () => pm.expect(value).to.equal(null)));\n";
    let sent = "format: 1\nid: K2\nname: Sent\nmethod: GET\nurl: \"{{baseUrl}}/cookies\"\n\
scripts:\n  preRequest: pm.cookies.jar().unset('{{baseUrl}}/', 'fromServer')\n\
\x20 postResponse: |\n\
\x20   pm.test('envoyés', () => { pm.expect(pm.response.text()).to.include('a1'); pm.expect(pm.response.text()).to.not.include('fromServer'); });\n\
\x20   pm.cookies.jar().clear('{{baseUrl}}/');\n";
    let report = fixture.play(&fixture.pipeline(), &[("jar", request), ("sent", sent)]);
    assert_eq!(report.summary.failed, 0, "{report:#?}");
    let names: Vec<_> = report
        .results
        .iter()
        .flat_map(|result| &result.tests)
        .map(|test| test.name.as_str())
        .collect();
    assert_eq!(names, ["posé", "refusé", "tous", "absent", "envoyés"]);
    let kept = fixture.local_db().cookies_load().unwrap().unwrap();
    assert!(!kept.contains("a1"), "{kept}");
}
