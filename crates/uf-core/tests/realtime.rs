//! Sessions temps réel ouvertes depuis des fichiers de la collection (plan 41).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::exec::realtime::{Direction, Event, RealtimeEngine, SessionState};
use uf_core::history::HistoryPolicy;
use uf_core::realtime::{self, Draft, Live, LiveUpdate, Realtime};
use uf_core::runner::{Pipeline, SendContext};
use uf_core::script::ScriptPool;
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_model::CoreError;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

/// Large : en débogage, un gros flux est lent quand toute la suite tourne à côté.
const LIMIT: Duration = Duration::from_secs(60);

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

fn fixture(name: &str, files: &[(&str, &str)]) -> Fixture {
    let server = TestServer::start().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-rt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: &str| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    write(".gitignore", ".ufetch/\n");
    let url = server.url();
    write(
        "collection/_folder.yaml",
        &format!(
            "format: 1\nid: ROOT\nheaders:\n  - name: X-Folder\n    value: dossier\nvariables:\n  - name: baseUrl\n    value: {url}\n  - name: wsUrl\n    value: {}\n  - name: room\n    value: salon\n",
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
        pool: ScriptPool::new(Some(1)),
        realtime: Realtime {
            engine: Arc::new(RealtimeEngine::start()),
            http: Arc::new(HttpEngine::start()),
        },
        tree,
        root,
        server,
    }
}

type Seen = Arc<Mutex<Vec<LiveUpdate>>>;

impl Fixture {
    fn open(&self, path: &str) -> Result<(Arc<Live>, Seen), CoreError> {
        self.open_item(path, &self.tree.read_request(path)?)
    }

    fn open_item(
        &self,
        path: &str,
        item: &uf_store::file::Item,
    ) -> Result<(Arc<Live>, Seen), CoreError> {
        let http = self.realtime.http.clone();
        let pipeline = Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: &self.secrets,
            send: Arc::new(move |request| uf_core::send::wait(&http, request)),
            realtime: Some(self.realtime.clone()),
            collection_id: self.collection_id.clone(),
            overrides: Default::default(),
        };
        let seen = Seen::default();
        let sink = seen.clone();
        let live = realtime::open(
            &pipeline,
            path,
            item,
            &SendContext::default(),
            HistoryPolicy::default(),
            Arc::new(move |update| sink.lock().unwrap().push(update)),
        )?;
        Ok((live, seen))
    }
}

fn until<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(start.elapsed() < LIMIT, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn events(seen: &Seen) -> Vec<Event> {
    seen.lock()
        .unwrap()
        .iter()
        .filter_map(|update| match update {
            LiveUpdate::Events { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn over(live: &Live) {
    until("fin de session", || {
        live.session().state().is_over().then_some(())
    });
}

const CHAT: &str = r#"format: 1
id: WS1
name: Chat
url: "{{wsUrl}}/ws/jsonrpc"
messages:
  - name: somme
    type: json
    content: '{ "method": "add", "params": [1, 2] }'
  - name: muet
    type: json
    content: '{ "method": "mute" }'
onOpen:
  - message: somme
correlation:
  request: $.id
  response: $.id
  timeoutMs: 300
  jsonRpc: true
scripts:
  onOpen: |
    const reply = await uf.rt.expectReply({ method: "echo", params: "{{room}}" }, { timeoutMs: 3000 });
    pm.test("réponse", () => pm.expect(reply.json().result).to.eql("{{room}}"));
  onMessage: |
    const message = uf.rt.message.json();
    if (message.result === 3) pm.variables.set("somme", message.result);
"#;

#[test]
fn json_rpc_pairs_scripts_and_archive() {
    let f = fixture("rpc", &[("collection/chat.ws.yaml", CHAT)]);
    let (live, seen) = f.open("collection/chat.ws.yaml").unwrap();
    live.session().wait_open(LIMIT, &|| false).unwrap();
    let reply = until("réponse appariée", || {
        events(&seen).into_iter().find(|event| {
            event.direction == Direction::Received && event.text.contains("\"result\":3")
        })
    });
    assert!(reply.latency_ms.is_some() && reply.reply_to.is_some());
    // Appel sans réponse : signalé après son délai.
    let muted = live.send_named("muet").unwrap();
    until("délai signalé", || {
        events(&seen)
            .into_iter()
            .find(|event| event.kind == "timeout" && event.reply_to == Some(muted))
    });
    let tests: Vec<_> = until("test du script", || {
        let tests: Vec<_> = seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|update| match update {
                LiveUpdate::Script { report } => {
                    assert!(report.errors.is_empty(), "{:?}", report.errors);
                    Some(report.tests.clone())
                }
                _ => None,
            })
            .flatten()
            .collect();
        (!tests.is_empty()).then_some(tests)
    });
    assert!(tests[0].passed, "{tests:?}");
    assert_eq!(
        live.send_named("inconnu").unwrap_err().code,
        "realtime-message-unknown"
    );
    live.session().close(1000, "");
    over(&live);
    // L'archive contient les mêmes messages, dans l'ordre.
    let archived = until("archive complète", || {
        realtime::archive(&f.root, "WS1")
            .unwrap()
            .into_iter()
            .find(|session| session.ended_at.is_some())
    });
    assert_eq!(
        (archived.protocol.as_str(), &*archived.state),
        ("ws", "closed")
    );
    let stored = realtime::archived_events(&f.root, archived.id, 0, 1000).unwrap();
    let shape = |list: &[Event]| -> Vec<_> {
        list.iter()
            .map(|e| {
                (
                    e.seq,
                    e.direction,
                    e.kind.clone(),
                    e.text.clone(),
                    e.reply_to,
                )
            })
            .collect()
    };
    assert_eq!(shape(&stored), shape(&events(&seen)));
    assert_eq!(archived.sent + archived.received, {
        let count = stored.iter().filter(|e| e.direction != Direction::System);
        count.count() as u32
    });
    // Une session comparée à elle-même est identique.
    let rows = realtime::compare(&f.root, archived.id, archived.id).unwrap();
    assert!(!rows.is_empty() && rows.iter().all(|row| row.left == row.right));
}

#[test]
fn open_messages_are_replayed_after_a_reconnection_with_inherited_headers() {
    let f = fixture(
        "flaky",
        &[
            (
                "collection/flaky.ws.yaml",
                "format: 1\nid: WS2\nname: Flaky\nurl: \"{{wsUrl}}/ws/flaky\"\nsettings:\n  reconnect:\n    maxAttempts: 2\n    backoffMs: 20\nmessages:\n  - name: salut\n    content: bonjour {{room}}\nonOpen:\n  - message: salut\n",
            ),
            (
                "collection/echo.ws.yaml",
                "format: 1\nid: WS3\nname: Echo\nurl: \"{{wsUrl}}/ws/echo\"\nparams:\n  - name: room\n    value: \"{{room}}\"\nmessages:\n  - name: headers\n    content: headers\n  - name: hexa\n    type: binary\n    encoding: hex\n    content: 00 ff\nonOpen:\n  - message: headers\n",
            ),
        ],
    );
    let (live, _) = f.open("collection/flaky.ws.yaml").unwrap();
    over(&live);
    let echoes: Vec<_> = live
        .session()
        .events_after(0)
        .into_iter()
        .filter(realtime::is_message)
        .map(|event| event.text)
        .collect();
    assert_eq!(echoes, ["bonjour salon"; 3]);
    let (live, _) = f.open("collection/echo.ws.yaml").unwrap();
    let headers = live
        .session()
        .wait_for(0, LIMIT, &|| false, realtime::is_message)
        .unwrap();
    assert!(
        headers.text.contains("\"x-folder\":\"dossier\""),
        "{headers:?}"
    );
    let seq = live.send_named("hexa").unwrap();
    let echo = live
        .session()
        .wait_for(seq, LIMIT, &|| false, realtime::is_message)
        .unwrap();
    assert_eq!(echo.bytes(), [0, 255]);
}

#[test]
fn sse_and_socketio_files_open_with_event_scripts() {
    let f = fixture(
        "events",
        &[
            (
                "collection/flux.sse.yaml",
                "format: 1\nid: SSE1\nname: Flux\nmethod: GET\nurl: \"{{baseUrl}}/sse/typed\"\nsse:\n  events:\n    - order.created\n    - order.paid\nscripts:\n  onEvent:\n    order.paid: |\n      pm.test(\"payé\", () => pm.expect(uf.rt.message.data).to.eql(\"ligne 1\\nligne 2\"));\n",
            ),
            (
                "collection/jeu.sio.yaml",
                "format: 1\nid: SIO1\nname: Jeu\nurl: \"{{baseUrl}}\"\nsocketio:\n  version: 4\n  path: /sio4\n  namespace: /private\n  auth:\n    token: secret\nemits:\n  - name: rejoindre\n    event: join\n    args:\n      - \"{{room}}\"\n      - Ada\n    ack: true\nonOpen:\n  - emit: rejoindre\nscripts:\n  onEvent:\n    state: |\n      const [ack] = [await uf.rt.emit(\"echo\", { a: 1 })];\n      pm.test(\"ack\", () => pm.expect(ack).to.eql({ a: 1 }));\n",
            ),
        ],
    );
    let passed = |seen: &Seen, name: &str| {
        seen.lock().unwrap().iter().find_map(|update| match update {
            LiveUpdate::Script { report } => {
                assert!(report.errors.is_empty(), "{:?}", report.errors);
                let test = report.tests.iter().find(|test| test.name == name)?;
                assert!(test.passed, "{test:?}");
                Some(())
            }
            _ => None,
        })
    };
    let (live, seen) = f.open("collection/flux.sse.yaml").unwrap();
    over(&live);
    assert_eq!(live.session().state(), SessionState::Closed);
    until("script SSE", || passed(&seen, "payé"));
    let (live, seen) = f.open("collection/jeu.sio.yaml").unwrap();
    until("script Socket.IO", || passed(&seen, "ack"));
    let state = live
        .session()
        .wait_for(0, LIMIT, &|| false, |e| e.name.as_deref() == Some("state"))
        .unwrap();
    assert_eq!(state.text, "[{\"room\":\"salon\",\"players\":[\"Ada\"]}]");
    drop(f.server);
}

/// Lot P4 du plan 42 : le fichier suffit à s'abonner, envoyer et accuser.
#[test]
fn a_stomp_file_subscribes_sends_and_replays() {
    let f = fixture(
        "stomp",
        &[(
            "collection/broker.ws.yaml",
            "format: 1\nid: WS9\nname: Broker\nurl: \"{{wsUrl}}/ws/stomp\"\nstomp:\n  login: guest\n  passcode: guest\n  subscriptions:\n    - destination: /queue/{{room}}\n      ack: client\nmessages:\n  - name: salut\n    type: json\n    content: '{\"a\":\"{{room}}\"}'\n    destination: /queue/{{room}}\n    headers:\n      - name: x-room\n        value: \"{{room}}\"\nonOpen:\n  - message: salut\n",
        )],
    );
    let (live, _) = f.open("collection/broker.ws.yaml").unwrap();
    let message = live
        .session()
        .wait_for(0, LIMIT, &|| false, realtime::is_message)
        .unwrap();
    assert_eq!(message.name.as_deref(), Some("/queue/salon"));
    assert_eq!(message.text, "{\"a\":\"salon\"}");
    let detail = message.detail.unwrap();
    assert!(
        detail.contains("application/json") && detail.contains("x-room"),
        "{detail}"
    );
    live.session()
        .wait_for(message.seq, LIMIT, &|| false, |e| {
            e.kind == "ack" && e.reply_to == Some(message.seq)
        })
        .unwrap();
    let draft = serde_json::json!({ "kind": "unsubscribe", "value": "/queue/{{room}}" });
    live.send(&Draft::from_json(&draft).unwrap()).unwrap();
    live.finish();
}

#[test]
fn a_flood_is_archived_without_loss() {
    let f = fixture(
        "flood",
        &[(
            "collection/flood.ws.yaml",
            "format: 1\nid: WS4\nname: Flood\nurl: \"{{wsUrl}}/ws/flood?count=20000\"\nsettings:\n  logSize: 100\n",
        )],
    );
    let (live, _) = f.open("collection/flood.ws.yaml").unwrap();
    until("archive", || {
        let sessions = realtime::archive(&f.root, "WS4").unwrap();
        (sessions[0].ended_at.is_some()).then(|| assert_eq!(sessions[0].received, 20_001))
    });
    let id = live.archived().unwrap();
    let texts: Vec<_> = realtime::archived_events(&f.root, id, 0, 30_000)
        .unwrap()
        .into_iter()
        .filter(realtime::is_message)
        .map(|event| event.text)
        .collect();
    assert_eq!(texts.len(), 20_000);
    assert!(
        texts
            .iter()
            .enumerate()
            .all(|(i, text)| *text == format!("{{\"seq\":{i}}}"))
    );
}

/// Une session archivée s'exporte et se rejoue à l'identique.
#[test]
fn an_archived_session_is_exported_and_replayed() {
    let f = fixture(
        "replay",
        &[(
            "collection/echo.ws.yaml",
            "format: 1\nid: WS5\nname: Echo\nurl: \"{{wsUrl}}/ws/echo\"\n",
        )],
    );
    let path = "collection/echo.ws.yaml";
    let (live, seen) = f.open(path).unwrap();
    live.session().wait_open(LIMIT, &|| false).unwrap();
    for text in ["un", "deux, \"trois\""] {
        live.send(&Draft::Message(uf_model::protocol::RealtimeMessage {
            name: None,
            kind: uf_model::protocol::MessageType::Text,
            encoding: None,
            content: Some(text.into()),
            src: None,
            destination: None,
            headers: Vec::new(),
            extra: Default::default(),
        }))
        .unwrap();
    }
    let received = |seen: &Seen| {
        events(seen)
            .into_iter()
            .filter(realtime::is_message)
            .map(|event| event.text)
            .collect::<Vec<_>>()
    };
    until("échos", || (received(&seen).len() == 2).then_some(()));
    live.session().close(1000, "");
    over(&live);
    let id = live.archived().unwrap();
    until("archive", || {
        realtime::archive(&f.root, "WS5").unwrap()[0]
            .ended_at
            .is_some()
            .then_some(())
    });
    let jsonl = realtime::export(&f.root, id, "jsonl").unwrap();
    assert!(jsonl.lines().count() >= 4);
    let csv = realtime::export(&f.root, id, "csv").unwrap();
    assert!(csv.contains("\"deux, \"\"trois\"\"\""), "{csv}");
    let har: serde_json::Value =
        serde_json::from_str(&realtime::export(&f.root, id, "har").unwrap()).unwrap();
    let entry = &har["log"]["entries"][0];
    assert_eq!(entry["response"]["status"], 101);
    assert_eq!(entry["_webSocketMessages"].as_array().unwrap().len(), 4);
    assert_eq!(entry["_webSocketMessages"][0]["data"], "un");

    let mut item = f.tree.read_request(path).unwrap();
    realtime::replay(&f.root, id, &mut item).unwrap();
    let (live, again) = f.open_item(path, &item).unwrap();
    until("rejeu", || (received(&again).len() == 2).then_some(()));
    assert_eq!(received(&again), received(&seen));
    live.session().close(1000, "");
}

/// Critère du plan 41 : une session capturée dans Chrome s'importe et se rejoue.
#[test]
fn a_session_captured_as_har_is_imported_and_replayed() {
    let f = fixture("har", &[]);
    let har = include_str!("../../uf-convert/tests/corpus/har/websocket.har")
        .replace("ws://localhost:4010", &f.server.url().replace("http", "ws"));
    let mut n = 0;
    let import = uf_convert::import(
        &uf_convert::Input::new("session.har", har.into_bytes()),
        &mut || {
            n += 1;
            format!("HAR{n}")
        },
    )
    .unwrap();
    let dir = f.root.join("importe");
    uf_core::import::materialize(&import, &dir).unwrap();
    let file = std::fs::read_dir(dir.join("collection"))
        .unwrap()
        .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
        .find(|name| name.ends_with(".ws.yaml"))
        .unwrap();
    std::fs::copy(
        dir.join("collection").join(&file),
        f.root.join("collection").join(&file),
    )
    .unwrap();
    f.tree.reconcile().unwrap();
    let (live, seen) = f.open(&format!("collection/{file}")).unwrap();
    let back = until("messages rejoués", || {
        let back: Vec<Event> = events(&seen)
            .into_iter()
            .filter(|e| e.direction == Direction::Received && matches!(&*e.kind, "text" | "binary"))
            .collect();
        (back.len() >= 2).then_some(back)
    });
    assert_eq!(back[0].text, "{\"hello\":1}");
    assert_eq!(back[1].bytes(), [0, 1, 2]);
    live.session().close(1000, "");
}

const TICKS: &str = "format: 1\nid: G1\nname: Ticks\nurl: '{{wsUrl}}/graphql{{query}}'\ntransport: ws\ngraphql:\n  query: 'subscription T($n: Int) { ticks(count: $n, interval: 0) { n } }'\n  variables: '{\"n\": {{count}}}'\n  connectionInit: { token: '{{room}}' }\nauth: { type: none }\n";

fn ticks(query: &str, count: &str) -> String {
    TICKS
        .replace("{{query}}", query)
        .replace("{{count}}", count)
}

fn received(live: &Live, name: &str) -> Vec<Event> {
    live.session()
        .events_after(0)
        .into_iter()
        .filter(|e| e.direction == Direction::Received && e.name.as_deref() == Some(name))
        .collect()
}

#[test]
fn graphql_subscriptions_over_both_websocket_protocols_and_sse() {
    let sse = "format: 1\nid: G4\nname: Flux\nurl: '{{baseUrl}}/graphql'\ntransport: sse\ngraphql:\n  query: 'subscription { ticks(count: 3, interval: 0) { n } }'\n";
    let boom = ticks("?token=salon", "1").replace("ticks(", "boom(");
    let f = fixture(
        "gql",
        &[
            ("collection/modern.gql.yaml", &ticks("?token=salon", "3")),
            (
                "collection/legacy.gql.yaml",
                &ticks("?token=salon&legacy=1", "3"),
            ),
            ("collection/refused.gql.yaml", &ticks("?token=autre", "3")),
            ("collection/boom.gql.yaml", &boom),
            ("collection/sse.gql.yaml", sse),
            ("collection/many.gql.yaml", &ticks("", "10000")),
        ],
    );
    let over = |live: &Live| {
        until("la fin", || live.session().state().is_over().then_some(()));
        live.session().state()
    };
    for (path, protocol, kind) in [
        ("modern", "graphql-transport-ws", "next"),
        ("legacy", "graphql-ws", "data"),
    ] {
        let (live, _) = f.open(&format!("collection/{path}.gql.yaml")).unwrap();
        assert_eq!(over(&live), SessionState::Closed);
        let handshake = live.session().handshake().unwrap();
        assert_eq!(handshake.protocol.as_deref(), Some(protocol));
        let values = received(&live, kind);
        assert_eq!(values.len(), 3, "{path}");
        assert!(values[2].text.contains("\"n\":3"), "{}", values[2].text);
        // Chaque résultat renvoie à l'opération qui l'a demandé.
        assert!(values.iter().all(|e| e.reply_to.is_some()));
        assert_eq!(received(&live, "complete").len(), 1);
    }

    let (live, _) = f.open("collection/refused.gql.yaml").unwrap();
    assert_eq!(over(&live), SessionState::Failed);
    assert_eq!(live.session().error().unwrap().code, "graphql-ws-refused");

    let (live, _) = f.open("collection/boom.gql.yaml").unwrap();
    assert_eq!(over(&live), SessionState::Closed);
    assert!(received(&live, "error")[0].text.contains("champ inconnu"));

    let (live, _) = f.open("collection/sse.gql.yaml").unwrap();
    assert_eq!(over(&live), SessionState::Closed);
    assert_eq!(received(&live, "next").len(), 3);

    let (live, seen) = f.open("collection/many.gql.yaml").unwrap();
    assert_eq!(over(&live), SessionState::Closed);
    let count = || -> usize {
        seen.lock()
            .unwrap()
            .iter()
            .map(|update| match update {
                LiveUpdate::Events { events } => events
                    .iter()
                    .filter(|e| e.name.as_deref() == Some("next"))
                    .count(),
                _ => 0,
            })
            .sum()
    };
    until("les 10 000 messages", || (count() == 10_000).then_some(()));
}
