//! Automatisations branchées sur l'hôte (plan 31), contre le backend de test :
//! requêtes émises, délais, timeout, reconnexion, scripts et secrets.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use serde_json::Value;
use uf_core::automation::{
    AutoEvent, AutomationReport, Control, Launch, Outcome, RunContext, StepState, check, execute,
    from_draft, past_runs, resumable, resume_point, step_response, to_draft,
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

/// Les tests qui mesurent des délais passent seuls : le travail des autres les
/// retarderait.
static MACHINE: RwLock<()> = RwLock::new(());

enum Turn {
    Shared {
        _guard: RwLockReadGuard<'static, ()>,
    },
    Alone {
        _guard: RwLockWriteGuard<'static, ()>,
    },
}

struct Fixture {
    root: PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: MemSecretStore,
    collections: Collections,
    collection_id: String,
    engine: Arc<HttpEngine>,
    realtime: uf_core::realtime::Realtime,
    pool: ScriptPool,
    server: TestServer,
    _turn: Turn,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(name: &str) -> Fixture {
    let _guard = MACHINE.read().unwrap_or_else(PoisonError::into_inner);
    open_fixture(name, Turn::Shared { _guard })
}

fn timed_fixture(name: &str) -> Fixture {
    let _guard = MACHINE.write().unwrap_or_else(PoisonError::into_inner);
    open_fixture(name, Turn::Alone { _guard })
}

fn open_fixture(name: &str, turn: Turn) -> Fixture {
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
    let engine = Arc::new(HttpEngine::start());
    Fixture {
        realtime: uf_core::realtime::Realtime {
            engine: Arc::new(uf_core::exec::realtime::RealtimeEngine::start()),
            http: engine.clone(),
        },
        settings: SettingsStore::new(SettingsFiles {
            install: None,
            user: root.join("absent.yaml"),
        }),
        secrets: MemSecretStore::new(),
        collections,
        collection_id,
        engine,
        pool: ScriptPool::new(Some(1)),
        tree,
        root,
        server,
        _turn: turn,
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
            realtime: Some(self.realtime.clone()),
            collection_id: self.collection_id.clone(),
            overrides: Default::default(),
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
    let fixture = timed_fixture("delay");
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

// --- Boucles et groupes (plan 32) ---

/// Requêtes reçues sur `path`, dans l'ordre d'arrivée.
fn on<'a>(log: &'a [Value], path: &str) -> Vec<&'a Value> {
    log.iter().filter(|e| e["path"] == path).collect()
}

fn code<'a>(report: &'a AutomationReport, step: &str) -> &'a str {
    let found = report.steps.iter().rfind(|r| r.step == step).unwrap();
    &found.error.as_ref().unwrap().code
}

/// Le catalogue entier, catégorie par catégorie et page par page : 1 234 produits
/// en 8 × 2 pages, plus `/categories` et la connexion.
#[test]
fn nested_loops_collect_the_whole_catalogue() {
    let fixture = timed_fixture("nested");
    let played = fixture.play(
        &format!(
            "steps:
{LOGIN}  - id: categories
    http: {{ method: GET, url: \"{{{{baseUrl}}}}/categories\" }}
    extract: {{ names: {{ from: body, path: '$[*].name' }} }}
  - id: byCategory
    loop: {{ forEach: \"{{{{steps.categories.names}}}}\", as: category, delayMs: 60 }}
    group:
      steps:
        - id: pages
          loop: {{ forEach: [1, 2, 3, 4, 5], as: page, delayMs: 30, breakWhen: \"{{{{ steps.pages.body.$.page >= steps.pages.body.$.totalPages }}}}\" }}
          request: R1
          override:
            params:
              - {{ name: page, value: \"{{{{loop.page}}}}\" }}
              - {{ name: size, value: \"100\" }}
              - {{ name: category, value: \"{{{{loop.parent.category}}}}\" }}
          with: {{ authToken: \"{{{{steps.login.token}}}}\" }}
          collect: $.items[*]
"
        ),
        "nested",
    );
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{played:#?}",
        played = played.report
    );
    let context = &played.context;
    let ids: Vec<u64> = (0..8)
        .flat_map(|index| {
            let token = format!("steps.byCategory.iterations[{index}].pages.collected.$[*].id");
            serde_json::from_str::<Vec<u64>>(&context.render(&token).unwrap().0).unwrap()
        })
        .collect();
    let unique: std::collections::HashSet<&u64> = ids.iter().collect();
    assert_eq!((ids.len(), unique.len()), (1234, 1234));

    let log = fixture.log();
    let pages = on(&log, "/products");
    let good: Vec<_> = pages.iter().filter(|e| e["status"] == 200).collect();
    assert_eq!(good.len(), 16);
    // Fin d'une réponse → départ de la suivante : 30 ms entre pages, 60 entre catégories.
    // Jamais moins ; le retard se juge sur la médiane, un écart isolé vient de la machine.
    let gaps: Vec<f64> = good
        .windows(2)
        .map(|pair| {
            pair[1]["receivedAt"].as_f64().unwrap()
                - pair[0]["receivedAt"].as_f64().unwrap()
                - pair[0]["durationMs"].as_f64().unwrap()
        })
        .collect();
    for (first, expected) in [(0, 30.0), (1, 60.0)] {
        let mut kind: Vec<f64> = gaps.iter().skip(first).step_by(2).copied().collect();
        kind.sort_by(f64::total_cmp);
        assert!(kind[0] >= expected - 3.0, "{expected} : {gaps:?}");
        assert!(
            kind[kind.len() / 2] < expected + 60.0,
            "{expected} : {gaps:?}"
        );
    }
}

#[test]
fn csv_rows_and_inputs_drive_one_request_each() {
    let fixture = fixture("csv");
    let data = fixture.root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    // Une cellule ne choisit pas les variables envoyées : `{{baseUrl}}` reste du texte.
    let csv = "\u{feff}email,note\na@x.fr,un\nb@x.fr,\"{{baseUrl}}\"\nc@x.fr,trois\n";
    std::fs::write(data.join("clients.csv"), csv).unwrap();
    let played = fixture.play(
        "inputs: [{ name: ids, default: \"4,5\" }]
defaults: { onError: continue }
steps:
  - id: clients
    loop: { forEach: { file: data/clients.csv }, as: client }
    http: { method: GET, url: \"{{baseUrl}}/anything/c\", params: [{ name: email, value: \"{{loop.client.email}}\" }, { name: note, value: \"{{loop.client.note}}\" }] }
  - id: ids
    loop: { forEach: \"{{inputs.ids}}\", as: id }
    http: { method: GET, url: \"{{baseUrl}}/anything/{{loop.id}}\" }
  - { id: out, loop: { forEach: { file: ../secret.csv } }, request: R2 }
  - { id: none, loop: { forEach: { file: data/none.csv } }, request: R2 }
",
        "csv",
    );
    assert_eq!(code(&played.report, "out"), "automation-loop-file-outside");
    assert_eq!(code(&played.report, "none"), "automation-loop-file-missing");
    let log = fixture.log();
    let query = |key: &str| -> Vec<String> {
        on(&log, "/anything/c")
            .iter()
            .map(|e| e["query"][key].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(query("email"), ["a@x.fr", "b@x.fr", "c@x.fr"]);
    assert_eq!(query("note"), ["un", "{{baseUrl}}", "trois"]);
    assert_eq!(on(&log, "/anything/4").len(), 1);
    assert_eq!(on(&log, "/anything/5").len(), 1);
    assert_eq!(log.len(), 5);
}

#[test]
fn polling_a_job_stops_when_done_or_at_the_limit() {
    let fixture = fixture("jobs");
    let steps = |duration: u32, fail: bool, max: u32| {
        format!(
            "steps:
  - id: start
    http: {{ method: POST, url: \"{{{{baseUrl}}}}/jobs\", body: {{ type: json, content: '{{\"durationMs\":{duration},\"fail\":{fail}}}' }} }}
    extract: {{ job: {{ from: header, name: Location }} }}
  - id: wait
    loop: {{ until: \"{{{{ steps.wait.body.$.state == 'done' }}}}\", breakWhen: \"{{{{ steps.wait.body.$.state == 'failed' }}}}\", delayMs: 50, maxIterations: {max} }}
    http: {{ method: GET, url: \"{{{{baseUrl}}}}{{{{steps.start.job}}}}\" }}
    extract: {{ state: {{ from: body, path: $.state }} }}
  - {{ id: after, http: {{ method: GET, url: \"{{{{baseUrl}}}}/anything/after\" }} }}
"
        )
    };
    let played = fixture.play(&steps(300, false, 60), "done");
    assert_eq!(played.report.outcome, Outcome::Passed);
    let states = played.context.render("steps.wait.iterations.$[*].state");
    let states: Vec<String> = serde_json::from_str(&states.unwrap().0).unwrap();
    assert_eq!(states.iter().filter(|s| *s == "done").count(), 1);
    assert_eq!(states.last().unwrap(), "done");
    assert!((3..=8).contains(&states.len()), "{states:?}");
    assert_eq!(on(&fixture.log(), "/jobs/1").len(), states.len());

    let played = fixture.play(&steps(100, true, 60), "failed");
    assert_eq!(
        played.context.render("steps.wait.state").unwrap().0,
        "failed"
    );

    let played = fixture.play(&steps(60_000, false, 3), "limit");
    assert_eq!(played.report.outcome, Outcome::Failed);
    assert_eq!(code(&played.report, "wait"), "automation-loop-exhausted");
    let log = fixture.log();
    assert_eq!(on(&log, "/jobs/3").len(), 3);
    assert_eq!(on(&log, "/anything/after").len(), 2);
}

/// Un serveur qui renvoie `{{secret}}` ne fait pas partir nos variables.
#[test]
fn a_response_cannot_pull_our_variables() {
    let fixture = fixture("inject");
    let played = fixture.play(
        "steps:
  - id: evil
    http: { method: POST, url: \"{{baseUrl}}/anything/evil\", body: { type: text, content: \"[[baseUrl]]\" } }
    extract: { v: { from: script, code: \"pm.response.json().body.replace('[[', '{' + '{').replace(']]', '}' + '}')\" } }
  - id: next
    http: { method: GET, url: \"{{baseUrl}}/anything/next\", params: [{ name: v, value: \"{{steps.evil.v}}\" }] }
",
        "inject",
    );
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:#?}",
        played.report
    );
    let log = fixture.log();
    assert_eq!(on(&log, "/anything/next")[0]["query"]["v"], "{{baseUrl}}");
}

#[test]
fn drafts_keep_null_overrides_inside_groups() {
    let fixture = fixture("draft");
    let automation = fixture.automation(
        "steps:
  - id: g
    loop: { times: 2 }
    group:
      steps:
        - { id: a, request: R2, override: { body: null, headers: [{ name: X-One, value: \"9\" }] } }
  - { id: b, request: R2, override: { docs: null } }
",
    );
    let draft = to_draft(&automation);
    assert!(draft["steps"][0]["group"]["steps"][0]["override"]["body"].is_null());
    assert_eq!(draft["steps"][0]["loop"]["times"], 2);
    assert_eq!(to_draft(&from_draft(&draft).unwrap()), draft);
}

// --- Pagination et sorties (plan 33) ---

/// Le cas de référence : connexion, puis catalogue exporté page par page.
fn export(url: &str, paginate: &str, outputs: &str) -> String {
    let collect = if paginate.contains("link-header") {
        "$[*]"
    } else {
        "$.items[*]"
    };
    format!(
        "steps:
{LOGIN}  - id: p
    http:
      method: GET
      url: \"{{{{baseUrl}}}}{url}\"
      auth: {{ type: bearer, token: \"{{{{token}}}}\" }}
    with: {{ token: \"{{{{steps.login.token}}}}\" }}
    retry: {{ max: 5, onStatus: [429] }}
    reauth: {{ rerun: login }}
    collect: {collect}
    paginate: {{ {paginate} }}
outputs:
{outputs}"
    )
}

const FILES: &str = "  - { from: steps.p.collected, file: exports/p.csv, columns: [id, category] }
  - { from: steps.p.collected, file: exports/p.jsonl }
";

impl Fixture {
    fn fault(&self, fault: &str) {
        self.server.admin("POST", "/faults", Some(fault)).unwrap();
    }

    fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(name)).ok()
    }

    /// Numéros exportés, dans l'ordre du fichier.
    fn ids(&self) -> Vec<u32> {
        let text = self.file("exports/p.csv").expect("fichier écrit");
        text.lines()
            .skip(1)
            .map(|line| line.split(',').next().unwrap().parse().unwrap())
            .collect()
    }
}

/// Un 401 à la page 37 et un 429 avec `Retry-After` : chaque produit une fois.
fn survives_a_new_login_and_rate_limits(name: &str, url: &str, paginate: &str, faulty: &str) {
    let fixture = fixture(&format!("paged-{name}"));
    let path = url.split('?').next().unwrap();
    fixture.fault(&format!(
        r#"{{"path":"{path}","query":{{{faulty}}},"status":401,"times":1}}"#
    ));
    fixture.fault(&format!(
        r#"{{"path":"{path}","skip":50,"status":429,"times":1,"headers":{{"retry-after":"1"}}}}"#
    ));
    let played = fixture.play(&export(url, paginate, FILES), "RUN");
    let report = &played.report;
    assert_eq!(report.outcome, Outcome::Passed, "{:?}", report.outputs);
    assert_eq!(fixture.ids(), (1..=1234).collect::<Vec<_>>());
    let log = fixture.log();
    assert_eq!(on(&log, "/auth/login").len(), 2);
    // 124 pages, une refusée à la page 37 et une limitée.
    assert_eq!(on(&log, path).len(), 126);
    let limited = report
        .steps
        .iter()
        .find(|s| s.step == "p" && s.attempts == 2);
    assert!(limited.is_some());
    let refused = report.steps.iter().position(|s| s.rerun).unwrap();
    assert_eq!(report.steps[refused].iteration, [36]);
    let last = report.steps.last().unwrap().summary.unwrap();
    assert_eq!((last.iterations, last.collected), (124, Some(1234)));
}

#[test]
fn page_numbers_survive_a_new_login_and_rate_limits() {
    survives_a_new_login_and_rate_limits(
        "page",
        "/products?size=10&page=1",
        "type: page, param: page, limit: 10",
        r#""page":"37""#,
    );
}

#[test]
fn offsets_survive_a_new_login_and_rate_limits() {
    survives_a_new_login_and_rate_limits(
        "offset",
        "/products/offset",
        "type: offset, param: offset, limitParam: limit, limit: 10",
        r#""offset":"360""#,
    );
}

#[test]
fn cursors_survive_a_new_login_and_rate_limits() {
    survives_a_new_login_and_rate_limits(
        "cursor",
        "/products/cursor?limit=10",
        "type: cursor, param: cursor, nextFrom: $.meta.next_cursor",
        // Curseur du 361e produit.
        r#""cursor":"bzozNjA""#,
    );
}

#[test]
fn next_urls_survive_a_new_login_and_rate_limits() {
    survives_a_new_login_and_rate_limits(
        "next",
        "/products/next?limit=10",
        "type: next-url, nextFrom: $.links.next",
        r#""offset":"360""#,
    );
}

#[test]
fn link_headers_survive_a_new_login_and_rate_limits() {
    survives_a_new_login_and_rate_limits(
        "link-pages",
        "/products/link?limit=10",
        "type: link-header",
        r#""offset":"360""#,
    );
}

/// Une pagination dans une boucle : un fichier par catégorie.
#[test]
fn each_category_is_paged_into_its_own_file() {
    let fixture = fixture("paged-loop");
    let played = fixture.play(
        &format!(
            "steps:
{LOGIN}  - id: categories
    http: {{ method: GET, url: \"{{{{baseUrl}}}}/categories\" }}
    extract: {{ names: {{ from: body, path: '$[*].name' }} }}
  - id: byCategory
    loop: {{ forEach: \"{{{{steps.categories.names}}}}\", as: category }}
    group:
      steps:
        - id: p
          request: R1
          override:
            params:
              - {{ name: size, value: \"100\" }}
              - {{ name: category, value: \"{{{{loop.category}}}}\" }}
          with: {{ authToken: \"{{{{steps.login.token}}}}\" }}
          paginate: {{ type: page, param: page, maxPages: 200, stopWhen: \"{{{{ len(steps.p.page.body.$.items) == 0 }}}}\" }}
          collect: $.items[*]
          outputs:
            - {{ from: steps.p.collected, file: \"exports/{{{{loop.category}}}}.csv\", columns: [id, category] }}
"
        ),
        "RUN",
    );
    let report = &played.report;
    assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
    let mut ids = Vec::new();
    let files = std::fs::read_dir(fixture.root.join("exports")).unwrap();
    let mut count = 0;
    for path in files.map(|entry| entry.unwrap().path()) {
        count += 1;
        let category = path.file_stem().unwrap().to_str().unwrap().to_owned();
        for line in std::fs::read_to_string(&path).unwrap().lines().skip(1) {
            let (id, found) = line.split_once(',').unwrap();
            assert_eq!(found, category);
            ids.push(id.parse::<u32>().unwrap());
        }
    }
    ids.sort_unstable();
    assert_eq!(count, 8);
    assert_eq!(ids, (1..=1234).collect::<Vec<_>>());
}

#[test]
fn the_link_header_is_followed_on_the_same_server_only() {
    let fixture = fixture("link");
    let export = export("/products/link?limit=100", "type: link-header", FILES);
    let played = fixture.play(&export, "RUN");
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:?}",
        played.report
    );
    assert_eq!(fixture.ids().len(), 1234);
    // Un autre serveur recevrait le jeton de la requête.
    fixture.fault(
        r#"{"path":"/products/link","status":200,"body":"[]","headers":{"link":"<http://127.0.0.1:9/x>; rel=\"next\""}}"#,
    );
    let played = fixture.play(&export, "AWAY");
    assert_eq!(code(&played.report, "p"), "automation-pagination-origin");
}

#[test]
fn an_interrupted_export_resumes_to_the_same_files() {
    let fixture = fixture("resume");
    let body = export(
        "/products/cursor?limit=100",
        "type: cursor, param: cursor, nextFrom: $.meta.next_cursor",
        FILES,
    );
    let automation = fixture.automation(&body);
    let resume = |automation: &Automation| {
        let launch = Launch::default();
        resume_point(&fixture.tree, automation, &launch, Some("E1"))
    };
    let play = |launch| fixture.play_with(&automation, &Arc::new(Control::new()), launch);
    play(Launch::default());
    let whole = [
        fixture.file("exports/p.csv"),
        fixture.file("exports/p.jsonl"),
    ];
    assert_eq!(resume(&automation).unwrap(), None);
    std::fs::remove_dir_all(fixture.root.join("exports")).unwrap();

    fixture.fault(r#"{"path":"/products/cursor","skip":7,"status":500,"times":1}"#);
    let broken = play(Launch::default());
    assert_eq!(broken.report.outcome, Outcome::Failed);
    assert_eq!(fixture.file("exports/p.csv"), None);
    let waiting = resumable(&fixture.tree, "A1").unwrap().unwrap();
    assert_eq!((waiting.step.as_str(), waiting.pages), ("p", 7));

    let mut changed = automation.clone();
    changed.outputs.pop();
    assert_eq!(
        resume(&changed).unwrap_err().code,
        "automation-resume-changed"
    );
    let before = on(&fixture.log(), "/products/cursor").len();
    let resumed = play(Launch {
        resume: resume(&automation).unwrap(),
        ..Launch::default()
    });
    assert_eq!(
        resumed.report.outcome,
        Outcome::Passed,
        "{:?}",
        resumed.report
    );
    // Les sept premières pages ne sont pas redemandées.
    assert_eq!(on(&fixture.log(), "/products/cursor").len() - before, 6);
    assert_eq!(
        [
            fixture.file("exports/p.csv"),
            fixture.file("exports/p.jsonl")
        ],
        whole
    );
    assert_eq!(resumable(&fixture.tree, "A1").unwrap(), None);
    assert_eq!(fixture.file("exports/p.csv.part"), None);
}

#[test]
fn files_outside_need_trust_and_never_hold_secrets() {
    let fixture = fixture("outside");
    let outside = format!("../uf-dehors-{}.json", std::process::id());
    let body = format!(
        "steps:
{LOGIN}    outputs:
      - {{ from: steps.login.body, file: exports/login.json }}
outputs:
  - {{ from: steps.login.body, file: \"{outside}\" }}
  - {{ from: steps.login.body, file: .git/config, format: raw }}
"
    );
    fixture
        .collections
        .set_trusted(&fixture.collection_id, false)
        .unwrap();
    let report = fixture.play(&body, "RUN").report;
    let codes: Vec<_> = report
        .outputs
        .iter()
        .map(|output| output.error.as_ref().map(|error| error.code.as_str()))
        .collect();
    assert_eq!(
        codes,
        [
            None,
            Some("automation-output-outside"),
            Some("automation-output-protected")
        ]
    );
    assert_eq!(report.outcome, Outcome::Failed);
    assert!(!fixture.root.join(&outside).exists());
    let login: Value = serde_json::from_str(&fixture.file("exports/login.json").unwrap()).unwrap();
    assert_eq!(login["token"], "••••");
}

/// Une connexion nommée reste ouverte pendant des étapes HTTP ; un message arrivé
/// entre-temps satisfait l'attente suivante (plan 41).
#[test]
fn a_named_connection_listens_while_http_steps_run() {
    let f = fixture("rt-named");
    let ws = f.server.url().replacen("http", "ws", 1);
    let played = f.play(
        &format!(
            r#"steps:
  - id: chat
    ws: {{ url: "{ws}/ws/ticker?interval=40" }}
    connection: chat
    actions:
      - wait: {{ messages: 1 }}
  - id: a
    http: {{ method: GET, url: "{{{{baseUrl}}}}/anything/un" }}
  - id: b
    http: {{ method: GET, url: "{{{{baseUrl}}}}/delay/200" }}
  - id: check
    connection: chat
    actions:
      - expect: {{ path: "$.tick", equals: "3", timeoutMs: 5000 }}
      - close: {{}}
    extract:
      found: {{ from: body, path: "$[-1:].tick" }}
"#
        ),
        "run-rt",
    );
    let errors: Vec<_> = played.report.steps.iter().map(|s| &s.error).collect();
    assert!(errors.iter().all(|e| e.is_none()), "{errors:?}");
    assert_eq!(played.report.steps.len(), 4);
}

/// Un message absent fait échouer l'étape à la fin de son délai, pas après.
#[test]
fn a_missing_message_fails_its_step_in_time() {
    let f = fixture("rt-missing");
    let ws = f.server.url().replacen("http", "ws", 1);
    let begun = std::time::Instant::now();
    let played = f.play(
        &format!(
            r#"steps:
  - id: echo
    ws: {{ url: "{ws}/ws/echo" }}
    actions:
      - send: {{ content: bonjour }}
      - expect: {{ equals: bonjour }}
      - expect: {{ equals: jamais, timeoutMs: 300 }}
  - id: orphan
    connection: nowhere
    actions:
      - wait: {{ ms: 1 }}
defaults: {{ onError: continue }}
"#
        ),
        "run-rt2",
    );
    let codes: Vec<_> = played
        .report
        .steps
        .iter()
        .map(|s| s.error.as_ref().map(|e| e.code.as_str()))
        .collect();
    assert_eq!(
        codes,
        [
            Some("realtime-timeout"),
            Some("automation-connection-missing")
        ]
    );
    assert!(begun.elapsed() < std::time::Duration::from_secs(20));
}

/// GraphQL de bout en bout (plan 45) : étape intégrée et fichier référencé,
/// pagination relay, valeur injectée dans les variables, réponse comparée au
/// schéma, `uf.graphql` dans un script.
#[test]
fn relay_connections_are_paged_to_the_end() {
    let fixture = fixture("relay");
    let storage = FsStorage::new(&fixture.root);
    storage
        .write(
            "specs/shop.graphql",
            b"type Query { products(first: Int, after: String): Products! categories: [String!]! }\ntype Products { edges: [Edge!]! pageInfo: PageInfo! }\ntype Edge { node: Product! }\ntype Product { id: ID! name: String! price: Float! }\ntype PageInfo { hasNextPage: Boolean! endCursor: String }\n",
        )
        .unwrap();
    storage
        .write(
            "collection/page.gql.yaml",
            b"format: 1\nid: PAGE\nname: Page\nurl: \"{{baseUrl}}/graphql\"\nschema: specs/shop.graphql\ngraphql:\n  query: \"query P($first: Int, $after: String) { products(first: $first, after: $after) { edges { node { id name price } } pageInfo { hasNextPage endCursor } } }\"\n  variables: '{ \"first\": 7 }'\n  validateResponse: true\nscripts:\n  postResponse: |\n    pm.test(\"aucune erreur\", () => pm.expect(uf.graphql.errors()).to.eql([]));\n    uf.output(\"premier\", uf.graphql.data(\"products.edges[0].node.id\"));\n",
        )
        .unwrap();
    fixture.tree.reconcile().unwrap();
    let played = fixture.play(
        "steps:
  - id: all
    request: PAGE
    paginate: { type: relay, connection: $.data.products }
    collect: $.data.products.edges[*].node.id
  - id: once
    graphql:
      url: \"{{baseUrl}}/graphql\"
      graphql:
        query: \"query P($first: Int, $after: String) { products(first: $first, after: $after) { edges { node { id } } } }\"
        variables: '{ \"after\": \"cursor:{{ len(steps.all.collected) }}\", \"first\": 1 }'
    extract: { rows: { from: body, path: $.data.products.edges } }
  - id: small
    request: PAGE
    paginate: { type: relay, connection: $.data.products, variable: after, limitParam: first, limit: 20, maxPages: 5 }
    collect: $.data.products.edges[*].node.id
",
        "RUN",
    );
    let report = &played.report;
    assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
    let sent = |step: &str| {
        report
            .steps
            .iter()
            .filter(|s| s.step == step)
            .map(|s| s.tests.len())
            .collect::<Vec<_>>()
    };
    let collected = |step: &str| {
        report
            .steps
            .iter()
            .rfind(|s| s.step == step)
            .and_then(|s| s.summary.as_ref()?.collected)
    };
    assert_eq!((collected("all"), collected("small")), (Some(30), Some(30)));
    // Trente produits : cinq pages de sept, puis deux de vingt.
    let requests = fixture
        .log()
        .iter()
        .filter(|e| e["path"] == "/graphql")
        .count();
    assert_eq!(requests, 5 + 1 + 2, "{:?}", sent("all"));
    assert!(sent("all").iter().sum::<usize>() >= 2, "{:?}", sent("all"));
}

/// SOAP de bout en bout (plan 46) : extraction XPath, valeur injectée dans
/// l'enveloppe, pagination par numéro et par jeton, Fault en échec d'étape.
#[test]
fn soap_lists_are_paged_and_faults_fail_the_step() {
    let fixture = fixture("soap");
    let list = |element: &str| {
        format!(
            "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" xmlns:c=\"urn:catalog\"><s:Body><c:ListProductsRequest>{element}<c:pageSize>99</c:pageSize></c:ListProductsRequest></s:Body></s:Envelope>"
        )
    };
    let get = |id: &str| {
        format!(
            "<s:Envelope xmlns:s=\"http://www.w3.org/2003/05/soap-envelope\" xmlns:c=\"urn:catalog\"><s:Body><c:GetProductRequest><c:id>{id}</c:id></c:GetProductRequest></s:Body></s:Envelope>"
        )
    };
    let storage = FsStorage::new(&fixture.root);
    let mut file = "format: 1\nid: LIST\nname: List\nurl: \"{{baseUrl}}/soap\"\nsoapVersion: \"1.1\"\naction: \"urn:catalog#ListProducts\"\nenvelope: |\n  ".to_owned();
    file.push_str(&list("<c:page>1</c:page>"));
    file.push_str("\nscripts:\n  postResponse: |\n    pm.test(\"99 au plus\", () => pm.expect(uf.xml.xpath(\"count(//c:product)\")).to.be.below(100));\n    pm.test(\"corps\", () => pm.expect(uf.soap.body().ListProductsResponse.total).to.eql(\"1234\"));\n");
    storage
        .write("collection/list.soap.yaml", file.as_bytes())
        .unwrap();
    fixture.tree.reconcile().unwrap();
    let played = fixture.play(
        &format!(
            "steps:
  - id: pages
    request: LIST
    paginate: {{ type: page, param: page, limit: 99 }}
    collect: //c:product
  - id: tokens
    soap:
      url: \"{{{{baseUrl}}}}/soap\"
      soapVersion: \"1.1\"
      envelope: '{}'
    paginate: {{ type: cursor, param: token, nextFrom: //c:nextToken }}
    collect: //c:product/c:id
  - id: first
    soap:
      url: \"{{{{baseUrl}}}}/soap\"
      soapVersion: \"1.2\"
      envelope: '{}'
    extract: {{ name: {{ from: body, xpath: //c:product/c:name }} }}
  - id: fault
    onError: continue
    soap:
      url: \"{{{{baseUrl}}}}/soap?fault=200\"
      soapVersion: \"1.1\"
      envelope: '{}'
",
            list("<c:token/>"),
            get("{{ steps.pages.collected[2].id }}"),
            get("9999").replace(
                "http://www.w3.org/2003/05/soap-envelope",
                "http://schemas.xmlsoap.org/soap/envelope/"
            ),
        ),
        "RUN",
    );
    let report = &played.report;
    let last = |step: &str| {
        let found = report.steps.iter().rfind(|s| s.step == step);
        found.unwrap_or_else(|| panic!("{report:#?}"))
    };
    let collected = |step: &str| last(step).summary.as_ref().and_then(|s| s.collected);
    assert_eq!(
        (collected("pages"), collected("tokens")),
        (Some(1234), Some(1234)),
        "{report:#?}"
    );
    assert_eq!(last("first").state, StepState::Passed, "{report:#?}");
    let steps = played.context.steps_json(true);
    let name = steps["pages"]["collected"][2]["name"].clone();
    assert!(name.is_string(), "{name}");
    assert_eq!(steps["first"]["name"], name);
    let fault = last("fault");
    assert_eq!(fault.state, StepState::Failed, "{fault:#?}");
    let test = fault.tests.iter().find(|t| t.name == "soap.fault").unwrap();
    assert!(test.error.as_ref().unwrap().contains("9999"), "{test:?}");
}

/// Un projet SoapUI du corpus donne les mêmes résultats d'assertions que SoapUI
/// 5.8.0 : `fixtures/soapui-results.json` vient de son `testrunner`, joué contre le
/// même backend de test.
#[test]
fn soapui_projects_give_the_same_assertion_results() {
    let fixture = fixture("soapui");
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../uf-convert/tests/corpus/soapui/catalog-soapui-project.xml");
    let input = uf_core::import::read_input(&project).unwrap();
    let import = uf_core::import::preview_one(&input).unwrap();
    let lost: Vec<&str> = import
        .report
        .ignored
        .iter()
        .map(|n| n.args["name"].as_str())
        .collect();
    assert_eq!(lost, ["Journal (groovy)"], "{:?}", import.report);
    uf_core::import::apply_into(&fixture.tree, &import, None).unwrap();
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/soapui-results.json")).unwrap();
    let mut seen = 0;
    for automation in &import.automations {
        let case = automation.name.split_once(" - ").unwrap().1;
        let path = format!(
            "automations/{}.auto.yaml",
            uf_model::slug::slugify(&automation.name)
        );
        let read = fixture.tree.read_automation(&path).unwrap();
        let launch = Launch {
            run_id: format!("RUN{seen}"),
            inputs: [("Host".to_owned(), fixture.server.url().to_owned())]
                .into_iter()
                .filter(|(name, _)| read.inputs.iter().any(|i| i.name == *name))
                .collect(),
            ..Launch::default()
        };
        let played = fixture.play_with(&read, &Arc::new(Control::new()), launch);
        // Les étapes sans requête de SoapUI n'ont pas d'assertion.
        let theirs: Vec<(&String, &Value)> = expected[case]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(name, _)| {
                read.steps
                    .iter()
                    .any(|s| s.soap.as_ref().is_some_and(|r| r.0.name == **name))
            })
            .collect();
        assert_eq!(
            played.report.steps.len(),
            theirs.len(),
            "{:#?}",
            played.report
        );
        for (step, (name, asserted)) in played.report.steps.iter().zip(theirs) {
            assert_eq!(step.name, uf_model::slug::slugify(name));
            assert!(step.error.is_none(), "{case} / {name} : {:?}", step.error);
            for (assertion, status) in asserted.as_object().unwrap() {
                let ours = match assertion.as_str() {
                    "Schema Compliance" => "soap.schema",
                    "SLA" => "expect.maxTimeMs",
                    other => other,
                };
                let test = step.tests.iter().find(|t| t.name == ours);
                let test =
                    test.unwrap_or_else(|| panic!("{case} / {name} / {assertion} : {step:#?}"));
                assert_eq!(test.passed, status == "VALID", "{case} / {name} : {test:?}");
                seen += 1;
            }
            assert_eq!(
                step.tests.len(),
                asserted.as_object().unwrap().len(),
                "{step:#?}"
            );
        }
    }
    assert_eq!(seen, 41);
}

// --- Flows : branches, parallèle et concurrence (plan 58) ---

/// Aller-retour par le brouillon de l’éditeur (graphe puis liste) : le fichier
/// canonique ne bouge pas d’un octet.
#[test]
fn branches_parallels_and_concurrency_round_trip_byte_for_byte() {
    let fixture = fixture("flow-roundtrip");
    let automation = fixture.automation(
        r#"steps:
  - { id: start, request: R2 }
  - id: choix
    branch:
      - when: "{{ steps.start.status == 200 }}"
        steps:
          - id: groupe
            group:
              steps:
                - { id: dedans, request: R2 }
      - else: true
        steps:
          - { id: autre, request: R2, override: { method: GET } }
  - id: enParallele
    parallel:
      - steps:
          - { id: a, request: R2 }
      - steps:
          - { id: b, request: R2 }
    join: any
  - id: parCategorie
    loop: { forEach: [a, b, c], as: c, concurrency: 4 }
    request: R2
    collect: $.delayMs
"#,
    );
    let path = "automations/auto.auto.yaml";
    fixture
        .tree
        .save_item(path, uf_core::Item::Automation(automation.clone()))
        .unwrap();
    let storage = FsStorage::new(&fixture.root);
    let before = storage.read(path).unwrap();
    let text = String::from_utf8(before.clone()).unwrap();
    assert!(text.contains("branch:"), "{text}");
    assert!(text.contains("concurrency: 4"), "{text}");
    // « Graphe » : le brouillon JSON de l’éditeur, puis le modèle.
    let graph = from_draft(&to_draft(&automation)).unwrap();
    fixture
        .tree
        .save_item(path, uf_core::Item::Automation(graph))
        .unwrap();
    let graph_bytes = storage.read(path).unwrap();
    // « Liste » : même brouillon, mêmes octets.
    let listed = from_draft(&to_draft(&fixture.tree.read_automation(path).unwrap())).unwrap();
    fixture
        .tree
        .save_item(path, uf_core::Item::Automation(listed))
        .unwrap();
    let list_bytes = storage.read(path).unwrap();
    assert_eq!(list_bytes, graph_bytes);
    assert_eq!(list_bytes, before);
    // La forme produite est valide.
    check(&fixture.tree.read_automation(path).unwrap()).unwrap();
}

/// Deux branches parallèles se recouvrent vraiment côté serveur.
#[test]
fn parallel_branches_really_overlap_on_the_server() {
    let fixture = timed_fixture("flow-parallel");
    let played = fixture.play(
        r#"steps:
  - id: enParallele
    parallel:
      - steps:
          - { id: a, http: { method: GET, url: "{{baseUrl}}/delay/500" } }
      - steps:
          - { id: b, http: { method: GET, url: "{{baseUrl}}/delay/500" } }
    join: all
"#,
        "PARALLEL",
    );
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:#?}",
        played.report
    );
    let log = fixture.log();
    let delays: Vec<&Value> = log.iter().filter(|e| e["path"] == "/delay/500").collect();
    assert_eq!(delays.len(), 2);
    let start = |entry: &Value| entry["receivedAt"].as_f64().unwrap();
    let end = |entry: &Value| start(entry) + entry["durationMs"].as_f64().unwrap();
    assert!(
        start(delays[0]) < end(delays[1]) && start(delays[1]) < end(delays[0]),
        "les délais ne se recouvrent pas : {delays:?}"
    );
}

/// `concurrency: 4` plafonne les requêtes simultanées, et `collected` garde
/// l’ordre des éléments source malgré des fins dans le désordre.
#[test]
fn concurrency_bounds_simultaneous_requests_and_keeps_source_order() {
    let fixture = timed_fixture("flow-concurrency");
    // Le maximum est remis à zéro par la lecture.
    let before = fixture.server.admin("GET", "/inflight-max", None).unwrap();
    assert_eq!(before.status, 200, "{}", before.body);
    let played = fixture.play(
        r#"steps:
  - id: parCategorie
    loop: { forEach: [250, 100, 50, 30, 200, 80, 40, 20], as: c, concurrency: 4 }
    http: { method: GET, url: "{{baseUrl}}/delay/{{loop.c}}" }
    collect: $.delayMs
"#,
        "CONCURRENCY",
    );
    assert_eq!(
        played.report.outcome,
        Outcome::Passed,
        "{:#?}",
        played.report
    );
    let after = fixture.server.admin("GET", "/inflight-max", None).unwrap();
    let stats: Value = serde_json::from_str(&after.body).unwrap();
    let max = stats["max"].as_u64().unwrap();
    assert!(max <= 4, "plus de 4 requêtes simultanées : {stats}");
    assert_eq!(
        max, 4,
        "la concurrence demandée n’a pas été atteinte : {stats}"
    );
    let collected = played
        .context
        .render("steps.parCategorie.collected")
        .unwrap()
        .0;
    assert_eq!(collected, "[250,100,50,30,200,80,40,20]");
    let sent = fixture
        .log()
        .iter()
        .filter(|e| {
            e["path"]
                .as_str()
                .is_some_and(|path| path.starts_with("/delay/"))
        })
        .count();
    assert_eq!(sent, 8);
}
