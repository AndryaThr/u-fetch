//! Comparaison sémantique et matrice d'environnements (plan 39) : le cœur
//! portable contre le vrai moteur HTTP et le backend de test.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use uf_core::exec::{ExecEvent, HttpEngine, ResolvedRequest};
use uf_core::response::diff::{self, DiffFormat, DiffOptions, ResponseRef};
use uf_model::node::Node;
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_testkit::TestServer;

fn json(a: &str, b: &str, ignores: &[&str]) -> Vec<uf_store::semantic::Change> {
    let options = DiffOptions {
        ignores: ignores.iter().map(|value| (*value).to_owned()).collect(),
        by_id: false,
    };
    let (summary, changes) = diff::compare(a.as_bytes(), b.as_bytes(), &options).unwrap();
    assert_eq!(summary.format, DiffFormat::Json);
    changes
}

#[test]
fn two_responses_equal_up_to_key_order_have_no_difference() {
    let a = r#"{"id":1,"user":{"name":"Ada","tags":["x","y"]},"ok":true}"#;
    let b = r#"{"ok":true,"user":{"tags":["x","y"],"name":"Ada"},"id":1}"#;
    assert!(json(a, b, &[]).is_empty());
}

#[test]
fn ignored_paths_are_respected_through_the_public_api() {
    let a = r#"{"timestamp":1,"items":[{"id":"a","name":"x"},{"id":"b","name":"y"}]}"#;
    let b = r#"{"timestamp":2,"items":[{"id":"z","name":"x"},{"id":"b","name":"y"}]}"#;
    // Sans ignore, l'horodatage et l'identifiant changent.
    assert!(!json(a, b, &[]).is_empty());
    assert!(json(a, b, &["$.timestamp", "$..id"]).is_empty());
}

#[test]
fn response_refs_carry_exec_ids_history_ids_or_text() {
    let live = ResponseRef::Live { exec_id: 4 };
    let history = ResponseRef::History { id: 12.0 };
    let text = ResponseRef::Text {
        body: "<r/>".to_owned(),
    };
    let encoded = serde_json::to_string(&live).unwrap();
    assert_eq!(encoded, r#"{"kind":"live","execId":4}"#);
    assert!(serde_json::to_string(&history).unwrap().contains("history"));
    assert!(serde_json::to_string(&text).unwrap().contains("body"));
}

#[test]
fn xml_ignores_prefixes_attributes_order_and_formatting() {
    let a = "<p:r xmlns:p=\"urn:x\" b=\"2\" a=\"1\"><p:i>v</p:i></p:r>";
    let b = "<r xmlns=\"urn:x\" a=\"1\" b=\"2\">\n  <i>v</i>\n</r>";
    let (summary, changes) =
        diff::compare(a.as_bytes(), b.as_bytes(), &DiffOptions::default()).unwrap();
    assert_eq!(summary.format, DiffFormat::Xml);
    assert!(changes.is_empty(), "{changes:?}");
}

fn get(url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url: url.into(),
        headers: Vec::new(),
        body: uf_core::exec::RequestBody::None,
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

/// Trois environnements = trois envois confiés au même multi libcurl. Les
/// horodatages du journal du backend prouvent qu'ils arrivent dans la même fenêtre,
/// et la durée totale reste proche de 500 ms au lieu des 1 500 ms d'une boucle.
#[test]
fn three_environment_matrix_is_really_parallel() {
    let server = TestServer::start().unwrap();
    let engine = HttpEngine::start();
    let (tx, rx) = mpsc::channel();
    let started = Instant::now();
    let ids: Vec<u32> = (0..3)
        .map(|index| {
            let url = format!("{}/delay/500?env=env-{index}", server.url());
            let tx = tx.clone();
            engine.send(get(&url), move |event| {
                let _ = tx.send((index, event));
            })
        })
        .collect();
    let mut done = 0;
    let mut bodies = Vec::new();
    while done < 3 {
        let (index, event) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        match event {
            ExecEvent::Done { meta } => {
                assert_eq!(meta.status, 200);
                let body = engine
                    .store()
                    .read(ids[index as usize], 0, u64::MAX)
                    .unwrap()
                    .unwrap();
                let body = String::from_utf8(body).unwrap();
                assert!(body.contains("\"delayMs\": 500"), "{body}");
                assert!(body.contains(&format!("env-{index}")), "{body}");
                bodies.push(index);
                done += 1;
            }
            ExecEvent::Failed { error } => panic!("{error}"),
            ExecEvent::Cancelled => panic!("envoi annulé"),
            _ => {}
        }
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(1200),
        "la matrice a duré {elapsed:?} : les envois sont sans doute séquentiels"
    );
    assert!(elapsed >= Duration::from_millis(450), "{elapsed:?}");
    bodies.sort();
    assert_eq!(bodies, [0, 1, 2]);

    let log = server.admin("GET", "/log?path=/delay/500", None).unwrap();
    assert_eq!(log.status, 200);
    let logged: serde_json::Value = serde_json::from_str(&log.body).unwrap();
    let entries = logged["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3, "{}", log.body);
    let mut received: Vec<f64> = entries
        .iter()
        .map(|entry| entry["receivedAt"].as_f64().unwrap())
        .collect();
    received.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let spread = received[2] - received[0];
    assert!(
        spread < 250.0,
        "les requêtes ne sont pas parties ensemble : {spread} ms d'écart ({received:?})"
    );
    drop(engine);
}
