//! Tests de charge d'une collection (plan 62) contre le backend de test : requêtes
//! fixes et scénarisées, automatisation, temps réel, rapports et export k6.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::exec::realtime::RealtimeEngine;
use uf_core::load::{self, report};
use uf_core::realtime::Realtime;
use uf_core::runner::Pipeline;
use uf_core::script::ScriptPool;
use uf_core::secrets::{MemSecretStore, SecretStore, secret_key};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_load::{LoadBatch, LoadReport};
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

struct Fixture {
    root: PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: MemSecretStore,
    collections: Collections,
    collection_id: String,
    pool: ScriptPool,
    realtime: Realtime,
    server: TestServer,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.tree.close();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(name: &str, files: &[(&str, &str)]) -> Fixture {
    let server = TestServer::start().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-load-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: &str| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    write(".gitignore", ".ufetch/\n");
    let url = server.url();
    write(
        "collection/_folder.yaml",
        &format!(
            "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {url}\n  - name: wsUrl\n    value: {}\n",
            url.replace("http", "ws")
        ),
    );
    for (path, text) in files {
        write(path, text);
    }
    let collections = Collections::in_memory().unwrap();
    let collection_id = collections.add(&root).unwrap().collection.row.id.clone();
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
        pool: ScriptPool::new(Some(2)),
        realtime: Realtime {
            engine: Arc::new(RealtimeEngine::start()),
            http: Arc::new(HttpEngine::start()),
        },
        tree,
        root,
        server,
    }
}

impl Fixture {
    fn pipeline(&self) -> Pipeline<'_> {
        let http = self.realtime.http.clone();
        Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: &self.secrets,
            send: Arc::new(move |request| uf_core::send::wait(&http, request)),
            realtime: Some(self.realtime.clone()),
            collection_id: self.collection_id.clone(),
            overrides: Default::default(),
        }
    }

    fn run(&self, test: serde_json::Value) -> LoadReport {
        let test = load::from_draft(&test).unwrap();
        let cancel = AtomicBool::new(false);
        load::run(&self.pipeline(), &test, None, &cancel, &mut |_| {}).unwrap()
    }

    /// Requêtes reçues par le backend, qui les note juste après avoir répondu.
    fn log(&self, wanted: usize) -> Vec<serde_json::Value> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let res = self.server.admin("GET", "/log?limit=10000", None).unwrap();
            let value: serde_json::Value = serde_json::from_str(&res.body).unwrap();
            let entries = value["entries"].as_array().unwrap();
            if entries.len() >= wanted || Instant::now() > deadline {
                return entries.clone();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Brouillon d'un test : deux utilisateurs virtuels, deux threads.
fn draft(scenario: &str, fields: serde_json::Value) -> serde_json::Value {
    let mut test = serde_json::json!({
        "format": 1, "id": "", "name": "Charge", "scenario": scenario, "vus": 2, "threads": 2,
    });
    let fields = fields.as_object().unwrap().clone();
    test.as_object_mut().unwrap().extend(fields);
    test
}

const OK: (&str, &str) = (
    "collection/api/01-ok.req.yaml",
    "format: 1\nid: OK\nname: Ok\norder: a0\nmethod: GET\nurl: \"{{baseUrl}}/load/ok\"\nexpect:\n  status:\n    - 200\n",
);
const MISSING: (&str, &str) = (
    "collection/api/02-missing.req.yaml",
    "format: 1\nid: MISSING\nname: Missing\norder: a1\nmethod: GET\nurl: \"{{baseUrl}}/status/404\"\n",
);
const FOLDER: (&str, &str) = (
    "collection/api/_folder.yaml",
    "format: 1\nid: API\nname: Api\n",
);

#[test]
fn a_folder_is_replayed_whole_and_each_request_is_measured() {
    let fixture = fixture("folder", &[FOLDER, OK, MISSING]);
    let report = fixture.run(draft("API", serde_json::json!({ "iterations": 20 })));

    assert_eq!(report.iterations, 20.0);
    assert_eq!(report.total.requests, 40.0);
    let counts: Vec<_> = report
        .requests
        .iter()
        .map(|r| (r.name.as_str(), r.requests, r.errors))
        .collect();
    assert_eq!(counts, [("Ok", 20.0, 0.0), ("Missing", 20.0, 20.0)]);
    assert_eq!(report.failures["404"], 20.0);
    assert_eq!(report.statuses["200"], 20.0);
    assert_eq!(report.breaches[0].metric, "errorRate");
    let latency = report.total.latency;
    assert!(latency.min > 0.0 && latency.p50 <= latency.p99 && latency.p99 <= latency.max);
    // Le serveur a reçu exactement ce que compte le rapport.
    assert_eq!(fixture.log(40).len(), 40);
}

#[test]
fn a_test_decides_whether_a_response_is_a_failure() {
    let fixture = fixture(
        "expect",
        &[
            (
                "collection/wanted.req.yaml",
                "format: 1\nid: WANTED\nname: Wanted\nmethod: GET\nurl: \"{{baseUrl}}/status/404\"\nexpect:\n  status:\n    - 404\n",
            ),
            (
                "collection/refused.req.yaml",
                "format: 1\nid: REFUSED\nname: Refused\nmethod: GET\nurl: \"{{baseUrl}}/status/200\"\nexpect:\n  status:\n    - 201\n",
            ),
        ],
    );
    let wanted = fixture.run(draft("WANTED", serde_json::json!({ "iterations": 4 })));
    assert_eq!((wanted.total.requests, wanted.total.errors), (4.0, 0.0));
    assert!(wanted.breaches.is_empty());
    let refused = fixture.run(draft("REFUSED", serde_json::json!({ "iterations": 4 })));
    assert_eq!(refused.total.errors, 4.0);
    assert!(
        refused
            .failures
            .keys()
            .all(|key| key.starts_with(report::TEST))
    );
}

#[test]
fn scripts_run_and_variables_stay_with_their_virtual_user() {
    let fixture = fixture(
        "scripts",
        &[
            FOLDER,
            (
                "collection/api/01-login.req.yaml",
                "format: 1\nid: LOGIN\nname: Login\nmethod: GET\nurl: \"{{baseUrl}}/anything/login?n={{$guid}}\"\nscripts:\n  postResponse: |\n    pm.collectionVariables.set(\"token\", pm.response.json().query.n);\n",
            ),
            (
                "collection/api/02-use.req.yaml",
                "format: 1\nid: USE\nname: Use\nmethod: GET\nurl: \"{{baseUrl}}/anything/use?token={{token}}\"\nscripts:\n  postResponse: |\n    pm.test(\"token\", () => pm.expect(pm.response.json().query.token).to.eql(pm.variables.get(\"token\")));\n",
            ),
        ],
    );
    let report = fixture.run(draft(
        "API",
        serde_json::json!({ "iterations": 12, "vus": 3 }),
    ));
    assert_eq!(
        (report.total.requests, report.total.errors),
        (24.0, 0.0),
        "{:?}",
        report.failures
    );
    let log = fixture.log(24);
    let values = |path: &str, name: &str| -> Vec<String> {
        let path = format!("/anything/{path}");
        let mut found: Vec<String> = log
            .iter()
            .filter(|entry| entry["path"] == path)
            .map(|entry| entry["query"][name].as_str().unwrap().to_owned())
            .collect();
        found.sort();
        found
    };
    let sent = values("login", "n");
    // Une valeur générée différente à chaque envoi, réutilisée une seule fois.
    assert_eq!(sent, values("use", "token"));
    let mut unique = sent.clone();
    unique.dedup();
    assert_eq!(unique.len(), 12);
}

#[test]
fn a_steady_rate_does_not_wait_for_slow_responses() {
    let fixture = fixture(
        "rate",
        &[(
            "collection/slow.req.yaml",
            "format: 1\nid: SLOW\nname: Slow\nmethod: GET\nurl: \"{{baseUrl}}/delay/300\"\n",
        )],
    );
    let report = fixture.run(draft(
        "SLOW",
        serde_json::json!({ "rate": 50, "vus": 40, "durationSecs": 2 }),
    ));
    // Quarante utilisateurs en boucle feraient 266 requêtes ; un seul, 7.
    assert!(
        (85.0..=101.0).contains(&report.total.requests),
        "{report:?}"
    );
    assert_eq!(report.dropped, 0.0);
    // Trop peu d'utilisateurs : les départs manqués sont comptés.
    let short = fixture.run(draft(
        "SLOW",
        serde_json::json!({ "rate": 50, "vus": 2, "durationSecs": 1 }),
    ));
    assert!(short.dropped > 20.0, "{}", short.dropped);
}

#[test]
fn stages_change_the_number_of_users_and_a_cancel_stops_everything() {
    let fixture = fixture(
        "stages",
        &[(
            "collection/slow.req.yaml",
            "format: 1\nid: SLOW\nname: Slow\nmethod: GET\nurl: \"{{baseUrl}}/delay/20\"\n",
        )],
    );
    let report = fixture.run(draft(
        "SLOW",
        serde_json::json!({ "vus": 1, "stages": [
            { "durationSecs": 1.5, "target": 10 }, { "durationSecs": 1, "target": 0 }
        ] }),
    ));
    assert_eq!(report.vus, 10);
    let active: Vec<u32> = report.timeline.iter().map(|sample| sample.active).collect();
    let most = *active.iter().max().unwrap();
    assert!(
        most > active[0] && most > active[active.len() - 1],
        "{active:?}"
    );

    let test = load::from_draft(&draft("SLOW", serde_json::json!({ "durationSecs": 60 }))).unwrap();
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let mut batches = 0;
    let report = load::run(
        &fixture.pipeline(),
        &test,
        None,
        &cancel,
        &mut |_: &LoadBatch| {
            batches += 1;
            if batches == 3 {
                cancel.store(true, Ordering::SeqCst);
            }
        },
    )
    .unwrap();
    assert!(report.stopped && report.total.requests > 0.0);
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn an_automation_is_replayed_by_each_virtual_user() {
    let fixture = fixture(
        "automation",
        &[
            FOLDER,
            OK,
            (
                "automations/flow.auto.yaml",
                "format: 1\nid: FLOW\nname: Flow\nsteps:\n  - id: first\n    request: OK\n  - id: second\n    http:\n      method: GET\n      url: \"{{baseUrl}}/status/500\"\n    continueOnError: true\n",
            ),
        ],
    );
    let report = fixture.run(draft(
        "automations/flow.auto.yaml",
        serde_json::json!({ "iterations": 6 }),
    ));
    let counts: Vec<_> = report
        .requests
        .iter()
        .map(|r| (r.name.as_str(), r.requests))
        .collect();
    assert_eq!(counts, [("Ok", 6.0), ("second", 6.0)], "{report:?}");
    assert_eq!(report.iterations, 6.0);
}

#[test]
fn websocket_and_sse_connections_are_measured() {
    let fixture = fixture(
        "realtime",
        &[
            (
                "collection/echo.ws.yaml",
                "format: 1\nid: ECHO\nname: Echo\nurl: \"{{wsUrl}}/ws/echo\"\n",
            ),
            (
                "collection/cut.ws.yaml",
                "format: 1\nid: CUT\nname: Cut\nurl: \"{{wsUrl}}/ws/close?code=1011\"\n",
            ),
            (
                "collection/feed.sse.yaml",
                "format: 1\nid: FEED\nname: Feed\nmethod: GET\nurl: \"{{baseUrl}}/sse?count=100000&interval=20\"\n",
            ),
        ],
    );
    let echo = fixture.run(draft(
        "ECHO",
        serde_json::json!({ "vus": 5, "durationSecs": 1.5 }),
    ));
    let live = echo.realtime.as_ref().unwrap();
    assert_eq!((live.connections, live.refused), (5.0, 0.0), "{echo:?}");
    assert_eq!(live.disconnections, 0.0);
    assert!(live.sent > 5.0 && live.received >= live.sent - 5.0);
    assert!(echo.total.requests > 5.0 && echo.total.latency.p50 > 0.0);
    assert_eq!(echo.total.errors, 0.0, "{:?}", echo.failures);

    let cut = fixture.run(draft(
        "CUT",
        serde_json::json!({ "vus": 2, "durationSecs": 1 }),
    ));
    let live = cut.realtime.as_ref().unwrap();
    assert!(live.disconnection_rate > 0.0, "{cut:?}");
    assert!(!cut.breaches.is_empty());

    let feed = fixture.run(draft(
        "FEED",
        serde_json::json!({ "vus": 3, "durationSecs": 1.5 }),
    ));
    let live = feed.realtime.as_ref().unwrap();
    assert_eq!(live.connections, 3.0, "{feed:?}");
    assert!(live.received > 30.0 && live.message_rate > 20.0, "{feed:?}");
}

#[test]
fn tests_and_reports_are_kept_and_nothing_goes_to_the_history() {
    let fixture = fixture("files", &[FOLDER, OK]);
    let test = draft("API", serde_json::json!({ "iterations": 2 }));
    let path = load::save(&fixture.tree, &test, None).unwrap();
    assert!(
        path.starts_with("loads/") && path.ends_with(".load.yaml"),
        "{path}"
    );
    let again = load::save(&fixture.tree, &test, None).unwrap();
    assert_ne!(path, again, "deux tests du même nom");
    assert_eq!(load::saved(&fixture.tree).len(), 2);
    let read = load::read(&fixture.tree, &path).unwrap();
    assert_eq!((read.iterations, read.vus), (Some(2), 2));
    assert!(!read.id.is_empty());

    load::delete(&fixture.tree, &again).unwrap();
    assert_eq!(load::saved(&fixture.tree).len(), 1);
    // Rien d'autre qu'un test de charge ne se supprime par ici.
    let refused = load::delete(&fixture.tree, OK.0).unwrap_err();
    assert_eq!(refused.code, "file-unsupported");

    let first = fixture.run(test.clone());
    let second = fixture.run(test);
    load::keep(&fixture.tree, &first).unwrap();
    load::keep(&fixture.tree, &second).unwrap();
    let past = load::past(&fixture.tree);
    assert_eq!(past.len(), 2);
    let compared = load::compare(&fixture.tree, &first.id, &second.id, 1_000.0).unwrap();
    assert_eq!(compared.regressions, 0);
    assert_eq!(
        load::compare(&fixture.tree, "../../ufetch", &second.id, 0.1)
            .unwrap_err()
            .code,
        "load-report-unknown"
    );
    let db = uf_core::db::LocalDb::open(&fixture.root.join(".ufetch/local.db")).unwrap();
    let history = uf_core::history::query(
        &db,
        &uf_core::history::HistoryQuery {
            limit: 10,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(history.is_empty(), "{} lignes", history.len());
}

#[test]
fn an_empty_or_unsupported_scenario_is_refused() {
    let fixture = fixture("refused", &[OK]);
    let error = |scenario: &str| {
        let test = load::from_draft(&draft(scenario, serde_json::json!({}))).unwrap();
        let cancel = AtomicBool::new(false);
        load::run(&fixture.pipeline(), &test, None, &cancel, &mut |_| {})
            .unwrap_err()
            .code
    };
    assert_eq!(error("collection/none"), "load-scenario-empty");
}

/// Le script exporté est exécuté par Node, avec des modules k6 qui envoient
/// vraiment : le backend reçoit les mêmes requêtes que le moteur.
#[test]
fn the_k6_script_sends_the_same_requests_without_the_secrets() {
    let fixture = fixture(
        "k6",
        &[
            FOLDER,
            (
                "environments/dev.env.yaml",
                "format: 1\nid: ENV1\nname: dev\nvariables:\n  - name: apiKey\n    secret: true\n",
            ),
            (
                "collection/api/01-create.req.yaml",
                "format: 1\nid: CREATE\nname: \"Create \\\"one\\\"\"\nmethod: POST\nurl: \"{{baseUrl}}/anything?q=é\"\nauth:\n  type: bearer\n  token: \"{{apiKey}}\"\nheaders:\n  - name: X-Trace\n    value: a'b\nbody:\n  type: json\n  content: '{\"key\":\"{{apiKey}}\",\"text\":\"`${1}`\"}'\n",
            ),
            (
                "collection/api/02-drop.req.yaml",
                "format: 1\nid: DROP\nname: Drop\nmethod: DELETE\nurl: \"{{baseUrl}}/anything/1\"\n",
            ),
        ],
    );
    let key = "s3cr3t-value-42";
    fixture
        .secrets
        .set(&secret_key(&fixture.collection_id, "ENV1", "apiKey"), key)
        .unwrap();

    let test = load::from_draft(&draft(
        "API",
        serde_json::json!({ "environment": "ENV1", "durationSecs": 3, "thresholds": { "maxP99Ms": 500, "minRps": 1 } }),
    ))
    .unwrap();
    let script = load::k6(&fixture.pipeline(), &test).unwrap();
    assert!(!script.contains(key), "{script}");
    assert!(script.contains("__ENV.APIKEY"), "{script}");

    let dir = fixture.root.join("k6");
    std::fs::create_dir_all(&dir).unwrap();
    let script = script
        .replace("\"k6/http\"", "\"./http.mjs\"")
        .replace("\"k6\"", "\"./k6.mjs\"");
    let stub = "const sent = [];\nexport default {\n  request: (method, url, body, params) => { sent.push({ method, url, body, headers: params.headers }); return { status: 200 }; },\n  get: function (url, params) { return this.request('GET', url, null, params); },\n  post: function (url, body, params) { return this.request('POST', url, body, params); },\n};\nexport { sent };\n";
    let main = "globalThis.__ENV = process.env;\nconst { sent } = await import('./http.mjs');\nconst script = await import('./script.mjs');\nscript.default();\nfor (const { url, ...init } of sent) await fetch(url, init);\nconsole.log(JSON.stringify(script.options));\n";
    for (name, text) in [
        ("script.mjs", script.as_str()),
        ("http.mjs", stub),
        (
            "k6.mjs",
            "export const check = (r, all) => { for (const [n, f] of Object.entries(all)) if (!f(r)) throw new Error(n); };\n",
        ),
        ("main.mjs", main),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let ran = Command::new("node")
        .arg(dir.join("main.mjs"))
        .env("APIKEY", key)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{err}\n{script}");
    let options: serde_json::Value = serde_json::from_slice(&ran.stdout).unwrap();
    assert_eq!(options["scenarios"]["load"]["vus"], 2);
    assert_eq!(options["scenarios"]["load"]["duration"], "3s");
    assert_eq!(options["thresholds"]["http_req_duration"][0], "p(99)<=500");

    let by_k6 = fixture.log(2);
    fixture.server.admin("DELETE", "/log", None).unwrap();
    let ours = fixture.run(draft(
        "API",
        serde_json::json!({ "environment": "ENV1", "iterations": 1 }),
    ));
    assert_eq!(ours.total.errors, 0.0);
    let by_us = fixture.log(2);
    let essential = |log: &[serde_json::Value]| -> Vec<serde_json::Value> {
        log.iter()
            .map(|entry| {
                let headers = &entry["headers"];
                serde_json::json!([
                    entry["method"],
                    entry["path"],
                    entry["query"],
                    entry["body"],
                    headers["authorization"],
                    headers["x-trace"],
                    headers["content-type"],
                ])
            })
            .collect()
    };
    assert_eq!(by_k6.len(), 2, "{by_k6:?}");
    assert_eq!(essential(&by_k6), essential(&by_us));
    assert_eq!(
        by_us[0]["headers"]["authorization"],
        format!("Bearer {key}")
    );
}
