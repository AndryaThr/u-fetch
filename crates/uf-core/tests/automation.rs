//! Automatisations branchées sur l'hôte (plan 31), contre le backend de test :
//! requêtes émises, délais, timeout, reconnexion, scripts et secrets.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use uf_core::automation::{
    AutoEvent, AutomationReport, Control, Launch, Outcome, RunContext, StepState, execute,
    from_draft, past_runs, step_response, to_draft,
};
use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::runner::Pipeline;
use uf_core::script::ScriptPool;
use uf_core::secrets::{MemSecretStore, SecretStore, secret_key};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_model::automation::Automation;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

/// Le backend rend le jeton aussi en cookie : sans jar, tout jeton trouvé dans la
/// base locale vient de l'historique ou des rapports.
const LOGIN: &str = "  - id: login
    http: { method: POST, url: \"{{baseUrl}}/auth/login\", body: { type: json, content: '{\"username\":\"demo\",\"password\":\"demo\"}' }, settings: { cookieJar: false } }
    extract:
      token: { from: body, path: $.token, secret: true }
";

struct Fixture {
    root: PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: MemSecretStore,
    collections: Collections,
    collection_id: String,
    engine: Arc<HttpEngine>,
    pool: ScriptPool,
    server: TestServer,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(name: &str) -> Fixture {
    let server = TestServer::start().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-auto-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: &str| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    write(".gitignore", ".ufetch/\n");
    write(
        "collection/_folder.yaml",
        &format!(
            "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {}\n",
            server.url()
        ),
    );
    write(
        "collection/shop/_folder.yaml",
        "format: 1\nid: SHOP\nauth: { type: bearer, token: \"{{authToken}}\" }\n",
    );
    write(
        "collection/shop/products.req.yaml",
        "format: 1\nid: R1\nname: Products\nmethod: GET\nurl: \"{{baseUrl}}/products\"\n\
         params:\n  - { name: page, value: \"1\" }\n  - { name: size, value: \"5\" }\n",
    );
    write(
        "collection/echo.req.yaml",
        "format: 1\nid: R2\nname: Echo\nmethod: POST\nurl: \"{{baseUrl}}/anything/a\"\n\
         headers:\n  - { name: X-One, value: \"1\" }\n  - { name: X-Two, value: \"2\" }\n\
         body: { type: json, content: '{\"a\":1}' }\n",
    );
    write(
        "environments/dev.env.yaml",
        "format: 1\nid: E1\nname: Dev\nvariables:\n  - { name: plain, value: \"\" }\n  - { name: apiKey, secret: true }\n",
    );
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
        engine: Arc::new(HttpEngine::start()),
        pool: ScriptPool::new(Some(1)),
        tree,
        root,
        server,
    }
}

struct Played {
    report: AutomationReport,
    context: RunContext,
    events: Vec<AutoEvent>,
}

impl Fixture {
    fn automation(&self, body: &str) -> Automation {
        let path = "automations/auto.auto.yaml";
        FsStorage::new(&self.root)
            .write(
                path,
                format!("format: 1\nid: A1\nname: Auto\n{body}").as_bytes(),
            )
            .unwrap();
        self.tree.reconcile().unwrap();
        self.tree.read_automation(path).unwrap()
    }

    fn play_with(&self, automation: &Automation, control: &Arc<Control>, launch: Launch) -> Played {
        let (engine, stopping) = (self.engine.clone(), control.clone());
        let pipeline = Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: &self.secrets,
            send: Arc::new(move |request| {
                uf_core::send::wait_unless(&engine, request, &|| stopping.stopped())
            }),
            collection_id: self.collection_id.clone(),
        };
        let mut events = Vec::new();
        let (report, context) = execute(
            &pipeline,
            automation,
            launch,
            Some("E1".into()),
            control,
            &mut |event| events.push(event.clone()),
        )
        .unwrap();
        Played {
            report,
            context,
            events,
        }
    }

    fn play(&self, body: &str, run_id: &str) -> Played {
        let launch = Launch {
            run_id: run_id.into(),
            ..Launch::default()
        };
        self.play_with(&self.automation(body), &Arc::new(Control::new()), launch)
    }

    /// Journal du backend, dans l'ordre d'arrivée.
    fn log(&self) -> Vec<Value> {
        let body = self.server.admin("GET", "/log", None).unwrap().body;
        let value: Value = serde_json::from_str(&body).unwrap();
        let list = value
            .as_array()
            .or_else(|| value.as_object()?.values().find_map(Value::as_array))
            .unwrap_or_else(|| panic!("journal inattendu : {body}"));
        let mut entries = list.clone();
        entries.sort_by(|a, b| {
            a["receivedAt"]
                .as_f64()
                .partial_cmp(&b["receivedAt"].as_f64())
                .unwrap()
        });
        entries
    }
}

fn states(report: &AutomationReport) -> Vec<StepState> {
    report.steps.iter().map(|step| step.state).collect()
}

/// Ce qui définit la requête émise, sans horodatage ni durée.
fn emitted(entry: &Value) -> Value {
    let mut entry = entry.clone();
    for key in ["receivedAt", "durationMs", "id", "seq"] {
        entry.as_object_mut().unwrap().remove(key);
    }
    entry
}

#[test]
fn referenced_and_inline_steps_emit_the_same_request_as_the_request_alone() {
    let fixture = fixture("same");
    // La requête seule, telle que l'éditeur l'enverrait une fois modifiée.
    let alone = "format: 1\nid: R3\nname: Alone\nmethod: PUT\nurl: \"{{baseUrl}}/anything/a\"\n\
                 headers:\n  - { name: X-One, value: \"1\" }\n  - { name: X-Two, value: deux }\n\
                 body: { type: json, content: '{\"a\":1}' }\n";
    FsStorage::new(&fixture.root)
        .write("collection/alone.req.yaml", alone.as_bytes())
        .unwrap();
    fixture.tree.reconcile().unwrap();
    let played = fixture.play(
        "steps:
  - { id: alone, request: R3 }
  - id: override
    request: R2
    override: { method: PUT, headers: [{ name: X-Two, value: deux }] }
  - id: inline
    http:
      method: PUT
      url: \"{{baseUrl}}/anything/a\"
      headers: [{ name: X-One, value: \"1\" }, { name: X-Two, value: deux }]
      body: { type: json, content: '{\"a\":1}' }
",
        "RUN",
    );
    assert_eq!(
        states(&played.report),
        [StepState::Passed; 3],
        "{:?}",
        played.report
    );
    let log = fixture.log();
    assert_eq!(log.len(), 3);
    assert_eq!(log[0]["method"], "PUT");
    assert_eq!(log[0]["headers"]["x-two"], "deux");
    assert_eq!(emitted(&log[0]), emitted(&log[1]));
    assert_eq!(emitted(&log[0]), emitted(&log[2]));
}

#[test]
fn delays_measured_by_the_server_stay_within_50_ms() {
    let fixture = fixture("delay");
    let played = fixture.play(
        "defaults: { delayMs: 400 }
steps:
  - { id: a, request: R2 }
  - { id: b, request: R2 }
  - { id: c, request: R2, delayBeforeMs: 200 }
",
        "RUN",
    );
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:?}",
        played.report
    );
    let log = fixture.log();
    let gap = |i: usize| {
        log[i + 1]["receivedAt"].as_f64().unwrap()
            - log[i]["receivedAt"].as_f64().unwrap()
            - log[i]["durationMs"].as_f64().unwrap()
    };
    for (index, expected) in [(0, 400.0), (1, 600.0)] {
        let measured = gap(index);
        println!("délai {expected} ms, mesuré {measured:.1} ms");
        assert!(
            (measured - expected).abs() < 50.0,
            "{measured} ≠ {expected}"
        );
    }
}

#[test]
fn a_timeout_interrupts_the_request_and_follows_on_error() {
    let fixture = fixture("timeout");
    let steps = |on_error: &str| {
        format!(
            "defaults: {{ timeoutMs: 300 }}
steps:
  - {{ id: slow, http: {{ method: GET, url: \"{{{{baseUrl}}}}/delay/5000\" }}, onError: {on_error} }}
  - {{ id: next, request: R2 }}
"
        )
    };
    let started = Instant::now();
    let stop = fixture.play(&steps("stop"), "STOP").report;
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(stop.steps[0].state, StepState::Timeout, "{stop:?}");
    assert_eq!(stop.outcome, Outcome::Failed);
    assert!(!fixture.log().iter().any(|e| e["path"] == "/anything/a"));
    let go = fixture.play(&steps("continue"), "GO").report;
    assert_eq!(states(&go), [StepState::Timeout, StepState::Passed]);
    // Les deux exécutions sont conservées, la plus récente d'abord.
    let runs = past_runs(&fixture.tree, "A1").unwrap();
    let ids: Vec<_> = runs.iter().map(|run| run.run_id.as_str()).collect();
    assert_eq!(ids, ["GO", "STOP"]);
}

fn assert_absent(dir: &Path, needles: &[&str]) -> usize {
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            seen += assert_absent(&path, needles);
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        for needle in needles {
            assert!(
                !bytes.windows(needle.len()).any(|w| w == needle.as_bytes()),
                "secret dans {}",
                path.display()
            );
        }
        seen += 1;
    }
    seen
}

#[test]
fn reauth_replays_the_request_and_no_extracted_secret_is_written() {
    let fixture = fixture("reauth");
    let fault = fixture
        .server
        .admin(
            "POST",
            "/faults",
            Some(r#"{"path":"/products","status":401,"times":1}"#),
        )
        .unwrap();
    assert!(fault.status < 300, "{}", fault.body);
    let played = fixture.play(
        &format!(
            "steps:
{LOGIN}  - id: products
    request: R1
    with: {{ authToken: \"{{{{steps.login.token}}}}\" }}
    reauth: {{ onStatus: [401], rerun: login }}
  - id: leak
    http:
      method: POST
      url: \"{{{{baseUrl}}}}/anything?t={{{{steps.login.token}}}}\"
      body: {{ type: json, content: '{{\"t\":\"{{{{steps.login.token}}}}\"}}' }}
      scripts:
        postResponse: |
          console.log(uf.steps.login.token);
          uf.output(\"same\", String(pm.response.json().query.t === uf.steps.login.token));
          pm.test(\"jeton \" + uf.steps.login.token, () => {{}});
    extract:
      again: {{ from: body, path: $.query.t }}
      length: {{ from: script, code: \"pm.response.json().query.t.length\" }}
"
        ),
        "RUN",
    );
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:?}",
        played.report
    );
    let log = fixture.log();
    let paths: Vec<_> = log.iter().map(|e| e["path"].as_str().unwrap()).collect();
    assert_eq!(
        paths,
        [
            "/auth/login",
            "/products",
            "/auth/login",
            "/products",
            "/anything"
        ]
    );
    let bearer = |i: usize| {
        log[i]["headers"]["authorization"]
            .as_str()
            .unwrap()
            .trim_start_matches("Bearer ")
            .to_owned()
    };
    let (first, second) = (bearer(1), bearer(3));
    assert_ne!(first, second, "le login relancé donne un nouveau jeton");
    assert_eq!(log[4]["query"]["t"], second.as_str());

    let leak = played.report.steps.last().unwrap();
    let value = |name: &str| {
        &leak
            .extracts
            .iter()
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("{name} absent : {leak:?}"))
            .value
    };
    assert_eq!(value("same"), "true");
    assert_eq!(value("length"), &second.len().to_string());

    // Rapport, événements, réponse montrée, historique et base locale.
    let needles = [first.as_str(), second.as_str()];
    let shown = step_response(&played.context, "leak").unwrap();
    let texts = [
        serde_json::to_string(&played.report).unwrap(),
        serde_json::to_string(&played.report.to_run_report()).unwrap(),
        serde_json::to_string(&played.events).unwrap(),
        serde_json::to_string(&shown).unwrap(),
        format!("{:?}", played.context),
    ];
    for text in &texts {
        assert!(!needles.iter().any(|n| text.contains(n)), "{text}");
    }
    assert!(shown.body.contains("••••"));
    let db = uf_core::db::LocalDb::open(&fixture.root.join(".ufetch").join("local.db")).unwrap();
    let history = uf_core::history::query(
        &db,
        &uf_core::history::HistoryQuery {
            limit: 50,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(history.len(), 5);
    for row in &history {
        // Contenu décompressé : requête, réponse et tests.
        let detail = uf_core::history::get(&db, row.id).unwrap().unwrap();
        let text = serde_json::to_string(&detail).unwrap();
        assert!(!needles.iter().any(|n| text.contains(n)), "{text}");
    }
    assert!(assert_absent(&fixture.root.join(".ufetch"), &needles) > 0);
}

#[test]
fn save_to_environment_writes_plain_values_and_keeps_secrets_in_the_keychain() {
    let fixture = fixture("save");
    let played = fixture.play(
        "steps:
  - id: login
    http: { method: POST, url: \"{{baseUrl}}/auth/login\", body: { type: json, content: '{\"username\":\"demo\",\"password\":\"demo\"}' }, settings: { cookieJar: false } }
    extract:
      apiKey: { from: body, path: $.token, secret: true, saveTo: environment }
      plain: { from: status, saveTo: environment }
",
        "OK",
    );
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:?}",
        played.report
    );
    let key = secret_key(&fixture.collection_id, "E1", "apiKey");
    let stored = fixture.secrets.get(&key).unwrap();
    assert!(assert_absent(&fixture.root.join(".ufetch"), &[stored.as_str()]) > 0);

    let refused = fixture.play(
        "steps:
  - id: login
    http: { method: POST, url: \"{{baseUrl}}/auth/login\", body: { type: json, content: '{\"username\":\"demo\",\"password\":\"demo\"}' }, settings: { cookieJar: false } }
    extract:
      plain: { from: body, path: $.token, secret: true, saveTo: environment }
",
        "NO",
    );
    assert_eq!(
        refused.report.steps[0].error.as_ref().unwrap().code,
        "automation-save-secret"
    );
}

#[test]
fn stopping_cancels_the_request_in_flight() {
    let fixture = fixture("stop");
    let automation = fixture.automation(
        "steps:\n  - { id: slow, http: { method: GET, url: \"{{baseUrl}}/delay/8000\" } }\n",
    );
    let control = Arc::new(Control::new());
    let stopper = control.clone();
    let thread = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        stopper.stop();
    });
    let started = Instant::now();
    let played = fixture.play_with(&automation, &control, Launch::default());
    thread.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(played.report.outcome, Outcome::Stopped);
    assert_eq!(states(&played.report), [StepState::Cancelled]);
}

#[test]
fn relaunching_from_a_step_reuses_the_remembered_outputs() {
    let fixture = fixture("from");
    let automation = fixture.automation(&format!(
        "steps:\n{LOGIN}  - id: products\n    request: R1\n    with: {{ authToken: \"{{{{steps.login.token}}}}\" }}\n"
    ));
    let control = Arc::new(Control::new());
    let first = fixture.play_with(
        &automation,
        &control,
        Launch {
            run_id: "ONE".into(),
            ..Launch::default()
        },
    );
    let again = fixture.play_with(
        &automation,
        &Arc::new(Control::new()),
        Launch {
            run_id: "TWO".into(),
            from_step: Some("products".into()),
            context: first.context,
            ..Launch::default()
        },
    );
    assert_eq!(again.report.outcome, Outcome::Passed, "{:?}", again.report);
    let logins = fixture
        .log()
        .iter()
        .filter(|e| e["path"] == "/auth/login")
        .count();
    assert_eq!(logins, 1);
}

#[test]
fn an_override_removes_a_field_and_survives_the_editor() {
    let fixture = fixture("null");
    let automation = fixture.automation(
        "steps:\n  - { id: a, request: R2, override: { body: null, headers: [{ name: X-One, enabled: false }] } }\n",
    );
    // Aller-retour par l'éditeur, puis par le fichier.
    let draft = to_draft(&automation);
    assert_eq!(draft["steps"][0]["override"]["body"], Value::Null);
    let edited = from_draft(&draft).unwrap();
    assert_eq!(to_draft(&edited), draft);
    fixture
        .tree
        .save_item(
            "automations/auto.auto.yaml",
            uf_core::Item::Automation(edited),
        )
        .unwrap();
    let saved = fixture
        .tree
        .read_automation("automations/auto.auto.yaml")
        .unwrap();
    assert_eq!(to_draft(&saved), draft);
    let played = fixture.play_with(&saved, &Arc::new(Control::new()), Launch::default());
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:?}",
        played.report
    );
    let log = fixture.log();
    assert_eq!(log[0]["body"], "");
    assert!(log[0]["headers"].get("x-one").is_none());
    assert_eq!(log[0]["headers"]["x-two"], "2");
}
