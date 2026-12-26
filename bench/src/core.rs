//! Mesures du cœur contre les budgets des plans 12, 13, 17, 18, 21, 26, 30 et 41.
//! Chacune passe par les fonctions qu'appellent l'app et la CLI.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use curl::easy::Easy;
use uf_core::collections::Collections;
use uf_core::db::{LocalDb, NewHistory};
use uf_core::exec::HttpEngine;
use uf_core::exec::realtime::RealtimeEngine;
use uf_core::history::{HistoryPolicy, HistoryQuery};
use uf_core::realtime::{self, Realtime};
use uf_core::runner::{Pipeline, RunPlan, SendContext, plan_items};
use uf_core::script::{NoHost, Phase, ScriptJob, ScriptPool, ScriptSource};
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

use crate::data;

type Emit<'a> = &'a dyn Fn(&str, f64, &str);

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    xs[xs.len() / 2]
}

/// Médiane en nanosecondes de `n` exécutions.
fn time(n: usize, mut run: impl FnMut()) -> f64 {
    median(
        (0..n)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1e9
            })
            .collect(),
    )
}

/// Mémoire de ce processus.
fn memory() -> u64 {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = Pid::from_u32(std::process::id());
    let Ok(mut sys) = System::new() else { return 0 };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    sys.process(pid).map_or(0, sysinfo::Process::memory)
}

/// Mémoire de plus, au plus haut, pendant `run`.
fn peak(run: impl FnOnce()) -> f64 {
    let before = memory();
    let (done, high) = (AtomicBool::new(false), AtomicU64::new(0));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                high.fetch_max(memory(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        run();
        done.store(true, Ordering::Relaxed);
    });
    high.into_inner().saturating_sub(before) as f64
}

pub fn run(emit: Emit<'_>) {
    tree(emit);
    history(emit);
    git(emit);
    body(emit);
    script(emit);
    let server = TestServer::start().expect("backend de test");
    send(emit, &server);
    collection(emit, &server);
}

fn tree(emit: Emit<'_>) {
    let root = data::collection(10_000);
    let open = || {
        let tree = Tree::open(&root);
        tree.reconcile().unwrap();
        assert!(!tree.snapshot().entries.is_empty());
        tree.close();
    };
    let cold = time(3, || {
        let _ = std::fs::remove_dir_all(root.join(".ufetch"));
        open();
    });
    emit("tree/open_10000_cold", cold, "ns");
    emit("tree/open_10000_warm", time(5, open), "ns");
}

fn history(emit: Emit<'_>) {
    const ROWS: i64 = 100_000;
    let path = data::data_dir("history-100k").join("local.db");
    let db = LocalDb::open(&path).unwrap();
    let query = |text: Option<&str>, offset| HistoryQuery {
        text: text.map(str::to_owned),
        offset,
        limit: 100,
        ..HistoryQuery::default()
    };
    let rows = |offset| uf_core::history::query(&db, &query(None, offset)).unwrap();
    if rows(ROWS as u32 - 1).len() != 1 {
        db.history_clear().unwrap();
        for i in 0..ROWS {
            let url = format!("https://api.exemple.test/resources/{i}?page={}", i % 50);
            db.history_insert(&NewHistory {
                exec_id: i,
                collection_id: "C1".into(),
                item_id: format!("R{}", i % 500),
                sent_at: 1_700_000_000_000 + i * 1000,
                method: ["GET", "POST", "PUT"][i as usize % 3].into(),
                host: "api.exemple.test".into(),
                status: Some(if i % 20 == 0 { 500 } else { 200 }),
                duration_ms: 12.0,
                size: 900.0,
                request: b"{}".to_vec(),
                request_text: format!("{url} jeton{} commande{i}", i % 1000),
                response_text: format!("{{\"id\":{i},\"name\":\"Article {i}\"}} ").repeat(20),
                url,
                ..NewHistory::default()
            })
            .unwrap();
        }
    }
    // Le pire de : un mot rare, un mot fréquent, un mot présent partout.
    let slowest = ["commande4242", "jeton7", "article"]
        .map(|text| {
            let query = query(Some(text), 0);
            time(5, || {
                assert!(!uf_core::history::query(&db, &query).unwrap().is_empty());
            })
        })
        .into_iter()
        .fold(0.0, f64::max);
    emit("history/search_100k", slowest, "ns");
    let page = time(5, || {
        assert_eq!(rows(90_000).len(), 100);
    });
    emit("history/page_100k", page, "ns");
}

fn git(emit: Emit<'_>) {
    let repo = data::git_repo(100_000);
    let page = |skip| {
        time(3, || {
            assert_eq!(
                uf_git::graph_page(&repo, skip, 200).unwrap().commits.len(),
                200
            );
        })
    };
    emit("git/graph_first_screen", page(0), "ns");
    emit("git/graph_page_50000", page(50_000), "ns");
}

fn body(emit: Emit<'_>) {
    let path = data::large_json(500);
    let open = || std::fs::File::open(&path).unwrap();
    let first = time(5, || {
        let found = uf_core::response::first_matches(open(), "$[*].name", 1_000).unwrap();
        assert!(found.more);
    });
    emit("body/jsonpath_500mb", first, "ns");
    let mut table = 0.0;
    let high = peak(|| {
        table = time(1, || {
            let page = uf_core::response::table_page(open(), None, 0.0, 100.0).unwrap();
            assert_eq!(page.rows.len(), 100);
        });
    });
    emit("body/table_500mb", table, "ns");
    emit("body/table_500mb_memory", high, "bytes");
}

fn script(emit: Emit<'_>) {
    let pool = ScriptPool::new(Some(1));
    let job = ScriptJob {
        phase: Phase::PreRequest,
        dialect: Default::default(),
        sources: vec![ScriptSource {
            origin: "banc".into(),
            code: "pm.environment.set('at', Date.now()); pm.request.headers.upsert({ key: 'X-At', value: pm.environment.get('at') });".into(),
        }],
        context: Default::default(),
        limits: Default::default(),
    };
    let nanos = time(200, || {
        let result = pool.run(job.clone(), Arc::new(NoHost));
        assert!(result.errors.is_empty(), "{:?}", result.errors);
    });
    emit("script/pre_request", nanos, "ns");
}

/// Un envoi par le moteur de l'app contre libcurl seul, vers la même adresse.
fn send(emit: Emit<'_>, server: &TestServer) {
    let url = format!("{}/anything/bench", server.url());
    let mut easy = Easy::new();
    easy.url(&url).unwrap();
    easy.write_function(|data| Ok(data.len())).unwrap();
    let bare = time(2_000, || easy.perform().unwrap());
    let engine = HttpEngine::start();
    let request = uf_core::exec::ResolvedRequest {
        method: "GET".into(),
        url,
        headers: Vec::new(),
        body: uf_core::exec::RequestBody::None,
        settings: RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap(),
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
        graphql: None,
        decode: None,
        inspect: None,
        llm: None,
        reception: uf_core::exec::Reception::default(),
    };
    let ours = time(2_000, || {
        let exchange = uf_core::send::wait(&engine, request.clone()).unwrap();
        assert_eq!(exchange.meta.status, 200);
    });
    emit("send/p50", ours, "ns");
    emit("send/overhead_vs_curl_p50", ours - bare, "ns");
}

/// Runner et WebSocket, sur une vraie collection.
fn collection(emit: Emit<'_>, server: &TestServer) {
    const REQUESTS: u32 = 1_000;
    let root = data::data_dir("session");
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: String| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Banc\n".into());
    write(
        "collection/_folder.yaml",
        format!(
            "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {}\n",
            server.url()
        ),
    );
    let paths: Vec<String> = (0..REQUESTS)
        .map(|i| format!("collection/r{i:04}.req.yaml"))
        .collect();
    for (i, path) in paths.iter().enumerate() {
        write(
            path,
            format!(
                "format: 1\nid: R{i}\nname: R{i}\nmethod: GET\nurl: \"{{{{baseUrl}}}}/anything?i={i}\"\n\
                 scripts:\n  postResponse: |\n    pm.test('statut', () => pm.response.to.have.status(200));\n    pm.test('i', () => pm.expect(pm.response.json().query.i).to.eql('{i}'));\n"
            ),
        );
    }
    write(
        "collection/flood.ws.yaml",
        format!(
            "format: 1\nid: WS1\nname: Flood\nurl: \"{}/ws/flood?count=100000\"\n",
            server.url().replace("http", "ws")
        ),
    );
    let collections = Collections::in_memory().unwrap();
    let collection_id = collections.add(&root).unwrap().collection.row.id.clone();
    collections.set_trusted(&collection_id, true).unwrap();
    let tree = Tree::open(&root);
    tree.reconcile().unwrap();
    let settings = SettingsStore::new(SettingsFiles {
        install: None,
        user: root.join("absent.yaml"),
    });
    let (secrets, pool) = (MemSecretStore::new(), ScriptPool::new(None));
    let http = Arc::new(HttpEngine::start());
    let sender = http.clone();
    let pipeline = Pipeline {
        tree: &tree,
        settings: &settings,
        collections: Some(&collections),
        pool: &pool,
        secrets: &secrets,
        send: Arc::new(move |request| uf_core::send::wait(&sender, request)),
        realtime: Some(Realtime {
            engine: Arc::new(RealtimeEngine::start()),
            http,
        }),
        collection_id,
        overrides: Default::default(),
    };
    let plan = RunPlan::new(plan_items(&tree, &paths).unwrap());
    let elapsed = time(1, || {
        let report = uf_core::runner::run(
            &pipeline,
            &plan,
            "BANC",
            Arc::new(AtomicBool::new(false)),
            Arc::default(),
            |_| {},
        );
        assert_eq!(
            (report.summary.passed, report.summary.failed),
            (REQUESTS, 0)
        );
    });
    emit("runner/1000_requests", elapsed, "ns");
    flood(emit, &pipeline, &root);
}

fn flood(emit: Emit<'_>, pipeline: &Pipeline<'_>, root: &Path) {
    let path = "collection/flood.ws.yaml";
    let item = pipeline.tree.read_request(path).unwrap();
    let mut elapsed = 0.0;
    let high = peak(|| {
        elapsed = time(1, || {
            let live = realtime::open(
                pipeline,
                path,
                &item,
                &SendContext::default(),
                HistoryPolicy::default(),
                Arc::new(|_| {}),
            )
            .unwrap();
            while !live.session().state().is_over() {
                std::thread::sleep(Duration::from_millis(5));
            }
            // Fermée côté réseau : le dernier lot s'écrit encore dans l'archive.
            let ended = loop {
                let sessions = realtime::archive(root, "WS1").unwrap();
                match sessions.into_iter().next() {
                    Some(session) if session.ended_at.is_some() => break session,
                    _ => std::thread::sleep(Duration::from_millis(20)),
                }
            };
            // Les 100 000 messages, et la fermeture : aucune perte.
            assert_eq!(ended.received, 100_001);
            drop(live);
        });
    });
    emit("realtime/100k_messages", elapsed, "ns");
    emit("realtime/100k_messages_memory", high, "bytes");
}
