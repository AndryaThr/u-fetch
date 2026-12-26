//! Sessions temps réel contre le backend de test local.

use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use std::time::Duration;

use serde_json::{Value, json};
use uf_exec::realtime::{
    Backoff, Direction, Event, Options, OutMessage, PublishProperties, RealtimeEngine, Session,
    SessionState, SioConnection, SseConnection, StompConnection, StompSubscribe, Transport, Update,
    WsConnection,
};
use uf_exec::{Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_model::CoreError;
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_testkit::{TestServer, ca_cert};

const LIMIT: Duration = Duration::from_secs(10);

fn server() -> Arc<TestServer> {
    static SERVER: Mutex<Weak<TestServer>> = Mutex::new(Weak::new());
    let mut slot = SERVER.lock().unwrap();
    if let Some(server) = slot.upgrade() {
        return server;
    }
    let server = Arc::new(TestServer::start_tls_suite().expect("serveur de test"));
    *slot = Arc::downgrade(&server);
    server
}

fn engine() -> &'static RealtimeEngine {
    static ENGINE: OnceLock<RealtimeEngine> = OnceLock::new();
    ENGINE.get_or_init(RealtimeEngine::start)
}

fn http() -> Arc<HttpEngine> {
    static ENGINE: OnceLock<Arc<HttpEngine>> = OnceLock::new();
    ENGINE.get_or_init(|| Arc::new(HttpEngine::start())).clone()
}

fn request(url: String) -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url,
        headers: Vec::new(),
        body: RequestBody::None,
        settings: RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap(),
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
        graphql: None,
        decode: None,
        inspect: None,
        llm: None,
        reception: uf_exec::Reception::default(),
    }
}

fn ws(url: String) -> WsConnection {
    WsConnection {
        request: request(url),
        subprotocols: Vec::new(),
        compression: true,
        ping: None,
        max_message: 16 * 1024 * 1024,
    }
}

fn options(attempts: u32) -> Options {
    Options {
        reconnect: Backoff {
            enabled: attempts > 0,
            max_attempts: attempts,
            first: Duration::from_millis(20),
            factor: 1.0,
        },
        ..Options::default()
    }
}

fn open(connection: WsConnection) -> Arc<Session> {
    engine().open_ws(connection, options(0), |_, _| {})
}

fn next(session: &Session, after: u32, kind: &str) -> Event {
    session
        .wait_for(after, LIMIT, &|| false, |event| {
            event.direction != Direction::Sent && event.kind == kind
        })
        .unwrap_or_else(|e| panic!("{kind} : {e}, {:?}", session.events_after(0)))
}

fn ended(session: &Session) -> SessionState {
    let start = std::time::Instant::now();
    while !session.state().is_over() {
        assert!(start.elapsed() < LIMIT, "{:?}", session.events_after(0));
        std::thread::sleep(Duration::from_millis(5));
    }
    session.state()
}

fn received(session: &Session) -> Vec<String> {
    session
        .events_after(0)
        .into_iter()
        .filter(|e| e.direction == Direction::Received && ["text", "event"].contains(&&*e.kind))
        .map(|e| e.text)
        .collect()
}

#[test]
fn echo_with_handshake_compression_and_ping() {
    let s = server();
    let mut connection = ws(format!("{}/ws/echo?room=a", s.url()));
    connection.subprotocols = vec!["chat.v2".into(), "chat.v1".into()];
    connection
        .request
        .headers
        .push(Header::new("X-Test", "valeur"));
    let session = open(connection);
    session.wait_open(LIMIT, &|| false).unwrap();
    let handshake = session.handshake().unwrap();
    assert_eq!(handshake.status, 101);
    assert_eq!(handshake.protocol.as_deref(), Some("chat.v2"));
    assert!(handshake.compressed);
    assert!(handshake.timings.total > 0.0);
    // Trois messages de suite : le contexte de compression est partagé.
    for _ in 0..3 {
        let text = "é🎉 répétition ".repeat(500);
        let seq = session.send(OutMessage::Text(text.clone())).unwrap();
        let echo = next(&session, seq, "text");
        assert_eq!(echo.text, text);
        assert!(echo.wire_size.unwrap() < echo.size);
    }
    let bytes: Vec<u8> = (0..70_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let seq = session.send(OutMessage::Binary(bytes.clone())).unwrap();
    assert_eq!(next(&session, seq, "binary").bytes(), bytes);
    let seq = session.send(OutMessage::Text("headers".into())).unwrap();
    assert!(next(&session, seq, "text").text.contains("valeur"));
    let seq = session.send(OutMessage::Ping).unwrap();
    let pong = next(&session, seq, "pong");
    assert_eq!(pong.reply_to, Some(seq));
    assert!(pong.latency_ms.unwrap() > 0.0);
    let emit = OutMessage::Subscribe {
        topic: "x".into(),
        qos: 0,
    };
    assert_eq!(
        session.send(emit).unwrap_err().code,
        "realtime-message-unsupported"
    );
    session.close(4000, "fini");
    assert_eq!(ended(&session), SessionState::Closed);
    assert!(session.send(OutMessage::Text(String::new())).is_err());
}

#[test]
fn refused_upgrade_keeps_status_and_body() {
    let s = server();
    let session = open(ws(format!("{}/ws/auth", s.url())));
    let error = session.wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(
        error,
        CoreError::new("realtime-refused").arg("status", 401),
        "{:?}",
        session.handshake()
    );
    let handshake = session.handshake().unwrap();
    assert_eq!(handshake.status, 401, "{handshake:?}");
    assert!(handshake.body.contains("token manquant"));
    assert_eq!(session.state(), SessionState::Failed);
}

#[test]
fn large_binary_and_close_code() {
    let s = server();
    let session = open(ws(format!("{}/ws/large?size=300000&fragments=7", s.url())));
    let large = next(&session, 0, "text");
    assert_eq!(large.text.chars().count(), 300_000);
    assert!(large.text.starts_with("0123456789é0"));
    session.close(1000, "");
    let session = open(ws(format!("{}/ws/binary", s.url())));
    assert_eq!(
        next(&session, 0, "binary").bytes(),
        (0..=255).collect::<Vec<u8>>()
    );
    session.close(1000, "");
    let session = open(ws(format!("{}/ws/close?code=4001&reason=non", s.url())));
    let close = next(&session, 0, "close");
    assert_eq!(
        (close.text.as_str(), close.detail.as_deref()),
        ("non", Some("{\"code\":4001}"))
    );
    let mut small = ws(format!("{}/ws/large?size=300000", s.url()));
    small.max_message = 100_000;
    let session = open(small);
    assert_eq!(ended(&session), SessionState::Failed);
    assert_eq!(session.error().unwrap().code, "realtime-too-large");
}

#[test]
fn reconnects_after_a_cut_then_gives_up() {
    let s = server();
    let mut opened = 0;
    let (tx, rx) = mpsc::channel();
    let session = engine().open_ws(
        ws(format!("{}/ws/flaky?after=1", s.url())),
        options(2),
        move |_, updates| {
            for update in updates {
                if let Update::State { state, .. } = update {
                    let _ = tx.send(state);
                }
            }
        },
    );
    let deadline = std::time::Instant::now() + LIMIT;
    while let Ok(state) = rx.recv_timeout(deadline - std::time::Instant::now()) {
        if state == SessionState::Open {
            opened += 1;
            session.send(OutMessage::Text("bonjour".into())).unwrap();
        }
        if state.is_over() {
            break;
        }
    }
    assert_eq!(opened, 3);
    assert_eq!(received(&session).len(), 3);
    assert_eq!(session.state(), SessionState::Failed);
}

#[test]
fn tls_mtls_and_proxy_are_honoured() {
    let s = server();
    let mut secure = ws(format!("{}/ws/echo", s.https_url().unwrap()));
    let session = open(secure.clone());
    let error = session.wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error.code, "tls-unknown-ca");
    secure.request.ca_files.push(ca_cert());
    let session = open(secure.clone());
    session.wait_open(LIMIT, &|| false).unwrap();
    session.close(1000, "");
    secure.request.settings.proxy = Some(
        s.proxy_url()
            .unwrap()
            .replace("http://", "http://proxy:proxy@"),
    );
    let session = open(secure.clone());
    session.wait_open(LIMIT, &|| false).unwrap();
    session.close(1000, "");
    secure.request.settings.proxy = Some(s.proxy_url().unwrap().to_owned());
    let error = open(secure).wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error, CoreError::new("proxy-refused").arg("status", "407"));
}

#[test]
fn a_flood_reaches_the_sink_whole_and_in_order() {
    let s = server();
    let (tx, rx) = mpsc::channel();
    let mut next = 0;
    let mut bounded = options(0);
    bounded.log_size = 100;
    let session = engine().open_ws(
        ws(format!("{}/ws/flood?count=30000", s.url())),
        bounded,
        move |_, updates| {
            for update in updates {
                match update {
                    Update::Events { events } => {
                        for event in events.iter().filter(|e| e.kind == "text") {
                            assert_eq!(event.text, format!("{{\"seq\":{next}}}"));
                            next += 1;
                        }
                    }
                    Update::State { state, .. } if state.is_over() => {
                        let _ = tx.send(next);
                    }
                    Update::State { .. } => {}
                }
            }
        },
    );
    assert_eq!(rx.recv_timeout(LIMIT * 3).unwrap(), 30_000);
    assert_eq!(session.events_after(0).len(), 100);
}

fn sse(path: &str) -> SseConnection {
    SseConnection {
        http: http(),
        request: request(format!("{}{path}", server().url())),
        events: Vec::new(),
        last_event_id: String::new(),
        comments: false,
        max_message: 1024 * 1024,
    }
}

#[test]
fn sse_resumes_without_losing_an_event() {
    let _server = server();
    let session = engine().open_sse(sse("/sse?count=10&dropAfter=3"), options(5), |_, _| {});
    assert_eq!(ended(&session), SessionState::Closed);
    let numbers: Vec<Value> = received(&session)
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect();
    assert_eq!(
        numbers,
        (1..=10).map(|n| json!({ "n": n })).collect::<Vec<_>>()
    );
    let waits: Vec<_> = session
        .events_after(0)
        .into_iter()
        .filter(|e| e.kind == "reconnect")
        .map(|e| e.text)
        .collect();
    assert_eq!(waits, ["50", "50", "50"]);
}

#[test]
fn sse_filters_posts_and_reports_refusals() {
    let _server = server();
    let mut typed = sse("/sse/typed");
    typed.events = vec!["order.paid".into(), "message".into()];
    let session = engine().open_sse(typed, options(0), |_, _| {});
    ended(&session);
    assert_eq!(received(&session), ["ligne 1\nligne 2", "sans espace"]);
    let mut post = sse("/sse/post?count=1");
    post.request.method = "POST".into();
    post.request.body = RequestBody::Bytes(b"salut".to_vec());
    let session = engine().open_sse(post, options(0), |_, _| {});
    ended(&session);
    assert!(received(&session)[0].contains("salut"));
    let session = engine().open_sse(sse("/status/503"), options(3), |_, _| {});
    assert_eq!(ended(&session), SessionState::Failed);
    assert_eq!(session.handshake().unwrap().status, 503);
    let session = engine().open_sse(sse("/sse?count=1000"), options(3), |_, _| {});
    next(&session, 0, "event");
    session.close(1000, "");
    assert_eq!(ended(&session), SessionState::Closed);
}

fn sio(version: u32, path: &str, namespace: &str, transports: &[Transport]) -> SioConnection {
    SioConnection {
        http: http(),
        request: request(format!("{}?room=a", server().url())),
        version,
        path: path.into(),
        namespace: namespace.into(),
        transports: transports.to_vec(),
        msgpack: path == "/sio-msgpack",
        auth: Some(json!({ "token": "secret" })),
        listen: Vec::new(),
        compression: true,
        max_message: 1024 * 1024,
    }
}

fn emit(event: &str, args: Value, ack: Option<u64>) -> OutMessage {
    OutMessage::Emit {
        event: event.into(),
        args: args.as_array().unwrap().clone(),
        ack: ack.map(Duration::from_millis),
    }
}

#[test]
fn socketio_versions_transports_namespaces_and_acks() {
    let _server = server();
    use Transport::{Polling, WebSocket};
    for (version, path) in [
        (2, "/sio2"),
        (3, "/sio3"),
        (4, "/sio4"),
        (2, "/sio-msgpack"),
        (4, "/sio-msgpack"),
    ] {
        for (transports, used) in [
            (&[WebSocket, Polling][..], "websocket"),
            (&[Polling], "polling"),
            (&[Polling, WebSocket], "websocket"),
        ] {
            for namespace in ["/", "/game"] {
                let case = format!("v{version} {transports:?} {namespace}");
                let session = engine().open_sio(
                    sio(version, path, namespace, transports),
                    options(0),
                    |_, _| {},
                );
                session
                    .wait_open(LIMIT, &|| false)
                    .unwrap_or_else(|e| panic!("{case} : {e}"));
                assert_eq!(
                    session.handshake().unwrap().protocol.unwrap(),
                    used,
                    "{case}"
                );
                let welcome = next(&session, 0, "event");
                assert_eq!(welcome.name.as_deref(), Some("welcome"), "{case}");
                assert!(welcome.text.contains(&format!("\"{namespace}\"")), "{case}");
                let seq = session
                    .send(emit(
                        "echo",
                        json!([{ "a": "é🎉" }, 2, "trois"]),
                        Some(5000),
                    ))
                    .unwrap();
                let ack = next(&session, seq, "ack");
                assert_eq!(ack.text, "[{\"a\":\"é🎉\"},2,\"trois\"]", "{case}");
                assert_eq!(ack.reply_to, Some(seq));
                assert!(ack.latency_ms.unwrap() > 0.0);
                let seq = session
                    .send(emit("binary", json!([{ "$base64": "AQID" }]), None))
                    .unwrap();
                let binary = next(&session, seq, "event");
                assert_eq!(
                    binary.text, "[{\"size\":3},{\"$base64\":\"AQID\"}]",
                    "{case}"
                );
                session.close(1000, "");
                assert_eq!(ended(&session), SessionState::Closed, "{case}");
            }
        }
    }
}

#[test]
fn socketio_fallback_timeout_refusal_and_heartbeat() {
    let _server = server();
    use Transport::{Polling, WebSocket};
    for version in [2, 4] {
        let session = engine().open_sio(
            sio(version, "/sio-polling", "/", &[WebSocket, Polling]),
            options(0),
            |_, _| {},
        );
        session
            .wait_open(LIMIT, &|| false)
            .unwrap_or_else(|e| panic!("v{version} : {e} {:?}", session.events_after(0)));
        assert_eq!(session.handshake().unwrap().protocol.unwrap(), "polling");
        let seq = session.send(emit("silent", json!([]), Some(100))).unwrap();
        assert_eq!(next(&session, seq, "timeout").reply_to, Some(seq));
        // Au-delà de l'intervalle et du délai des pings du serveur (300 ms + 2 s).
        std::thread::sleep(Duration::from_millis(2600));
        assert_eq!(session.state(), SessionState::Open, "v{version}");
        let seq = session.send(emit("kick", json!([]), None)).unwrap();
        next(&session, seq, "close");
        ended(&session);
    }
    // Un upgrade resté sans réponse ne bloque pas le repli.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut mute = sio(4, "/x", "/", &[WebSocket]);
    mute.request.url = format!("http://{}", silent.local_addr().unwrap());
    mute.request.settings.connect_timeout_ms = Some(200);
    let session = engine().open_sio(mute, options(0), |_, _| {});
    let error = session.wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error.code, "http-timeout");
    let mut refused = sio(4, "/sio4", "/private", &[WebSocket]);
    refused.auth = None;
    let session = engine().open_sio(refused, options(3), |_, _| {});
    let error = session.wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error.code, "sio-refused");
    let allowed = sio(4, "/sio4", "/private", &[WebSocket]);
    let session = engine().open_sio(allowed, options(0), |_, _| {});
    session.wait_open(LIMIT, &|| false).unwrap();
}

fn subscription(destination: &str, ack: &str, auto_ack: bool) -> StompSubscribe {
    StompSubscribe {
        destination: destination.into(),
        ack: ack.into(),
        auto_ack,
        headers: Vec::new(),
    }
}

fn stomp(query: &str, passcode: &str, subscriptions: Vec<StompSubscribe>) -> StompConnection {
    StompConnection {
        request: request(format!("{}/ws/stomp{query}", server().url())),
        subprotocols: Vec::new(),
        compression: true,
        max_message: 1024 * 1024,
        host: "test".into(),
        login: Some("guest".into()),
        passcode: Some(passcode.into()),
        headers: Vec::new(),
        heart_beat: Duration::from_millis(60),
        subscriptions,
    }
}

fn publish(topic: &str, payload: &[u8]) -> OutMessage {
    OutMessage::Publish {
        topic: topic.into(),
        payload: payload.to_vec(),
        qos: 0,
        retain: false,
        properties: PublishProperties {
            content_type: Some("text/plain".into()),
            user: vec![("x-note".into(), "a:b\nc".into())],
            ..PublishProperties::default()
        },
    }
}

#[test]
fn stomp_subscribes_sends_and_acknowledges() {
    let _server = server();
    for version in ["1.0", "1.1", "1.2"] {
        // Des files propres à chaque version : le broker garde ce qui n'est pas lu.
        let jobs = format!("/queue/jobs-{version}");
        let topic = format!("/topic/news-{version}");
        let connection = stomp(
            &format!("?version={version}"),
            "guest",
            vec![subscription(&jobs, "client-individual", false)],
        );
        let session = engine().open_stomp(connection, options(0), |_, _| {});
        session.wait_open(LIMIT, &|| false).unwrap();
        assert_eq!(
            session.handshake().unwrap().protocol.unwrap(),
            format!("STOMP {version}")
        );
        let seq = session
            .send(OutMessage::StompSubscribe(subscription(
                &topic, "auto", true,
            )))
            .unwrap();
        let named = |after: u32, name: &str, kind: &str| {
            session
                .wait_for(after, LIMIT, &|| false, |e| {
                    e.direction == Direction::Received
                        && e.name.as_deref() == Some(name)
                        && e.kind == kind
                })
                .unwrap_or_else(|e| panic!("{name} : {e} {:?}", session.events_after(0)))
        };
        let receipt = session
            .wait_for(seq, LIMIT, &|| false, |e| e.reply_to == Some(seq))
            .unwrap();
        assert_eq!(receipt.kind, "ack");
        let seq = session.send(publish(&topic, "é\0z".as_bytes())).unwrap();
        let message = named(seq, &topic, "text");
        assert_eq!(message.text, "é\0z");
        let note = if version == "1.0" { "a:b c" } else { "a:b\\nc" };
        assert!(message.detail.unwrap().contains(note), "{version}");
        let seq = session.send(publish(&topic, &[0xff, 0, 1])).unwrap();
        assert_eq!(named(seq, &topic, "binary").bytes(), [0xff, 0, 1]);
        // Accusé manuel : une fois, puis plus rien à accuser.
        let seq = session.send(publish(&jobs, b"travail")).unwrap();
        let job = named(seq, &jobs, "text");
        let accept = OutMessage::Acknowledge {
            seq: job.seq,
            accept: true,
        };
        assert!(session.send(accept.clone()).is_ok());
        assert_eq!(session.send(accept).unwrap_err().code, "stomp-ack-unknown");
        let left = OutMessage::Unsubscribe {
            topic: topic.clone(),
        };
        session.send(left.clone()).unwrap();
        assert_eq!(session.send(left).unwrap_err().code, "stomp-not-subscribed");
        assert_eq!(
            session.send(OutMessage::Text("x".into())).unwrap_err().code,
            "stomp-destination-missing"
        );
        // Les battements tiennent la connexion ouverte.
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(session.state(), SessionState::Open, "{version}");
        session.close(1000, "");
        assert_eq!(ended(&session), SessionState::Closed);
    }
    let session = engine().open_stomp(stomp("", "faux", Vec::new()), options(3), |_, _| {});
    let error = session.wait_open(LIMIT, &|| false).unwrap_err();
    assert_eq!(error.code, "stomp-refused");
    assert!(error.to_string().contains("Bad CONNECT"), "{error}");
}
