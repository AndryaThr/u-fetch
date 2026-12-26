//! Appels gRPC contre le service du backend de test : quatre modes, par `.proto`
//! et par server reflection.

use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde_json::Value;
use uf_exec::realtime::{
    Backoff, Direction, Event, GrpcConnection, Options, OutMessage, RealtimeEngine, Session,
    SessionState,
};
use uf_exec::{Header, RequestBody, ResolvedRequest};
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_proto::Schema;
use uf_testkit::{TestServer, ca_cert};

const LIMIT: Duration = Duration::from_secs(10);
const SERVICE: &str = "orders.v1.OrderService";

fn server() -> Arc<TestServer> {
    static SERVER: Mutex<Weak<TestServer>> = Mutex::new(Weak::new());
    let mut slot = SERVER.lock().unwrap();
    if let Some(server) = slot.upgrade() {
        return server;
    }
    let server =
        TestServer::start_with_env(&[("GRPC_PORT", "0"), ("GRPCS_PORT", "0"), ("PROXY_PORT", "0")]);
    let server = Arc::new(server.expect("serveur de test"));
    *slot = Arc::downgrade(&server);
    server
}

fn engine() -> &'static RealtimeEngine {
    static ENGINE: OnceLock<RealtimeEngine> = OnceLock::new();
    ENGINE.get_or_init(RealtimeEngine::start)
}

fn schema() -> Arc<Schema> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/server/protos");
    let read = |path: &str| std::fs::read(root.join(path)).ok();
    Arc::new(Schema::compile("orders.proto", &read).unwrap())
}

fn call(url: &str, method: &str, message: &str) -> GrpcConnection {
    let mut settings = RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap();
    settings.proxy = Some("none".into());
    GrpcConnection {
        request: ResolvedRequest {
            method: "POST".into(),
            url: format!("{}/{SERVICE}/{method}", url.replacen("grpc", "http", 1)),
            headers: Vec::new(),
            body: RequestBody::None,
            settings,
            ca_files: vec![ca_cert()],
            digest: None,
            client_cert: None,
            proxy: None,
            graphql: None,
            decode: None,
            inspect: None,
            llm: None,
            reception: uf_exec::Reception::default(),
        },
        schema: Some(schema()),
        service: SERVICE.into(),
        method: method.into(),
        message: message.into(),
        messages: Vec::new(),
        deadline: None,
        max_message: 16 * 1024 * 1024,
    }
}

fn open(connection: GrpcConnection) -> Arc<Session> {
    let options = Options {
        reconnect: Backoff {
            enabled: false,
            ..Backoff::default()
        },
        ..Options::default()
    };
    engine().open_grpc(connection, options, |_, _| {})
}

fn ended(session: &Session) -> SessionState {
    let start = std::time::Instant::now();
    while !session.state().is_over() {
        assert!(start.elapsed() < LIMIT, "{:?}", session.events_after(0));
        std::thread::sleep(Duration::from_millis(5));
    }
    session.state()
}

fn received(session: &Session) -> Vec<Value> {
    session
        .events_after(0)
        .iter()
        .filter(|e| e.direction == Direction::Received && e.kind == "text")
        .map(|e| serde_json::from_str(&e.text).unwrap())
        .collect()
}

fn status(session: &Session) -> Value {
    let events = session.events_after(0);
    let last: &Event = events
        .iter()
        .find(|event| event.kind == "status")
        .unwrap_or_else(|| panic!("pas de statut : {events:?} {:?}", session.error()));
    serde_json::from_str(&last.text).unwrap()
}

#[test]
fn unary_by_proto_and_by_reflection() {
    let server = server();
    // v1 en clair ; v1alpha seulement, en TLS.
    for url in [server.grpc_url().unwrap(), server.grpcs_url().unwrap()] {
        for reflected in [false, true] {
            let mut connection = call(url, "GetOrder", r#"{ "id": "a1" }"#);
            if reflected {
                connection.schema = None;
            }
            let session = open(connection);
            assert_eq!(ended(&session), SessionState::Closed, "{url} {reflected}");
            let reply = &received(&session)[0];
            assert_eq!(reply["id"], "a1");
            assert_eq!(reply["state"], "ORDER_STATE_PAID");
            assert_eq!(reply["createdAt"], "2026-01-01T00:00:00Z");
            assert_eq!(status(&session)["name"], "OK");
            let handshake = session.handshake().unwrap();
            assert_eq!(handshake.status, 200);
            assert_eq!(handshake.protocol.as_deref(), Some("unary"));
        }
    }
}

#[test]
fn streams_in_both_directions() {
    let server = server();
    let url = server.grpc_url().unwrap();
    for schema in [Some(schema()), None] {
        let mut watch = call(url, "WatchOrders", r#"{ "count": 3 }"#);
        watch.schema.clone_from(&schema);
        let session = open(watch);
        ended(&session);
        let sequence: Vec<Value> = received(&session)
            .into_iter()
            .map(|order| order["sequence"].clone())
            .collect();
        assert_eq!(sequence, ["1", "2", "3"]);

        // Messages enregistrés : envoyés, puis terminés.
        let mut record = call(url, "RecordLines", "");
        record.schema.clone_from(&schema);
        record.messages = vec![r#"{"quantity":2}"#.into(), r#"{"quantity":5}"#.into()];
        let session = open(record);
        ended(&session);
        assert_eq!(received(&session)[0]["quantity"], 7);

        // Sans message : l'appel reste ouvert.
        let mut chat = call(url, "Chat", "");
        chat.schema = schema;
        let session = open(chat);
        session.wait_open(LIMIT, &|| false).unwrap();
        for word in ["un", "deux"] {
            let seq = session
                .send(OutMessage::Text(format!(r#"{{"text":"{word}"}}"#)))
                .unwrap();
            let reply = session
                .wait_for(seq, LIMIT, &|| false, |e| {
                    e.direction == Direction::Received && e.kind == "text"
                })
                .unwrap();
            assert!(reply.text.contains(word));
        }
        assert_eq!(
            session.send(OutMessage::Text("{".into())).unwrap_err().code,
            "grpc-message-invalid"
        );
        session.send(OutMessage::End).unwrap();
        assert_eq!(ended(&session), SessionState::Closed);
        assert_eq!(status(&session)["code"], 0);
    }
}

#[test]
fn an_error_status_comes_with_its_details() {
    let server = server();
    let session = open(call(
        server.grpc_url().unwrap(),
        "GetOrder",
        r#"{ "id": "missing" }"#,
    ));
    assert_eq!(ended(&session), SessionState::Closed);
    let status = status(&session);
    assert_eq!(status["name"], "NOT_FOUND");
    assert_eq!(status["message"], "commande inconnue : é");
    assert_eq!(status["details"][0]["reason"], "ORDER_UNKNOWN");
    assert_eq!(status["details"][0]["metadata"]["id"], "missing");
    assert_eq!(status["details"][1]["fieldViolations"][0]["field"], "id");
    let handshake = session.handshake().unwrap();
    assert_eq!((handshake.status, &*handshake.reason), (404, "NOT_FOUND"));
}

#[test]
fn metadata_trailers_deadline_and_limits() {
    let server = server();
    let url = server.grpc_url().unwrap();
    let mut inspect = call(url, "Inspect", r#"{ "padding": 3000000 }"#);
    inspect.request.headers = vec![
        Header::new("X-Tenant", "acme"),
        Header::new("x-key-bin", "AQI="),
        Header::new("Content-Type", "text/plain"),
    ];
    let session = open(inspect);
    ended(&session);
    let reply = &received(&session)[0];
    assert_eq!(reply["metadata"]["x-tenant"], "acme");
    assert_eq!(reply["metadata"]["x-key-bin"], "AQI=");
    assert_eq!(reply["padding"].as_str().unwrap().len(), 3_000_000);
    let headers = session.handshake().unwrap().headers;
    let value = |name: &str| headers.iter().find(|h| h.name == name).map(|h| &*h.value);
    assert_eq!(value("x-served-by"), Some("u-fetch"));
    assert_eq!(value("x-cost"), Some("3"));

    let mut slow = call(url, "Inspect", r#"{ "delayMs": 5000 }"#);
    slow.deadline = Some(Duration::from_millis(80));
    let session = open(slow);
    ended(&session);
    assert_eq!(status(&session)["name"], "DEADLINE_EXCEEDED");

    let mut small = call(url, "Inspect", r#"{ "padding": 5000 }"#);
    small.max_message = 1000;
    let session = open(small);
    ended(&session);
    assert_eq!(status(&session)["name"], "RESOURCE_EXHAUSTED");
}

#[test]
fn failures_before_the_call_are_errors() {
    let server = server();
    let url = server.grpc_url().unwrap();
    let code = |connection| {
        let session = open(connection);
        assert_eq!(ended(&session), SessionState::Failed);
        session.error().unwrap().code
    };
    assert_eq!(code(call(url, "GetOrder", "{")), "grpc-message-invalid");
    assert_eq!(code(call(url, "Nope", "")), "grpc-method-unknown");
    assert_eq!(
        code(call(&server.url().replace("http", "grpc"), "GetOrder", "")),
        "realtime-protocol"
    );
    let mut bad = call(url, "GetOrder", "");
    bad.request.headers = vec![Header::new("x y", "1")];
    assert_eq!(code(bad), "grpc-metadata-invalid");
    // Un service inconnu est un statut, pas un échec.
    let mut other = call(url, "GetOrder", "");
    other.schema = None;
    other.service = "no.Such".into();
    assert_eq!(code(other), "grpc-reflection-failed");
}

#[test]
fn closing_ends_the_stream_or_cancels_it() {
    let server = server();
    let url = server.grpc_url().unwrap();
    // Streaming client ouvert : la fermeture termine l'envoi, le résumé arrive.
    let session = open(call(url, "RecordLines", ""));
    session.wait_open(LIMIT, &|| false).unwrap();
    session
        .send(OutMessage::Text(r#"{"quantity":4}"#.into()))
        .unwrap();
    session.close(1000, "");
    ended(&session);
    assert_eq!(received(&session)[0]["quantity"], 4);
    // Flux du serveur : annulé aussitôt.
    let session = open(call(
        url,
        "WatchOrders",
        r#"{ "count": 1000, "delayMs": 20 }"#,
    ));
    session
        .wait_for(0, LIMIT, &|| false, |e| e.direction == Direction::Received)
        .unwrap();
    session.close(1000, "");
    ended(&session);
    assert_eq!(status(&session)["name"], "CANCELLED");
}

#[test]
fn large_echo_does_not_deadlock() {
    let server = server();
    let mut chat = call(server.grpc_url().unwrap(), "Chat", "");
    let text = "y".repeat(200_000);
    chat.messages = vec![format!(r#"{{"text":"{text}"}}"#); 40];
    let session = open(chat);
    ended(&session);
    assert_eq!(received(&session).len(), 40);
}

#[test]
fn reflection_describes_the_server_and_goes_through_a_proxy() {
    let server = server();
    let mut request = call(server.grpcs_url().unwrap(), "GetOrder", "").request;
    request.settings.proxy = Some(
        server
            .proxy_url()
            .unwrap()
            .replace("http://", "http://proxy:proxy@"),
    );
    let schema = engine().reflect(&request).unwrap();
    let names: Vec<String> = schema.services().into_iter().map(|s| s.name).collect();
    assert_eq!(names, [SERVICE]);
    let copy = Schema::decode(&schema.encode()).unwrap();
    assert!(copy.method(SERVICE, "Chat").is_ok());
}
