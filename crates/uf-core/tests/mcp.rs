//! Client MCP ouvert depuis un fichier (plan 51) : stdio et HTTP, appels, étapes,
//! accord de la collection et fin des processus.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use uf_core::automation::{Control, Launch, StepState, execute};
use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::exec::realtime::{Event, RealtimeEngine};
use uf_core::history::HistoryPolicy;
use uf_core::realtime::{self, Draft, Live, Realtime};
use uf_core::realtime_run::{Until, play};
use uf_core::runner::{Pipeline, SendContext};
use uf_core::script::ScriptPool;
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_model::CoreError;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

const LIMIT: Duration = Duration::from_secs(20);
const PATH: &str = "collection/serveur.mcp.yaml";
const CALLS: &str = r#"calls:
  - name: météo
    target: get_weather
    arguments: '{ "city": "{{city}}", "days": 2 }'
  - { name: article, kind: resource, target: "test://articles/{{city}}" }
  - { name: salut, kind: prompt, target: saluer, arguments: '{ "nom": "Ada" }' }
"#;

struct Fixture {
    root: PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: MemSecretStore,
    collections: Collections,
    id: String,
    pool: ScriptPool,
    realtime: Realtime,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn stdio(more: &str) -> String {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/server/mcp/stdio.js");
    let script = serde_json::to_string(&script).unwrap();
    format!("transport: stdio\ncommand: node\nargs: [{script}{more}]\n")
}

fn fixture(name: &str, server: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("uf-core-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: &str| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    // Un guillemet dans une valeur ne casse pas les arguments.
    write(
        "collection/_folder.yaml",
        "format: 1\nid: ROOT\nvariables:\n  - { name: city, value: 'Pa\"ris' }\n",
    );
    write(
        PATH,
        &format!("format: 1\nid: MCP1\nname: Serveur\n{server}{CALLS}"),
    );
    let collections = Collections::in_memory().unwrap();
    let id = collections.add(&root).unwrap().collection.row.id.clone();
    collections.set_trusted(&id, true).unwrap();
    let tree = Tree::open(&root);
    tree.reconcile().unwrap();
    Fixture {
        settings: SettingsStore::new(SettingsFiles {
            install: None,
            user: root.join("absent.yaml"),
        }),
        secrets: MemSecretStore::new(),
        collections,
        id,
        pool: ScriptPool::new(Some(1)),
        realtime: Realtime {
            engine: Arc::new(RealtimeEngine::start()),
            http: Arc::new(HttpEngine::start()),
        },
        tree,
        root,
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
            collection_id: self.id.clone(),
            overrides: Default::default(),
        }
    }

    fn open(&self) -> Result<Arc<Live>, CoreError> {
        realtime::open(
            &self.pipeline(),
            PATH,
            &self.tree.read_request(PATH).unwrap(),
            &SendContext::default(),
            HistoryPolicy::default(),
            Arc::new(|_| {}),
        )
    }
}

fn answer(live: &Live, seq: u32) -> (Event, Value) {
    let event = live
        .wait_reply(seq, LIMIT, &|| false)
        .unwrap_or_else(|e| panic!("{e} {:#?}", live.session().events_after(0)));
    let value: Value = serde_json::from_str(&event.text).unwrap();
    (event, value["result"].clone())
}

fn raw(live: &Live, method: &str) -> Value {
    let content = json!({ "method": method, "params": {} }).to_string();
    let draft = json!({ "kind": "message", "value": { "content": content } });
    let seq = live.send(&Draft::from_json(&draft).unwrap()).unwrap();
    answer(live, seq).1
}

/// Sessions que le serveur tient ouvertes.
fn sessions(server: &TestServer) -> String {
    let address = server.url().trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "GET /mcp/sessions HTTP/1.0\r\nHost: {address}\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

/// Listes et appels des trois types d'éléments.
fn explore(live: &Live) {
    live.session()
        .wait_open(LIMIT, &|| false)
        .unwrap_or_else(|e| panic!("{e} {:#?}", live.session().events_after(0)));
    let handshake = live.session().handshake().unwrap();
    assert_eq!(handshake.protocol.as_deref(), Some("2025-11-25"));
    let presentation: Value = serde_json::from_str(&handshake.body).unwrap();
    assert_eq!(presentation["serverInfo"]["name"], "u-fetch-test");

    let tools = raw(live, "tools/list");
    assert_eq!(tools["tools"][0]["name"], "get_weather");
    assert_eq!(
        tools["tools"][0]["inputSchema"]["properties"]["city"]["type"],
        "string"
    );
    assert_eq!(
        raw(live, "resources/list")["resources"][0]["uri"],
        "test://accueil"
    );
    assert_eq!(
        raw(live, "resources/templates/list")["resourceTemplates"][0]["uriTemplate"],
        "test://articles/{id}"
    );
    assert_eq!(raw(live, "prompts/list")["prompts"][0]["name"], "saluer");

    let (event, weather) = answer(live, live.send_named("météo").unwrap());
    assert_eq!(weather["structuredContent"]["city"], "Pa\"ris");
    assert_eq!(event.name.as_deref(), Some("tools/call"));
    assert!(event.latency_ms.is_some());
    let (_, article) = answer(live, live.send_named("article").unwrap());
    assert!(
        article["contents"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Article Pa")
    );
    let (_, greeting) = answer(live, live.send_named("salut").unwrap());
    assert_eq!(greeting["messages"][0]["content"]["text"], "Salue Ada.");

    // Notifications du serveur pendant l'appel, avant sa réponse.
    let draft = json!({ "kind": "call", "value": { "name": "", "target": "slow" } });
    let seq = live.send(&Draft::from_json(&draft).unwrap()).unwrap();
    let (end, slow) = answer(live, seq);
    assert_eq!(slow["content"][0]["text"], "fini");
    let steps = live
        .session()
        .events_after(seq)
        .into_iter()
        .filter(|e| e.seq < end.seq && e.name.as_deref() == Some("notifications/message"))
        .count();
    assert_eq!(steps, 3);

    // Un appel refusé par le serveur se lit au journal, la session reste ouverte.
    let draft =
        json!({ "kind": "call", "value": { "name": "", "target": "absent", "kind": "prompt" } });
    let seq = live.send(&Draft::from_json(&draft).unwrap()).unwrap();
    let refused = live.wait_reply(seq, LIMIT, &|| false).unwrap();
    assert!(refused.text.contains("\"error\""), "{}", refused.text);
}

#[test]
fn http_lists_calls_and_closes_its_session() {
    let server = TestServer::start().unwrap();
    let f = fixture(
        "http",
        &format!(
            "transport: http\nurl: {}/mcp/secure\nauth: {{ type: bearer, token: test }}\n",
            server.url()
        ),
    );
    let live = f.open().unwrap();
    explore(&live);
    assert!(sessions(&server).contains("count\":1"));
    live.finish();
    assert!(sessions(&server).contains("count\":0"));
    assert_eq!(
        realtime::archive(&f.root, "MCP1").unwrap()[0].protocol,
        "mcp"
    );

    let f = fixture(
        "refused",
        &format!("transport: http\nurl: {}/mcp/secure\n", server.url()),
    );
    let live = f.open().unwrap();
    let error = live.session().wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error.code, "realtime-refused");
    assert_eq!(live.session().handshake().unwrap().status, 401);
}

fn alive(pid: &Value) -> bool {
    // Un processus tué reste « zombie » tant que le test ne l'a pas récolté.
    #[cfg(target_os = "linux")]
    if std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| stat.rsplit(") ").next().is_some_and(|s| s.starts_with('Z')))
    {
        return false;
    }
    Command::new("node")
        .args(["-e", &format!("process.kill({pid}, 0)")])
        .output()
        .unwrap()
        .status
        .success()
}

fn assert_dead(pids: &Value) {
    let deadline = Instant::now() + LIMIT;
    while pids.as_array().unwrap().iter().any(alive) {
        assert!(Instant::now() < deadline, "processus orphelins : {pids}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn spawn(live: &Live) -> Value {
    live.session().wait_open(LIMIT, &|| false).unwrap();
    let draft = json!({ "kind": "call", "value": { "name": "", "target": "spawn" } });
    let seq = live.send(&Draft::from_json(&draft).unwrap()).unwrap();
    let pids = answer(live, seq).1["content"][0]["text"].clone();
    let pids: Value = serde_json::from_str(pids.as_str().unwrap()).unwrap();
    assert!(pids.as_array().unwrap().iter().all(alive));
    pids
}

#[test]
fn stdio_lists_calls_and_leaves_no_process() {
    let f = fixture(
        "stdio",
        &format!(
            "{}env: [{{ name: VILLE, value: '{{{{city}}}}' }}]\n",
            stdio("")
        ),
    );
    let live = f.open().unwrap();
    explore(&live);
    let draft = json!({ "kind": "call", "value": {
        "name": "", "target": "env", "arguments": r#"{ "name": "VILLE" }"#
    } });
    let seq = live.send(&Draft::from_json(&draft).unwrap()).unwrap();
    assert_eq!(answer(&live, seq).1["content"][0]["text"], "Pa\"ris");
    let log = live.session().events_after(0);
    assert!(log.iter().any(|e| e.kind == "stderr" && e.text == "prêt"));

    // Déconnexion : le serveur et ce qu'il a lancé s'arrêtent.
    let pids = spawn(&live);
    live.finish();
    assert_dead(&pids);

    // Fermeture de l'application, session ouverte.
    let live = f.open().unwrap();
    let pids = spawn(&live);
    drop(live);
    drop(f);
    assert_dead(&pids);
}

#[test]
fn stdio_needs_trust_and_reports_failures() {
    let f = fixture("exit", &stdio(", --exit"));
    let live = f.open().unwrap();
    let error = live.session().wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error.code, "mcp-exited");
    let log = live.session().events_after(0);
    assert!(
        log.iter().any(|e| e.text == "configuration absente"),
        "{log:?}"
    );

    f.collections.set_trusted(&f.id, false).unwrap();
    assert_eq!(f.open().unwrap_err().code, "mcp-untrusted");

    let f = fixture("absent", "transport: stdio\ncommand: uf-absent\n");
    let live = f.open().unwrap();
    let error = live.session().wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error.code, "mcp-spawn");
}

#[test]
fn steps_and_whole_files_play_calls() {
    let f = fixture("auto", &stdio(""));
    let item = f.tree.read_request(PATH).unwrap();
    let played = play(
        &f.pipeline(),
        PATH,
        &item,
        &SendContext::default(),
        HistoryPolicy::default(),
        &Until::default(),
        &|| false,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(played.error, None);
    let results: Value = serde_json::from_slice(&played.exchange.body).unwrap();
    assert_eq!(results.as_array().unwrap().len(), 3, "{results}");
    assert_eq!(results[0]["structuredContent"]["temperature"], 20);

    let path = "automations/auto.auto.yaml";
    let text = r#"format: 1
id: A1
name: Auto
steps:
  - id: meteo
    request: MCP1
    connection: mcp
    actions:
      - call: { name: a, target: get_weather, arguments: '{ "city": "Oslo", "unit": "f" }' }
    extract:
      degres: { from: body, path: $.structuredContent.temperature }
  - id: suite
    connection: mcp
    actions:
      - call: { name: a, target: get_weather, arguments: '{ "city": "{{steps.meteo.degres}}" }' }
      - expect: { reply: true, path: $.result.structuredContent.city, equals: "68" }
      - message: météo
      - expect: { reply: true, path: $.result.structuredContent.temperature, equals: "20" }
  - id: faux
    connection: mcp
    actions:
      - call: { name: a, target: fail }
      - expect: { reply: true, path: $.result.isError, equals: "false" }
defaults: { onError: continue }
"#;
    FsStorage::new(&f.root)
        .write(path, text.as_bytes())
        .unwrap();
    f.tree.reconcile().unwrap();
    let automation = f.tree.read_automation(path).unwrap();
    let (report, _) = execute(
        &f.pipeline(),
        &automation,
        Launch::default(),
        None,
        &Arc::new(Control::new()),
        &mut |_| {},
    )
    .unwrap();
    let states: Vec<_> = report.steps.iter().map(|step| step.state).collect();
    let wanted = [StepState::Passed, StepState::Passed, StepState::Failed];
    assert_eq!(states, wanted, "{:#?}", report.steps);
}
