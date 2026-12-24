//! Client MQTT ouvert depuis un fichier : variables, étapes, scripts et rejeu.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use uf_core::automation::{Control, Launch, StepState, execute};
use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::exec::realtime::{Direction, Event, RealtimeEngine};
use uf_core::history::HistoryPolicy;
use uf_core::realtime::{self, Draft, Live, LiveUpdate, Realtime};
use uf_core::runner::{Pipeline, SendContext};
use uf_core::script::ScriptPool;
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_store::file::Item;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

const LIMIT: Duration = Duration::from_secs(20);
const PATH: &str = "collection/capteurs.mqtt.yaml";
const CLIENT: &str = r#"format: 1
id: MQ1
name: Capteurs
broker: "{{broker}}"
username: mqtt
password: "{{pass}}"
subscriptions:
  - topic: "{{room}}/#"
    qos: 1
publishes:
  - name: allumer
    topic: "{{room}}/cmd"
    qos: 1
    payload: '{ "on": true }'
    properties:
      contentType: application/json
onOpen:
  - message: allumer
scripts:
  onEvent:
    "+/cmd": |
      pm.test("vu", () => pm.expect(uf.rt.message.json().on).to.be.true);
      await uf.rt.publish("{{room}}/ack", { ok: 1 }, { qos: 1 });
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
    _server: TestServer,
}

type Reports = Arc<Mutex<Vec<uf_core::scripts::ScriptReport>>>;

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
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
}

fn fixture(name: &str) -> Fixture {
    let server = TestServer::start_mqtt().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-mqtt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: &str| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    let broker = server.mqtt_url("mqtt").unwrap();
    write(
        "collection/_folder.yaml",
        &format!(
            "format: 1\nid: ROOT\nvariables:\n  - name: broker\n    value: {broker}\n  - name: room\n    value: salon\n  - name: pass\n    value: mqtt\n"
        ),
    );
    write(PATH, CLIENT);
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
        _server: server,
    }
}

fn open(f: &Fixture, item: &Item) -> (Arc<Live>, Reports) {
    let reports = Reports::default();
    let sink = reports.clone();
    let live = realtime::open(
        &f.pipeline(),
        PATH,
        item,
        &SendContext::default(),
        HistoryPolicy::default(),
        Arc::new(move |update| {
            if let LiveUpdate::Script { report } = update {
                sink.lock().unwrap().push(report);
            }
        }),
    )
    .unwrap();
    live.session().wait_open(LIMIT, &|| false).unwrap();
    (live, reports)
}

fn received(live: &Live, topic: &str) -> Event {
    live.session()
        .wait_for(0, LIMIT, &|| false, |e| {
            e.direction == Direction::Received && e.name.as_deref() == Some(topic)
        })
        .unwrap_or_else(|e| panic!("{topic} : {e} {:?}", live.session().events_after(0)))
}

#[test]
fn file_scripts_drafts_and_replay() {
    let f = fixture("live");
    let item = f.tree.read_request(PATH).unwrap();
    let (live, reports) = open(&f, &item);
    let command = received(&live, "salon/cmd");
    assert!(command.detail.unwrap().contains("application/json"));
    assert_eq!(received(&live, "salon/ack").text, r#"{"ok":1}"#);
    let draft = serde_json::json!({
        "kind": "publish", "value": { "topic": "{{room}}/libre", "payload": "{{room}}" }
    });
    live.send(&Draft::from_json(&draft).unwrap()).unwrap();
    assert_eq!(received(&live, "salon/libre").text, "salon");
    live.finish();
    let reports = reports.lock().unwrap();
    assert!(reports.iter().all(|r| r.errors.is_empty()), "{reports:?}");
    assert!(reports[0].tests[0].passed, "{reports:?}");

    // Le rejeu publie les mêmes messages, dans le même ordre.
    let archived = realtime::archive(&f.root, "MQ1").unwrap();
    assert_eq!(archived[0].protocol, "mqtt");
    let mut again = item.clone();
    realtime::replay(&f.root, archived[0].id, &mut again).unwrap();
    let Item::Mqtt(request) = &mut again else {
        unreachable!()
    };
    assert_eq!(request.on_open.len(), 3);
    request.scripts = None;
    let (live, _) = open(&f, &again);
    let first = received(&live, "salon/cmd");
    assert!(first.detail.unwrap().contains("application/json"));
    assert_eq!(received(&live, "salon/libre").text, "salon");
    live.finish();
}

#[test]
fn automation_publishes_and_expects_topics() {
    let f = fixture("auto");
    let path = "automations/auto.auto.yaml";
    let inline = r#"broker: "{{broker}}", subscriptions: [{ topic: "maison/#", qos: 2 }]"#;
    let text = format!(
        r#"format: 1
id: A1
name: Auto
steps:
  - id: capteur
    mqtt: {{ {inline} }}
    actions:
      - publish: {{ topic: maison/cave/temp, qos: 2, payload: '{{ "t": 12 }}' }}
      - expect: {{ event: maison/+/temp, path: $.t, equals: 12 }}
  - id: muet
    mqtt: {{ {inline} }}
    actions:
      - publish: {{ topic: maison/cave/temp, payload: a }}
      - expect: {{ event: maison/+/porte, timeoutMs: 300 }}
"#
    );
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
    assert_eq!(
        states,
        [StepState::Passed, StepState::Failed],
        "{:?}",
        report.steps
    );
}
