//! Client MQTT contre le broker du backend de test, en 3.1.1 et 5.

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde_json::Value;
use uf_exec::realtime::{
    Backoff, Direction, Event, MqttConnection, Options, OutMessage, PublishProperties,
    RealtimeEngine, Session, SessionState, Will,
};
use uf_exec::{RequestBody, ResolvedRequest};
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
    let server = Arc::new(TestServer::start_mqtt().expect("serveur de test"));
    *slot = Arc::downgrade(&server);
    server
}

fn engine() -> &'static RealtimeEngine {
    static ENGINE: OnceLock<RealtimeEngine> = OnceLock::new();
    ENGINE.get_or_init(RealtimeEngine::start)
}

fn client(server: &TestServer, transport: &str, v5: bool, id: &str) -> MqttConnection {
    let url = server.mqtt_url(transport).unwrap();
    let scheme = if transport == "mqtts" {
        "https"
    } else {
        "http"
    };
    let (_, rest) = url.split_once("://").unwrap();
    let mut settings = RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap();
    settings.proxy = Some("none".into());
    MqttConnection {
        request: ResolvedRequest {
            method: "GET".into(),
            url: format!("{scheme}://{rest}"),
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
        websocket: transport == "mqttws",
        v5,
        client_id: id.into(),
        username: None,
        password: None,
        keep_alive: 30,
        clean: true,
        will: None,
        subscriptions: Vec::new(),
        max_message: 16 * 1024 * 1024,
    }
}

fn open(connection: MqttConnection) -> Arc<Session> {
    let options = Options {
        reconnect: Backoff {
            first: Duration::from_millis(20),
            ..Backoff::default()
        },
        ..Options::default()
    };
    let session = engine().open_mqtt(connection, options, |_, _| {});
    let _ = session.wait_open(LIMIT, &|| false);
    session
}

fn publish(topic: &str, payload: &[u8], qos: u8) -> OutMessage {
    OutMessage::Publish {
        topic: topic.into(),
        payload: payload.into(),
        qos,
        retain: false,
        properties: PublishProperties::default(),
    }
}

fn find(session: &Session, after: u32, wanted: impl FnMut(&Event) -> bool) -> Event {
    session
        .wait_for(after, LIMIT, &|| false, wanted)
        .unwrap_or_else(|e| panic!("{e} {:?}", session.events_after(0)))
}

fn message(session: &Session, after: u32) -> Event {
    find(session, after, |e| {
        e.direction == Direction::Received && matches!(&*e.kind, "text" | "binary")
    })
}

/// Attend l'accusé de tous les abonnements de l'ouverture.
fn subscribed(session: &Session) {
    let sent = find(session, 0, |e| e.kind == "subscribe");
    find(session, 0, |e| e.reply_to == Some(sent.seq));
}

fn over(session: &Session) -> SessionState {
    let start = Instant::now();
    while !session.state().is_over() {
        assert!(start.elapsed() < LIMIT, "{:?}", session.events_after(0));
        std::thread::sleep(Duration::from_millis(5));
    }
    session.state()
}

fn detail(event: &Event) -> Value {
    serde_json::from_str(event.detail.as_deref().unwrap()).unwrap()
}

#[test]
fn every_qos_on_every_transport_and_version() {
    let server = server();
    for v5 in [false, true] {
        for transport in ["mqtt", "mqtts", "mqttws"] {
            let root = format!("qos/{v5}/{transport}");
            let mut connection = client(&server, transport, v5, &root);
            connection.subscriptions = vec![(format!("{root}/+"), 2)];
            let session = open(connection);
            subscribed(&session);
            for qos in 0..=2 {
                let text = format!("é{qos}");
                let topic = format!("{root}/a");
                let seq = session.send(publish(&topic, text.as_bytes(), qos)).unwrap();
                let got = message(&session, seq);
                assert_eq!((got.name.as_deref(), &*got.text), (Some(&*topic), &*text));
                assert_eq!(detail(&got)["qos"], qos);
                if qos > 0 {
                    let ack = find(&session, 0, |e| e.reply_to == Some(seq));
                    assert_eq!(ack.kind, "ack");
                    assert!(ack.latency_ms.unwrap() > 0.0);
                }
            }
            let seq = session
                .send(publish(&format!("{root}/b"), &[0xff, 0], 1))
                .unwrap();
            assert_eq!(message(&session, seq).bytes(), [0xff, 0]);
            let handshake = session.handshake().unwrap();
            let protocol = if v5 { "MQTT 5" } else { "MQTT 3.1.1" };
            assert_eq!(handshake.protocol.as_deref(), Some(protocol));
            session.close(1000, "");
            assert_eq!(over(&session), SessionState::Closed);
        }
    }
}

#[test]
fn last_will_only_when_cut() {
    let server = server();
    for v5 in [false, true] {
        let topic = format!("will/{v5}");
        let mut watcher = client(&server, "mqtt", v5, &format!("watch{v5}"));
        watcher.subscriptions = vec![(topic.clone(), 1)];
        let watcher = open(watcher);
        subscribed(&watcher);
        for (code, published) in [(1000, false), (4000, true)] {
            let mut doomed = client(&server, "mqtt", v5, &format!("doomed{v5}"));
            doomed.will = Some(Will {
                topic: topic.clone(),
                payload: b"offline".into(),
                qos: 1,
                retain: false,
            });
            let doomed = open(doomed);
            let before = watcher.last_seq();
            doomed.close(code, "");
            over(&doomed);
            // Repère : ce qui devait précéder est déjà là.
            if published {
                assert_eq!(message(&watcher, before).text, "offline");
            } else {
                std::thread::sleep(Duration::from_millis(200));
                watcher.send(publish(&topic, b"repere", 0)).unwrap();
                assert_eq!(message(&watcher, before).text, "repere");
            }
        }
        watcher.close(1000, "");
    }
}

#[test]
fn version_5_properties_and_retained_message() {
    let server = server();
    let session = open(client(&server, "mqtt", true, "props"));
    let properties = PublishProperties {
        content_type: Some("application/json".into()),
        response_topic: Some("props/reply".into()),
        correlation_data: Some("c-1".into()),
        message_expiry: Some(60),
        user: vec![("k".into(), "1".into()), ("k".into(), "2".into())],
    };
    let seq = session
        .send(OutMessage::Publish {
            topic: "props/a".into(),
            payload: b"{}".to_vec(),
            qos: 1,
            retain: true,
            properties,
        })
        .unwrap();
    find(&session, seq, |e| e.reply_to == Some(seq));
    // Abonnement après coup : le message gardé arrive.
    let seq = session
        .send(OutMessage::Subscribe {
            topic: "props/#".into(),
            qos: 1,
        })
        .unwrap();
    // Le broker peut encore distribuer la publication : cette copie-là n'est pas « retain ».
    let kept = find(&session, seq, |e| {
        e.direction == Direction::Received && e.kind == "text" && detail(e)["retain"] == true
    });
    let shown = detail(&kept);
    let properties = &shown["properties"];
    assert_eq!(properties["contentType"], "application/json");
    assert_eq!(properties["responseTopic"], "props/reply");
    assert_eq!(properties["correlationData"], "c-1");
    assert_eq!(properties["user"][1]["value"], "2");
    let off = OutMessage::Unsubscribe {
        topic: "props/#".into(),
    };
    let seq = session.send(off).unwrap();
    assert_eq!(find(&session, seq, |e| e.reply_to == Some(seq)).kind, "ack");
    session.close(1000, "");
}

#[test]
fn refusals_and_invalid_topics() {
    let server = server();
    for (v5, code) in [(false, "4"), (true, "134")] {
        let mut connection = client(&server, "mqtt", v5, "refus");
        connection.username = Some("mqtt".into());
        connection.password = Some("faux".into());
        let session = open(connection);
        assert_eq!(over(&session), SessionState::Failed);
        let error = session.error().unwrap();
        assert_eq!(error.code, "mqtt-refused");
        assert!(error.to_string().contains(code), "{error}");
    }
    let session = open(client(&server, "mqtt", true, "topics"));
    let refused = session.send(publish("a/+", b"", 0)).unwrap_err();
    assert_eq!(refused.code, "mqtt-topic-invalid");
    assert!(session.send(publish("a", b"", 3)).is_err());
    assert_eq!(session.state(), SessionState::Open);
    session.close(1000, "");
}

#[test]
fn subscribes_again_after_a_cut() {
    let server = server();
    let mut connection = client(&server, "mqtt", true, "retour");
    connection.subscriptions = vec![("retour/a".into(), 1)];
    let session = open(connection);
    subscribed(&session);
    let cut = session.send(publish("server/kick", b"", 0)).unwrap();
    let reopened = find(&session, cut, |e| e.kind == "open");
    let again = find(&session, reopened.seq, |e| e.kind == "subscribe");
    find(&session, again.seq, |e| e.reply_to == Some(again.seq));
    let seq = session.send(publish("retour/a", b"ok", 1)).unwrap();
    assert_eq!(message(&session, seq).text, "ok");
    session.close(1000, "");
}

#[test]
fn keep_alive_pings() {
    let server = server();
    let mut connection = client(&server, "mqtt", false, "ping");
    connection.keep_alive = 1;
    let session = open(connection);
    let ping = find(&session, 0, |e| e.kind == "ping");
    find(&session, ping.seq, |e| e.kind == "pong");
    session.close(1000, "");
}
