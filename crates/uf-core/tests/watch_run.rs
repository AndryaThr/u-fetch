//! Mode watch (plan 40) contre le vrai moteur et le backend de test : rafale
//! fusionnée, relance unique, arrêt sans orpheline, régression et historique.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::runner::Pipeline;
use uf_core::script::ScriptPool;
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_core::watch_run::{self, WatchEvent, WatchRecord, WatchRun, WatchTarget, WatchTriggers};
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

fn fixture(url: &str, name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("uf-core-watch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: String| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Watch\n".to_owned());
    write(".gitignore", ".ufetch/\n".to_owned());
    write(
        "collection/_folder.yaml",
        format!("format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {url}\n"),
    );
    write(
        "collection/api/_folder.yaml",
        "format: 1\nid: API\nname: Api\n".to_owned(),
    );
    write(
        "collection/api/one.req.yaml",
        one(&format!("{url}/status/200")),
    );
    write(
        "collection/api/two.req.yaml",
        "format: 1\nid: R2\nname: Two\nmethod: GET\nurl: \"{{baseUrl}}/anything?two=1\"\n"
            .to_owned(),
    );
    write(
        "collection/chain/_folder.yaml",
        "format: 1\nid: CHAIN\nname: Chain\n".to_owned(),
    );
    write(
        "collection/chain/01-slow.req.yaml",
        "format: 1\nid: S1\nname: Slow\nmethod: GET\nurl: \"{{baseUrl}}/delay/5000\"\n".to_owned(),
    );
    write(
        "collection/chain/02-next.req.yaml",
        "format: 1\nid: S2\nname: Next\nmethod: GET\nurl: \"{{baseUrl}}/anything?after=1\"\n"
            .to_owned(),
    );
    write(
        "collection/chain/03-last.req.yaml",
        "format: 1\nid: S3\nname: Last\nmethod: GET\nurl: \"{{baseUrl}}/anything?after=2\"\n"
            .to_owned(),
    );
    write(
        "automations/auto.auto.yaml",
        "format: 1\nid: A1\nname: Auto\nsteps:\n  - id: ping\n    http:\n      method: GET\n      url: \"{{baseUrl}}/anything?watch=auto\"\n"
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

/// Requête avec un test `expect.status` qui passe sur la réponse de `url`.
fn one(url: &str) -> String {
    format!(
        "format: 1\nid: R1\nname: One\nmethod: GET\nurl: \"{url}\"\nexpect:\n  status:\n    - 200\n"
    )
}

impl Fixture {
    fn pipeline(&self, cancel: Arc<AtomicBool>) -> Pipeline<'_> {
        let engine = self.engine.clone();
        Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: &self.secrets,
            send: Arc::new(move |request| {
                uf_core::send::wait_unless(&engine, request, &|| cancel.load(Ordering::SeqCst))
            }),
            realtime: None,
            collection_id: self.collection_id.clone(),
            overrides: Default::default(),
        }
    }

    fn write(&self, path: &str, text: &str) {
        // Écriture atomique, comme l'application : jamais de fichier lu vide.
        FsStorage::new(&self.root)
            .write(path, text.as_bytes())
            .unwrap();
    }

    /// Journal du backend, dans l'ordre de réception.
    fn log(&self, server: &TestServer) -> Vec<serde_json::Value> {
        let res = server.admin("GET", "/log?limit=10000", None).unwrap();
        let value: serde_json::Value = serde_json::from_str(&res.body).unwrap();
        value["entries"].as_array().unwrap().clone()
    }
}

/// Prochain événement, avec panique explicite au-delà du délai.
fn next(rx: &Receiver<WatchEvent>, timeout: Duration) -> WatchEvent {
    rx.recv_timeout(timeout).expect("événement du mode watch")
}

/// Première exécution terminée (ignore `RunStarted`).
fn finished(rx: &Receiver<WatchEvent>, timeout: Duration) -> WatchRecord {
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match next(rx, left) {
            WatchEvent::RunFinished { record } => return record,
            WatchEvent::Failed { error } => panic!("watch en échec : {error}"),
            _ => {}
        }
    }
}

fn spec(target: WatchTarget) -> WatchRun {
    WatchRun {
        target,
        triggers: WatchTriggers {
            collection: true,
            ..WatchTriggers::default()
        },
        debounce: Duration::from_millis(300),
        environment: None,
    }
}

#[test]
fn fifty_modifications_in_a_burst_run_once() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "burst");
    let cancel = Arc::new(AtomicBool::new(false));
    let target = WatchTarget::Request {
        path: "collection/api/one.req.yaml".to_owned(),
    };
    let spec = spec(target.clone());
    let (tx, rx) = mpsc::channel();
    let summary = std::thread::scope(|scope| {
        let pipeline = fixture.pipeline(cancel.clone());
        let thread_spec = spec.clone();
        let thread_cancel = cancel.clone();
        let thread = scope.spawn(move || {
            let tx = tx.clone();
            watch_run::run(&pipeline, &thread_spec, thread_cancel, move |event| {
                let _ = tx.send(event);
            })
        });
        let first = finished(&rx, Duration::from_secs(20));
        assert_eq!(first.summary.requests, 1, "{first:?}");
        assert_eq!(first.summary.failed, 0, "{first:?}");
        assert_eq!(first.tests.len(), 1);
        assert!(first.tests[0].passed);
        let path = "collection/api/one.req.yaml";
        let original = one(&format!("{}/status/200", server.url()));
        fixture.write(path, &original);
        let _ = rx.recv_timeout(Duration::from_millis(50));
        // 50 écritures en rafale : le debounce doit les réduire à un signal.
        for round in 0..50 {
            fixture.write(path, &format!("{original}# rafale {round}\n"));
        }
        let second = finished(&rx, Duration::from_secs(20));
        assert_eq!(second.summary.requests, 1, "{second:?}");
        assert_eq!(second.summary.failed, 0, "{second:?}");
        assert!(
            rx.recv_timeout(Duration::from_millis(900)).is_err(),
            "une seule relance attendue"
        );
        cancel.store(true, Ordering::SeqCst);
        thread.join().unwrap().unwrap()
    });
    assert_eq!(summary.runs, 2);
    assert!(summary.stopped);
    let history = watch_run::history(&fixture.tree, &target, 10).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].summary.requests, 1);
}

#[test]
fn stop_during_execution_cancels_in_flight_and_sends_nothing_more() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "stop");
    let cancel = Arc::new(AtomicBool::new(false));
    let target = WatchTarget::Folder {
        path: "collection/chain".to_owned(),
    };
    let spec = spec(target);
    let (tx, rx) = mpsc::channel();
    let (summary, elapsed, stop_ms) = std::thread::scope(|scope| {
        let pipeline = fixture.pipeline(cancel.clone());
        let thread_spec = spec.clone();
        let thread_cancel = cancel.clone();
        let thread = scope.spawn(move || {
            let tx = tx.clone();
            watch_run::run(&pipeline, &thread_spec, thread_cancel, move |event| {
                let _ = tx.send(event);
            })
        });
        // L'exécution initiale est lancée : attendre que la requête lente parte.
        match next(&rx, Duration::from_secs(20)) {
            WatchEvent::RunStarted { .. } => {}
            other => panic!("début d'exécution attendu : {other:?}"),
        }
        std::thread::sleep(Duration::from_millis(400));
        let stopped_at = Instant::now();
        let stop_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
            * 1000.0;
        cancel.store(true, Ordering::SeqCst);
        let result = thread.join().unwrap().unwrap();
        (result, stopped_at.elapsed(), stop_ms)
    });
    assert!(
        elapsed < Duration::from_secs(2),
        "l'envoi en vol doit être annulé : {elapsed:?}"
    );
    assert_eq!(summary.runs, 0, "exécution interrompue, pas un résultat");
    assert!(summary.stopped);
    // Laisse au backend le temps de journaliser la coupure, puis plus rien.
    std::thread::sleep(Duration::from_millis(600));
    let after = fixture.log(&server);
    // Les requêtes déjà parties avant l'arrêt (le dossier en a d'autres) sont
    // légitimes ; aucune ne doit avoir été reçue après le drapeau d'arrêt.
    let late: Vec<f64> = after
        .iter()
        .filter_map(|entry| entry["receivedAt"].as_f64())
        .filter(|at| *at > stop_ms + 5.0)
        .collect();
    assert!(
        late.is_empty(),
        "aucune requête reçue après l'arrêt : {late:?} (arrêt à {stop_ms})"
    );
    std::thread::sleep(Duration::from_millis(800));
    let later = fixture.log(&server);
    assert_eq!(
        later.len(),
        after.len(),
        "plus aucune requête après l'arrêt"
    );
}

#[test]
fn a_trigger_during_execution_becomes_one_relaunch_at_the_end() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "relaunch");
    let target = WatchTarget::Request {
        path: "collection/api/two.req.yaml".to_owned(),
    };
    let path = "collection/api/two.req.yaml";
    let slow = "format: 1\nid: R2\nname: Two\nmethod: GET\nurl: \"{{baseUrl}}/delay/600?two=1\"\n";
    fixture.write(path, slow);
    let cancel = Arc::new(AtomicBool::new(false));
    let mut spec = spec(target);
    spec.debounce = Duration::from_millis(150);
    let (tx, rx) = mpsc::channel();
    let summary = std::thread::scope(|scope| {
        let pipeline = fixture.pipeline(cancel.clone());
        let thread_spec = spec.clone();
        let thread_cancel = cancel.clone();
        let thread = scope.spawn(move || {
            let tx = tx.clone();
            watch_run::run(&pipeline, &thread_spec, thread_cancel, move |event| {
                let _ = tx.send(event);
            })
        });
        match next(&rx, Duration::from_secs(20)) {
            WatchEvent::RunStarted { .. } => {}
            other => panic!("début d'exécution attendu : {other:?}"),
        }
        // Plusieurs modifications pendant l'exécution en cours.
        for round in 0..5 {
            fixture.write(path, &format!("{slow}# pendant {round}\n"));
            std::thread::sleep(Duration::from_millis(20));
        }
        let first = finished(&rx, Duration::from_secs(20));
        assert_eq!(first.summary.requests, 1, "{first:?}");
        let second = finished(&rx, Duration::from_secs(20));
        assert_eq!(second.summary.requests, 1, "{second:?}");
        assert!(
            rx.recv_timeout(Duration::from_millis(700)).is_err(),
            "les déclenchements pendant l'exécution se fondent en une relance"
        );
        cancel.store(true, Ordering::SeqCst);
        thread.join().unwrap().unwrap()
    });
    assert_eq!(summary.runs, 2);
}

#[test]
fn regression_is_emitted_when_a_test_turns_red_and_history_remembers_it() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "regression");
    let target = WatchTarget::Request {
        path: "collection/api/one.req.yaml".to_owned(),
    };
    let path = "collection/api/one.req.yaml";
    let green = one(&format!("{}/status/200", server.url()));
    let red = one(&format!("{}/status/500", server.url()));
    let cancel = Arc::new(AtomicBool::new(false));
    let mut spec = spec(target.clone());
    spec.debounce = Duration::from_millis(120);
    let (tx, rx) = mpsc::channel();
    let summary = std::thread::scope(|scope| {
        let pipeline = fixture.pipeline(cancel.clone());
        let thread_spec = spec.clone();
        let thread_cancel = cancel.clone();
        let thread = scope.spawn(move || {
            let tx = tx.clone();
            watch_run::run(&pipeline, &thread_spec, thread_cancel, move |event| {
                let _ = tx.send(event);
            })
        });
        let first = finished(&rx, Duration::from_secs(20));
        assert!(first.tests[0].passed);
        assert!(first.regressions.is_empty());
        // Vert → rouge : événement `regression`, test nommé.
        fixture.write(path, &red);
        let second = finished(&rx, Duration::from_secs(20));
        assert_eq!(second.summary.failed_tests, 1, "{second:?}");
        assert_eq!(second.tests[0].name, "One › expect.status");
        assert!(!second.tests[0].passed);
        assert_eq!(second.regressions, ["One › expect.status"]);
        match next(&rx, Duration::from_secs(5)) {
            WatchEvent::Regression { tests, .. } => {
                assert_eq!(tests, ["One › expect.status"]);
            }
            other => panic!("régression attendue : {other:?}"),
        }
        // Rouge → vert, puis vert → rouge de nouveau (pas de faux positif).
        fixture.write(path, &green);
        let third = finished(&rx, Duration::from_secs(20));
        assert!(third.tests[0].passed);
        assert!(third.regressions.is_empty());
        fixture.write(path, &red);
        let fourth = finished(&rx, Duration::from_secs(20));
        assert_eq!(fourth.regressions, ["One › expect.status"]);
        match next(&rx, Duration::from_secs(5)) {
            WatchEvent::Regression { .. } => {}
            other => panic!("régression attendue : {other:?}"),
        }
        cancel.store(true, Ordering::SeqCst);
        thread.join().unwrap().unwrap()
    });
    assert_eq!(summary.runs, 4);
    let history = watch_run::history(&fixture.tree, &target, 10).unwrap();
    assert_eq!(history.len(), 4);
    assert_eq!(history[0].regressions, ["One › expect.status"]);
    assert!(
        history[1].tests[0].passed,
        "la course précédente était verte"
    );
    assert!(!history[2].tests[0].passed);

    // Une nouvelle session relit l'historique : toujours rouge n'est pas une
    // régression ; il faut un passage vert → rouge dans la nouvelle session.
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let summary = std::thread::scope(|scope| {
        let pipeline = fixture.pipeline(cancel.clone());
        let thread_spec = spec.clone();
        let thread_cancel = cancel.clone();
        let thread = scope.spawn(move || {
            let tx = tx.clone();
            watch_run::run(&pipeline, &thread_spec, thread_cancel, move |event| {
                let _ = tx.send(event);
            })
        });
        let first = finished(&rx, Duration::from_secs(20));
        assert!(
            first.regressions.is_empty(),
            "rouge depuis la session précédente"
        );
        fixture.write(path, &green);
        let second = finished(&rx, Duration::from_secs(20));
        assert!(second.tests[0].passed);
        assert!(second.regressions.is_empty());
        fixture.write(path, &red);
        let third = finished(&rx, Duration::from_secs(20));
        assert_eq!(third.regressions, ["One › expect.status"]);
        cancel.store(true, Ordering::SeqCst);
        thread.join().unwrap().unwrap()
    });
    assert_eq!(summary.runs, 3);
}

#[test]
fn automation_target_follows_the_interval_timer() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "interval");
    let target = WatchTarget::Automation {
        path: "automations/auto.auto.yaml".to_owned(),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let spec = WatchRun {
        target,
        triggers: WatchTriggers {
            collection: false,
            paths: Vec::new(),
            interval: Some(Duration::from_millis(250)),
        },
        debounce: Duration::from_millis(100),
        environment: None,
    };
    let (tx, rx) = mpsc::channel();
    let summary = std::thread::scope(|scope| {
        let pipeline = fixture.pipeline(cancel.clone());
        let thread_spec = spec.clone();
        let thread_cancel = cancel.clone();
        let thread = scope.spawn(move || {
            let tx = tx.clone();
            watch_run::run(&pipeline, &thread_spec, thread_cancel, move |event| {
                let _ = tx.send(event);
            })
        });
        let first = finished(&rx, Duration::from_secs(20));
        assert_eq!(first.summary.requests, 1, "{first:?}");
        let second = finished(&rx, Duration::from_secs(20));
        assert_eq!(second.summary.requests, 1, "{second:?}");
        assert_ne!(first.run_id, second.run_id);
        cancel.store(true, Ordering::SeqCst);
        thread.join().unwrap().unwrap()
    });
    assert!(summary.runs >= 2);
    let runs = uf_core::automation::past_runs(&fixture.tree, "A1").unwrap();
    assert!(
        runs.len() >= 2,
        "automatisation historique : {}",
        runs.len()
    );
    let log = fixture.log(&server);
    assert!(
        log.iter()
            .any(|entry| entry["path"] == "/anything" && entry["query"]["watch"] == "auto"),
        "automatisation passée par le vrai moteur"
    );
}

#[test]
fn external_directory_and_file_triggers_follow_the_source() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "external");
    let src = fixture.root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let file = src.join("app.js");
    std::fs::write(&file, "const a = 1;\n").unwrap();
    let target = WatchTarget::Request {
        path: "collection/api/two.req.yaml".to_owned(),
    };
    for path in [src.clone(), file.clone()] {
        let cancel = Arc::new(AtomicBool::new(false));
        let spec = WatchRun {
            target: target.clone(),
            triggers: WatchTriggers {
                collection: false,
                paths: vec![path.clone()],
                interval: None,
            },
            debounce: Duration::from_millis(150),
            environment: None,
        };
        let (tx, rx) = mpsc::channel();
        let summary = std::thread::scope(|scope| {
            let pipeline = fixture.pipeline(cancel.clone());
            let thread_spec = spec.clone();
            let thread_cancel = cancel.clone();
            let thread = scope.spawn(move || {
                let tx = tx.clone();
                watch_run::run(&pipeline, &thread_spec, thread_cancel, move |event| {
                    let _ = tx.send(event);
                })
            });
            let _ = finished(&rx, Duration::from_secs(20));
            std::fs::write(&file, format!("const a = {};\n", path.display())).unwrap();
            let _ = finished(&rx, Duration::from_secs(20));
            assert!(
                rx.recv_timeout(Duration::from_millis(600)).is_err(),
                "une seule relance par modification"
            );
            cancel.store(true, Ordering::SeqCst);
            thread.join().unwrap().unwrap()
        });
        assert_eq!(summary.runs, 2);
    }
}

#[test]
fn invalid_watch_specifications_fail_early() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url(), "invalid");
    let cancel = Arc::new(AtomicBool::new(false));
    let pipeline = fixture.pipeline(cancel);
    let target = WatchTarget::Request {
        path: "collection/api/one.req.yaml".to_owned(),
    };
    let mut spec = WatchRun {
        target: target.clone(),
        triggers: WatchTriggers::default(),
        debounce: Duration::from_millis(300),
        environment: None,
    };
    assert_eq!(
        watch_run::check(&pipeline, &spec).unwrap_err().code,
        "watch-no-triggers"
    );
    spec.triggers.collection = true;
    watch_run::check(&pipeline, &spec).unwrap();
    spec.triggers.paths = vec![fixture.root.join("absent")];
    assert_eq!(
        watch_run::check(&pipeline, &spec).unwrap_err().code,
        "watch-path-missing"
    );
    spec.triggers.paths.clear();
    spec.triggers.interval = Some(Duration::ZERO);
    assert_eq!(
        watch_run::check(&pipeline, &spec).unwrap_err().code,
        "watch-interval-zero"
    );
    spec.triggers.interval = Some(Duration::from_millis(100));
    spec.target = WatchTarget::Automation {
        path: "collection/api/one.req.yaml".to_owned(),
    };
    assert_eq!(
        watch_run::check(&pipeline, &spec).unwrap_err().code,
        "watch-target-kind"
    );
    spec.target = WatchTarget::Request {
        path: "collection/absent.req.yaml".to_owned(),
    };
    assert_eq!(
        watch_run::check(&pipeline, &spec).unwrap_err().code,
        "watch-target-unknown"
    );
}
