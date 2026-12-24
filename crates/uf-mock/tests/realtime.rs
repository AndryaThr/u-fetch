//! Acceptation (plan 55) : session WebSocket archivée rejouée à son rythme,
//! règles message → réponse, tickers et pannes.

use std::path::Path;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use uf_core::tree::Tree;
use uf_mock::{MockServer, Options, Running};

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

fn tree(root: &Path) -> Tree {
    let tree = Tree::open(root);
    tree.reconcile().unwrap();
    tree
}

fn ws_url(running: &Running, path: &str) -> String {
    let host = running.url().trim_start_matches("http://");
    format!("ws://{host}{path}")
}

fn base_collection(root: &Path) {
    write(root, "ufetch.yaml", "format: 1\nid: RT\nname: Realtime\n");
    write(root, "collection/_folder.yaml", "format: 1\nid: ROOT\n");
    write(
        root,
        "collection/chat.ws.yaml",
        "format: 1\nid: W1\nname: Chat\nurl: \"{{baseUrl}}/ws/chat\"\n",
    );
}

#[tokio::test]
async fn archived_session_is_replayed_with_its_rhythm() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    base_collection(root);
    let db = uf_core::db::LocalDb::open(&root.join(".ufetch/local.db")).unwrap();
    let t0 = 1_700_000_000_000.0_f64;
    let sid = db
        .rt_session_insert("W1", "ws", "ws://example.test/ws/chat", t0)
        .unwrap();
    let mut events = Vec::new();
    for index in 0..4u32 {
        let text = format!("{{\"tick\":{index}}}");
        let at = t0 + f64::from(index) * 80.0;
        let event = json!({
            "seq": index + 1,
            "direction": "received",
            "at": at,
            "kind": "text",
            "name": null,
            "size": text.len(),
            "wireSize": null,
            "text": text,
            "binary": false,
            "replyTo": null,
            "latencyMs": null,
            "detail": null,
        });
        events.push((index + 1, event.to_string()));
    }
    db.rt_messages_insert(sid, events).unwrap();
    drop(db);
    write(
        root,
        "mocks/replay.mock.yaml",
        "format: 1\nid: REPLAY\nname: Replay\nrealtime:\n  path: /ws/replay\n  protocol: ws\n  replay:\n    session: 1\n    speed: 1\n",
    );

    // Identifiant de session réel (la valeur ci-dessus est remplacée).
    let rule = std::fs::read_to_string(root.join("mocks/replay.mock.yaml")).unwrap();
    std::fs::write(
        root.join("mocks/replay.mock.yaml"),
        rule.replace("session: 1", &format!("session: {}", sid as u64)),
    )
    .unwrap();

    let server = MockServer::load(
        &tree(root),
        Options {
            port: 0,
            ..Options::default()
        },
    )
    .unwrap();
    let running = server.start().unwrap();
    let (mut socket, _) = connect_async(ws_url(&running, "/ws/replay")).await.unwrap();
    let start = tokio::time::Instant::now();
    let mut arrivals: Vec<(f64, String)> = Vec::new();
    while arrivals.len() < 4 {
        let message = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .expect("message dans les temps")
            .expect("connexion ouverte")
            .expect("trame valide");
        if let WsMessage::Text(text) = message {
            arrivals.push((start.elapsed().as_secs_f64() * 1000.0, text.to_string()));
        }
    }
    for (index, arrival) in arrivals.iter().enumerate() {
        assert_eq!(arrival.1, format!("{{\"tick\":{index}}}"));
    }
    for pair in arrivals.windows(2) {
        let delta = pair[1].0 - pair[0].0;
        assert!(
            (60.0..=100.0).contains(&delta),
            "écart {delta:.1} ms hors de 80 ± 20 ms : {:?}",
            arrivals.iter().map(|(at, _)| *at).collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn websocket_rules_tickers_and_faults() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    base_collection(root);
    write(
        root,
        "mocks/echo.mock.yaml",
        concat!(
            "format: 1\nid: ECHO\nname: Echo\nrealtime:\n  path: /ws/echo\n  protocol: ws\n",
            "  welcome: '{\"type\":\"welcome\"}'\n",
            "  replies:\n    - match:\n        jsonpath: $.type\n        regex: ping\n",
            "      respond:\n        text: '{\"type\":\"pong\"}'\n      delayMs: 30\n",
            "  tickers:\n    - intervalMs: 50\n      text: '{\"type\":\"tick\"}'\n      count: 2\n",
            "  faults:\n    disconnectAfter: 3\n    closeCode: 1000\n",
        ),
    );
    let server = MockServer::load(
        &tree(root),
        Options {
            port: 0,
            ..Options::default()
        },
    )
    .unwrap();
    let running = server.start().unwrap();
    let (mut socket, _) = connect_async(ws_url(&running, "/ws/echo")).await.unwrap();
    let mut texts: Vec<String> = Vec::new();
    let mut closed = false;
    let mut sent = 0;
    let mut pong_delay = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
    while tokio::time::Instant::now() < deadline && !closed {
        let next = tokio::time::timeout(Duration::from_millis(200), socket.next()).await;
        match next {
            Ok(Some(Ok(WsMessage::Text(text)))) => {
                let text = text.to_string();
                if text.contains("pong") {
                    pong_delay = Some(Duration::from_millis(30));
                }
                texts.push(text);
            }
            Ok(Some(Ok(WsMessage::Close(frame)))) => {
                closed = true;
                assert_eq!(frame.map(|frame| u16::from(frame.code)), Some(1000));
            }
            Ok(Some(Ok(_))) => {}
            Ok(Some(Err(_))) | Ok(None) => closed = true,
            Err(_) => {
                if sent < 3 {
                    let sent_at = tokio::time::Instant::now();
                    socket
                        .send(WsMessage::Text("{\"type\":\"ping\"}".into()))
                        .await
                        .unwrap();
                    sent += 1;
                    if sent == 1 {
                        // Le pong arrive après le délai de la règle.
                        let until = sent_at + Duration::from_millis(500);
                        while tokio::time::Instant::now() < until {
                            if let Ok(Some(Ok(WsMessage::Text(text)))) =
                                tokio::time::timeout(Duration::from_millis(100), socket.next())
                                    .await
                            {
                                let text = text.to_string();
                                if text.contains("pong") {
                                    assert!(
                                        sent_at.elapsed() >= Duration::from_millis(25),
                                        "pong après le délai"
                                    );
                                    pong_delay = Some(Duration::from_millis(30));
                                    texts.push(text);
                                    break;
                                }
                                texts.push(text);
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        texts.iter().any(|text| text.contains("welcome")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text.contains("tick")), "{texts:?}");
    assert!(pong_delay.is_some(), "{texts:?}");
    assert!(closed, "déconnexion après 3 messages : {texts:?}");
}

#[test]
fn an_open_sse_stream_does_not_block_the_shutdown() {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    base_collection(root);
    write(
        root,
        "mocks/feed.mock.yaml",
        concat!(
            "format: 1\nid: FEED\nname: Feed\nrealtime:\n  path: /feed\n  protocol: sse\n",
            "  tickers:\n    - intervalMs: 20\n      text: tick\n",
        ),
    );
    let options = Options {
        port: 0,
        ..Options::default()
    };
    let mut running = MockServer::load(&tree(root), options)
        .unwrap()
        .start()
        .unwrap();
    let mut client = std::net::TcpStream::connect(("127.0.0.1", running.port())).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    client
        .write_all(b"GET /feed HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut received = String::new();
    let mut buffer = [0u8; 1024];
    while !received.contains("tick") {
        let read = client.read(&mut buffer).unwrap();
        assert!(read > 0, "flux coupé trop tôt : {received}");
        received.push_str(&String::from_utf8_lossy(&buffer[..read]));
    }
    let (done, stopped) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        running.stop();
        let _ = done.send(());
    });
    assert!(
        stopped.recv_timeout(Duration::from_secs(5)).is_ok(),
        "arrêt bloqué par un flux ouvert"
    );
}
