//! Acceptation (plan 55) : enregistrer contre le backend de test, puis rejouer
//! par le mock donne les mêmes réponses.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use uf_core::exec::{ExecEvent, Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_core::tree::Tree;
use uf_mock::{MockServer, Options};
use uf_model::CoreError;
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_testkit::TestServer;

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

struct Answer {
    status: u16,
    body: Vec<u8>,
}

fn send(
    engine: &HttpEngine,
    method: &str,
    url: &str,
    body: Option<&str>,
) -> Result<Answer, CoreError> {
    let (tx, rx) = mpsc::channel();
    let request = ResolvedRequest {
        method: method.to_owned(),
        url: url.to_owned(),
        headers: if body.is_some() {
            vec![Header::new("content-type", "application/json")]
        } else {
            Vec::new()
        },
        body: body.map_or(RequestBody::None, |text| {
            RequestBody::Bytes(text.as_bytes().to_vec())
        }),
        settings: RequestDefaults::from_node(
            uf_model::node::Node::Map(Default::default()),
            "settings",
        )
        .unwrap(),
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
        graphql: None,
        decode: None,
        inspect: None,
        llm: None,
        reception: uf_core::exec::Reception::default(),
    };
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    loop {
        match rx
            .recv_timeout(Duration::from_secs(20))
            .expect("fin de l'envoi")
        {
            ExecEvent::Done { meta } => {
                let body = engine.store().read(id, 0, u64::MAX).unwrap().unwrap();
                engine.store().remove(id);
                return Ok(Answer {
                    status: meta.status,
                    body,
                });
            }
            ExecEvent::Failed { error } => {
                engine.store().remove(id);
                return Err(error);
            }
            _ => {}
        }
    }
}

// (méthode, chemin avec requête, corps éventuel)
const CASES: [(&str, &str, Option<&str>); 3] = [
    ("GET", "/health", None),
    ("GET", "/status/201", None),
    ("POST", "/anything/items?x=1", Some("{\"name\":\"Ada\"}")),
];

#[test]
fn recorded_session_replays_the_same_results() {
    let server = TestServer::start().unwrap();
    let origin = server.url();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "ufetch.yaml", "format: 1\nid: REC\nname: Record\n");
    write(root, "collection/_folder.yaml", "format: 1\nid: ROOT\n");
    write(
        root,
        "collection/health.req.yaml",
        &format!("format: 1\nid: HEALTH\nname: Health\nmethod: GET\nurl: {origin}/health\n"),
    );
    write(
        root,
        "collection/status.req.yaml",
        &format!("format: 1\nid: STATUS\nname: Status\nmethod: GET\nurl: {origin}/status/201\n"),
    );
    let engine = HttpEngine::start();

    // Référence : les réponses du backend de test.
    let mut expected: Vec<(u16, Vec<u8>)> = Vec::new();
    for (method, path, body) in CASES {
        let answer = send(&engine, method, &format!("{origin}{path}"), body).unwrap();
        expected.push((answer.status, answer.body));
    }
    assert_eq!(expected[0].0, 200);
    assert_eq!(expected[1].0, 201);

    // Enregistrement : le mock relaie vers le backend et écrit les exemples.
    let mut recording = MockServer::load(
        &tree(root),
        Options {
            port: 0,
            record: Some(origin.to_owned()),
            ..Options::default()
        },
    )
    .unwrap()
    .start()
    .unwrap();
    let base = recording.url().to_owned();
    for (method, path, body) in CASES {
        let answer = send(&engine, method, &format!("{base}{path}"), body).unwrap();
        let (status, expected_body) = &expected[CASES.iter().position(|c| c.1 == path).unwrap()];
        assert_eq!(answer.status, *status);
        assert_eq!(answer.body, *expected_body, "réponse relayée pour {path}");
    }
    recording.stop();

    // Les exemples ont été écrits dans la collection.
    assert!(root.join("collection/health.examples").is_dir());
    assert!(root.join("collection/status.examples").is_dir());
    let mocked = root.join("collection/mocked");
    assert!(mocked.is_dir());
    let request = std::fs::read_dir(&mocked)
        .unwrap()
        .flatten()
        .find(|entry| entry.path().extension().is_some_and(|ext| ext == "yaml"))
        .expect("nouvelle requête enregistrée");
    let examples = request
        .path()
        .to_string_lossy()
        .replace(".req.yaml", ".examples");
    assert!(
        Path::new(&examples).is_dir(),
        "exemples de la nouvelle requête"
    );

    // Rejeu : une nouvelle lecture de la collection et un mock sans amont.
    let replay = MockServer::load(
        &tree(root),
        Options {
            port: 0,
            ..Options::default()
        },
    )
    .unwrap()
    .start()
    .unwrap();
    let base = replay.url().to_owned();
    let mut replayed = Vec::new();
    for (method, path, body) in CASES {
        let answer = send(&engine, method, &format!("{base}{path}"), body).unwrap();
        replayed.push((answer.status, answer.body));
    }
    assert_eq!(
        replayed, expected,
        "le rejeu donne les mêmes résultats de tests"
    );
    assert_eq!(replay.requests(10).len(), 3);
}
