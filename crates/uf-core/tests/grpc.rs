//! gRPC dans une collection (plan 47) : `.proto` du dossier `protos/`, variables,
//! scripts, automatisations et description pour l'interface.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use uf_core::automation::{AutomationReport, Control, Launch, StepState, execute};
use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::exec::realtime::{Event, RealtimeEngine};
use uf_core::grpc::{self, Reflected};
use uf_core::history::HistoryPolicy;
use uf_core::realtime::{self, LiveUpdate, Realtime};
use uf_core::realtime_run::{Until, play};
use uf_core::runner::{Pipeline, SendContext};
use uf_core::script::ScriptPool;
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_model::protocol::GrpcRequest;
use uf_store::file::Item;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

const GET: &str = r#"format: 1
id: G1
name: GetOrder
url: "{{grpcUrl}}"
proto: protos/orders.proto
service: orders.v1.OrderService
method: GetOrder
message: '{ "id": "{{orderId}}" }'
scripts:
  onMessage: |
    pm.test("reçue", () => pm.expect(uf.grpc.message.id).to.eql(pm.variables.get("orderId")));
  onEvent:
    status: |
      pm.test("statut " + uf.grpc.status().name, () => {});
"#;

struct Fixture {
    root: PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: MemSecretStore,
    collections: Collections,
    collection_id: String,
    pool: ScriptPool,
    realtime: Realtime,
    _server: TestServer,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(name: &str) -> Fixture {
    let server = TestServer::start_grpc().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-grpc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: &[u8]| storage.write(path, text).unwrap();
    write("ufetch.yaml", b"format: 1\nid: C1\nname: Shop\n");
    write(".gitignore", b".ufetch/\n");
    let folder = format!(
        "format: 1\nid: ROOT\nheaders:\n  - {{ name: x-tenant, value: acme }}\nvariables:\n  - {{ name: grpcUrl, value: \"{}\" }}\n  - {{ name: orderId, value: a1 }}\n",
        server.grpc_url().unwrap()
    );
    write("collection/_folder.yaml", folder.as_bytes());
    write("collection/get.grpc.yaml", GET.as_bytes());
    let protos = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/server/protos");
    for file in ["orders.proto", "common/money.proto"] {
        write(
            &format!("protos/{file}"),
            &std::fs::read(protos.join(file)).unwrap(),
        );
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
        _server: server,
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

    fn item(&self, change: impl FnOnce(&mut GrpcRequest)) -> Item {
        let Item::Grpc(mut request) = self.tree.read_request("collection/get.grpc.yaml").unwrap()
        else {
            panic!("requête gRPC attendue")
        };
        change(&mut request);
        Item::Grpc(request)
    }

    fn automate(&self, steps: &str) -> AutomationReport {
        let path = "automations/auto.auto.yaml";
        FsStorage::new(&self.root)
            .write(
                path,
                format!("format: 1\nid: A1\nname: Auto\nsteps:\n{steps}").as_bytes(),
            )
            .unwrap();
        self.tree.reconcile().unwrap();
        let automation = self.tree.read_automation(path).unwrap();
        execute(
            &self.pipeline(),
            &automation,
            Launch::default(),
            None,
            &Arc::new(Control::new()),
            &mut |_| {},
        )
        .unwrap()
        .0
    }
}

#[test]
fn a_call_uses_the_collection_and_its_scripts() {
    let f = fixture("call");
    let mut tests = Vec::new();
    let played = play(
        &f.pipeline(),
        "collection/get.grpc.yaml",
        &f.item(|_| {}),
        &SendContext::default(),
        HistoryPolicy::default(),
        &Until::default(),
        &|| false,
        &mut |report| tests.extend(report.tests),
    )
    .unwrap();
    assert_eq!(played.error, None);
    assert_eq!(played.exchange.meta.status, 200);
    let body: Value = serde_json::from_slice(&played.exchange.body).unwrap();
    assert_eq!(body["id"], "a1");
    let names: Vec<_> = tests.iter().map(|t| (&*t.name, t.passed)).collect();
    assert_eq!(names, [("reçue", true), ("statut OK", true)]);
    // Archivée comme les autres sessions, donc rejouable.
    let archived = realtime::archive(f.tree.root(), "G1").unwrap();
    assert_eq!(archived[0].protocol, "grpc");
    let mut item = f.item(|r| r.message = None);
    realtime::replay(f.tree.root(), archived[0].id, &mut item).unwrap();
    let Item::Grpc(again) = item else {
        unreachable!()
    };
    assert_eq!(again.message.as_deref(), Some(r#"{ "id": "a1" }"#));
}

#[test]
fn automation_steps_cover_the_four_modes() {
    let f = fixture("auto");
    let inline =
        r#"url: "{{grpcUrl}}", proto: protos/orders.proto, service: orders.v1.OrderService"#;
    let report = f.automate(&format!(
        r#"  - id: get
    request: G1
    extract: {{ units: {{ from: body, path: $.total.units }} }}
    expect: {{ status: [200], headers: {{ grpc-status: "0" }} }}
  - id: missing
    grpc: {{ {inline}, method: GetOrder, message: '{{ "id": "missing" }}' }}
    expect: {{ status: [404] }}
    extract: {{ reason: {{ from: body, path: "$.details[0].reason" }} }}
  - id: watch
    grpc: {{ {inline}, method: WatchOrders, message: '{{ "count": 3 }}' }}
    expect: {{ status: [200] }}
    extract: {{ third: {{ from: body, path: "$[2].sequence" }} }}
  - id: record
    grpc: {{ {inline}, method: RecordLines, messages: ['{{ "quantity": 2 }}', '{{ "quantity": 40 }}'] }}
    extract: {{ sum: {{ from: body, path: $.quantity }} }}
  - id: chat
    grpc: {{ {inline}, method: Chat }}
    actions:
      - send: {{ content: '{{ "text": "prix {{{{steps.get.units}}}}" }}' }}
      - expect: {{ path: $.text, equals: prix 1201 }}
      - end: true
      - expect: {{ event: status, path: $.name, equals: OK }}
"#
    ));
    for step in &report.steps {
        assert_eq!(
            step.state,
            StepState::Passed,
            "{} : {:?} {:?}",
            step.step,
            step.error,
            step.tests
        );
    }
    let found: Vec<String> = report
        .steps
        .iter()
        .flat_map(|step| &step.extracts)
        .map(|extract| format!("{}={}", extract.name, extract.value))
        .collect();
    assert_eq!(
        found,
        ["units=1201", "reason=ORDER_UNKNOWN", "third=3", "sum=42"]
    );
}

#[test]
fn a_failure_to_call_fails_the_step() {
    let f = fixture("fail");
    let report = f.automate(
        r#"  - id: bad
    grpc: { url: "{{grpcUrl}}", proto: protos/absent.proto, service: a.B, method: C }
"#,
    );
    assert_eq!(report.steps[0].state, StepState::Failed);
    assert_eq!(
        report.steps[0].error.as_ref().unwrap().code,
        "grpc-proto-missing"
    );
}

#[test]
fn an_interactive_call_sends_drafts_and_ends() {
    let f = fixture("draft");
    let item = f.item(|r| {
        r.method = "RecordLines".into();
        r.message = None;
        r.scripts = None;
    });
    let seen: Arc<Mutex<Vec<Event>>> = Arc::default();
    let sink = seen.clone();
    let live = realtime::open(
        &f.pipeline(),
        "collection/get.grpc.yaml",
        &item,
        &SendContext::default(),
        HistoryPolicy::default(),
        Arc::new(move |update| {
            if let LiveUpdate::Events { events } = update {
                sink.lock().unwrap().extend(events);
            }
        }),
    )
    .unwrap();
    live.session()
        .wait_open(Duration::from_secs(20), &|| false)
        .unwrap();
    let draft = |value: Value| realtime::Draft::from_json(&value).unwrap();
    live.send(&draft(
        json!({ "kind": "message", "value": { "content": "{\"quantity\": 6}" } }),
    ))
    .unwrap();
    live.send(&draft(json!({ "kind": "end" }))).unwrap();
    let start = Instant::now();
    while !live.session().state().is_over() {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    live.finish();
    let events = live.session().events_after(0);
    assert!(events.iter().any(|e| e.text.contains("\"quantity\": 6")));
    assert!(events.iter().any(|e| e.kind == "status"));
}

#[test]
fn describes_a_proto_or_a_server_and_keeps_a_copy() {
    let f = fixture("describe");
    let reflected = Reflected::default();
    let grpc = |item: Item| match item {
        Item::Grpc(request) => request,
        _ => unreachable!(),
    };
    let by_file = grpc(f.item(|_| {}));
    let storage = f.tree.storage();
    let services = grpc::describe(storage, &by_file, &reflected)
        .unwrap()
        .unwrap();
    assert_eq!(services[0].methods.len(), 5);
    let message = grpc::message(storage, &by_file, &reflected)
        .unwrap()
        .unwrap();
    assert_eq!(message.sample, "{\n  \"id\": \"\"\n}");

    let mut remote = grpc(f.item(|r| r.proto = None));
    // Sans demande explicite, rien ne part vers le serveur.
    assert_eq!(grpc::describe(storage, &remote, &reflected).unwrap(), None);
    assert_eq!(
        grpc::save_schema(storage, &remote, &reflected)
            .unwrap_err()
            .code,
        "grpc-reflection-none"
    );
    grpc::reflect(
        &f.pipeline(),
        "collection/get.grpc.yaml",
        &remote,
        &SendContext::default(),
        &reflected,
    )
    .unwrap();
    assert_eq!(
        grpc::describe(storage, &remote, &reflected)
            .unwrap()
            .unwrap()[0]
            .name,
        "orders.v1.OrderService"
    );
    let path = grpc::save_schema(storage, &remote, &reflected).unwrap();
    assert_eq!(path, "protos/orders.v1.OrderService.protoset");
    remote.proto = Some(path);
    let copy = grpc::describe(storage, &remote, &Reflected::default());
    assert_eq!(copy.unwrap().unwrap()[0].methods.len(), 5);
}
