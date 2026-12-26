//! Snapshots : capture, chemins ignorés stables entre deux exécutions, tolérances (plan 27).

use std::time::Duration;

use uf_core::exec::{ExecEvent, Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_core::snapshot;
use uf_model::node::Node;
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_model::snapshot::{Snapshot, SnapshotResponse, Tolerance};
use uf_store::storage::MemStorage;
use uf_store::storage::Storage;

fn get(url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url: url.into(),
        headers: Vec::new(),
        body: RequestBody::None,
        settings: RequestDefaults::from_node(Node::Map(Default::default()), "").unwrap(),
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
        graphql: None,
        decode: None,
        inspect: None,
        llm: None,
        reception: uf_core::exec::Reception::default(),
    }
}

fn run(engine: &HttpEngine, request: ResolvedRequest) -> (uf_core::exec::ResponseMeta, Vec<u8>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            ExecEvent::Done { meta } => {
                let body = engine.store().read(id, 0, u64::MAX).unwrap().unwrap();
                return (meta, body);
            }
            ExecEvent::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
}

#[test]
fn ignored_paths_are_stable_across_two_backend_runs() {
    let server = uf_testkit::TestServer::start().unwrap();
    let engine = HttpEngine::start();
    let url = format!("{}/volatile", server.url());
    let (first_meta, first_body) = run(&engine, get(&url));
    let mut golden = snapshot::capture("Volatile", &first_meta, &first_body);
    golden.ignore = vec!["$.timestamp".into(), "$..id".into()];
    let (second_meta, second_body) = run(&engine, get(&url));
    let actual = snapshot::response(&second_meta, &second_body);
    let differences = snapshot::compare(&golden, &actual);
    assert!(differences.is_empty(), "{differences:?}");

    // Sans les chemins ignorés, l'identifiant ou l'horodatage diffère bien.
    golden.ignore.clear();
    let differences = snapshot::compare(&golden, &actual);
    assert!(!differences.is_empty());
}

#[test]
fn numeric_tolerances_accept_small_drifts_and_reject_big_ones() {
    let golden = snapshot::actual(200, vec![], r#"{"price":100,"id":"first"}"#);
    let mut snapshot = Snapshot {
        format: 1,
        id: "S1".into(),
        name: "Price".into(),
        response: golden,
        ignore: vec!["$.id".into()],
        tolerance: vec![Tolerance {
            path: "$.price".into(),
            abs: Some(0.5),
            rel: None,
            extra: Default::default(),
        }],
        extra: Default::default(),
    };
    let near = snapshot::actual(200, vec![], r#"{"price":100.4,"id":"second"}"#);
    assert!(snapshot::compare(&snapshot, &near).is_empty());
    let far = snapshot::actual(200, vec![], r#"{"price":102,"id":"second"}"#);
    assert!(!snapshot::compare(&snapshot, &far).is_empty());
    snapshot.tolerance[0] = Tolerance {
        path: "$.price".into(),
        abs: None,
        rel: Some(0.01),
        extra: Default::default(),
    };
    assert!(snapshot::compare(&snapshot, &near).is_empty());
    assert!(!snapshot::compare(&snapshot, &far).is_empty());
}

#[test]
fn snapshots_are_saved_as_a_committable_canonical_file() {
    let storage = MemStorage::default();
    let mut snap = snapshot::actual(
        200,
        vec![("Content-Type", "application/json")],
        r#"{"id":1}"#,
    );
    snap.status = 201;
    let snapshot = Snapshot {
        format: 1,
        id: "S1".into(),
        name: "Créé".into(),
        response: snap,
        ignore: vec!["$..id".into()],
        tolerance: Vec::new(),
        extra: Default::default(),
    };
    let path = snapshot::save(&storage, "collection/users/create.req.yaml", &snapshot).unwrap();
    assert_eq!(path, "collection/users/create.snapshots/cree.yaml");
    let text = String::from_utf8(storage.read(&path).unwrap()).unwrap();
    assert!(
        text.starts_with("format: 1\nid: S1\nname: Créé\nresponse:\n"),
        "{text}"
    );
    assert!(text.contains("ignore:\n  - $..id"), "{text}");
    let read = snapshot::load(&storage, &path).unwrap();
    assert_eq!(read, snapshot);
    let node = uf_store::yaml::parse(&text).unwrap().root;
    assert_eq!(Snapshot::from_node(node, "snapshot").unwrap(), read);
}

#[test]
fn response_capture_does_not_keep_dates_or_session_cookies() {
    let meta = uf_core::exec::ResponseMeta {
        status: 200,
        reason: "OK".into(),
        version: "HTTP/1.1".into(),
        headers: vec![
            Header::new("Date", "Mon, 21 Dec 2026 10:00:00 GMT"),
            Header::new("Set-Cookie", "session=secret; Path=/"),
            Header::new("X-Stable", "yes"),
        ],
        size: 2.0,
        timings: Default::default(),
        remote_ip: None,
        url: "http://example.test".into(),
        redirects: 0,
        on_disk: false,
        compressed_size: None,
        set_cookies: Vec::new(),
        tls_unverified: false,
        llm: None,
        ..uf_core::exec::ResponseMeta::default()
    };
    let response: SnapshotResponse = snapshot::response(&meta, b"{}");
    assert_eq!(response.headers.len(), 1);
    assert_eq!(response.headers[0].name, "X-Stable");
}

#[test]
fn snapshot_evaluation_reports_a_passing_and_a_failing_test() {
    let storage = MemStorage::default();
    let golden = snapshot::actual(200, vec![], r#"{"id":1,"name":"Widget"}"#);
    let snap = Snapshot {
        format: 1,
        id: "S1".into(),
        name: "Produit".into(),
        response: golden,
        ignore: vec!["$.id".into()],
        tolerance: Vec::new(),
        extra: Default::default(),
    };
    snapshot::save(&storage, "collection/product.req.yaml", &snap).unwrap();
    let same = snapshot::actual(200, vec![], r#"{"id":99,"name":"Widget"}"#);
    let tests = snapshot::evaluate(&storage, "collection/product.req.yaml", &same).unwrap();
    assert_eq!(tests.len(), 1);
    assert!(tests[0].passed, "{tests:?}");
    let changed = snapshot::actual(200, vec![], r#"{"id":99,"name":"Other"}"#);
    let tests = snapshot::evaluate(&storage, "collection/product.req.yaml", &changed).unwrap();
    assert!(!tests[0].passed);
    assert!(tests[0].error.as_deref().unwrap().contains("name"));
}
