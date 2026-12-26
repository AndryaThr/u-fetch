//! Gros fichiers et réceptions interrompues (plan 82), contre le backend de test.

use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use std::time::{Duration, Instant};

use uf_exec::{
    Destination, ExecEvent, ExecId, HttpEngine, Reception, RequestBody, ResolvedRequest,
    ResponseMeta,
};
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_testkit::TestServer;

fn server() -> Arc<TestServer> {
    static SERVER: Mutex<Weak<TestServer>> = Mutex::new(Weak::new());
    let mut slot = SERVER.lock().unwrap();
    if let Some(server) = slot.upgrade() {
        return server;
    }
    let server = Arc::new(TestServer::start_https().expect("serveur de test"));
    *slot = Arc::downgrade(&server);
    server
}

fn engine() -> &'static HttpEngine {
    static ENGINE: OnceLock<HttpEngine> = OnceLock::new();
    ENGINE.get_or_init(HttpEngine::start)
}

fn request(s: &TestServer, path: &str, reception: Reception) -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url: format!("{}{path}", s.url()),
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
        reception,
    }
}

fn asked(over: u64) -> Reception {
    Reception {
        attended: true,
        ask_over: Some(over),
        ..Reception::default()
    }
}

struct Running {
    id: ExecId,
    events: mpsc::Receiver<ExecEvent>,
}

fn send(request: ResolvedRequest) -> Running {
    let (tx, events) = mpsc::channel();
    let id = engine().send(request, move |event| {
        let _ = tx.send(event);
    });
    Running { id, events }
}

impl Running {
    fn next(&self) -> ExecEvent {
        self.events
            .recv_timeout(Duration::from_secs(20))
            .expect("événement")
    }

    /// Question posée : nom, taille annoncée, déjà reçu.
    fn large(&self) -> (String, Option<f64>, f64) {
        loop {
            match self.next() {
                ExecEvent::Large {
                    name,
                    size,
                    received,
                    ..
                } => return (name, size, received),
                ExecEvent::Done { .. } | ExecEvent::Failed { .. } => panic!("pas de question"),
                _ => {}
            }
        }
    }

    fn done(&self) -> ResponseMeta {
        loop {
            match self.next() {
                ExecEvent::Done { meta } => return meta,
                ExecEvent::Failed { error } => panic!("{error:?}"),
                ExecEvent::Large { .. } => panic!("question inattendue"),
                _ => {}
            }
        }
    }

    fn error(&self) -> uf_model::CoreError {
        loop {
            match self.next() {
                ExecEvent::Failed { error } => return error,
                ExecEvent::Done { meta } => panic!("{meta:?}"),
                _ => {}
            }
        }
    }

    fn body(&self) -> Vec<u8> {
        let body = engine().store().read(self.id, 0, u64::MAX);
        body.expect("body gardé").unwrap()
    }
}

/// Même contenu que `piece` de `tests/server/src/routes/files.js`.
fn file(len: usize) -> Vec<u8> {
    let mut out = vec![0x2e; len];
    for (n, block) in out.chunks_mut(64 * 1024).enumerate() {
        let n = n as u32;
        let mark = [n.to_be_bytes(), (!n).to_be_bytes()].concat();
        let kept = mark.len().min(block.len());
        block[..kept].copy_from_slice(&mark[..kept]);
    }
    out
}

const LEN: usize = 3_000_000;

#[test]
fn waits_for_an_answer_before_a_large_file() {
    let s = server();
    let sent = send(request(&s, "/file/3000000?name=big.iso", asked(1_000_000)));
    assert_eq!(sent.large(), ("big.iso".into(), Some(LEN as f64), 0.0));
    while let Ok(event) = sent.events.recv_timeout(Duration::from_millis(400)) {
        let still = matches!(event, ExecEvent::Progress { down, .. } if down < 100_000.0);
        assert!(still, "{event:?}");
    }
    engine().accept(sent.id, None);
    let meta = sent.done();
    assert!(meta.partial.is_none() && meta.saved.is_none());
    assert_eq!(meta.file_name, "big.iso");
    assert!(sent.body() == file(LEN));

    // Taille inconnue : la question vient quand la quantité reçue passe le seuil.
    let sent = send(request(&s, "/file/3000000?length=0", asked(1_000_000)));
    let (_, size, received) = sent.large();
    assert!(size.is_none() && received > 0.0 && received <= 1_000_000.0);
    engine().cancel(sent.id);
    let partial = sent.done().partial.expect("interrompue");
    assert!(partial.error.is_none() && partial.resumable);
    assert!(file(LEN).starts_with(&sent.body()));

    // Sous le seuil, seuil absent, ou réponse d'erreur : aucune question.
    send(request(&s, "/file/1000", asked(1000))).done();
    send(request(&s, "/file/3000000", Reception::default())).done();
    assert_eq!(
        send(request(&s, "/status/404", asked(0))).done().status,
        404
    );
}

#[test]
fn cancelling_before_anything_keeps_nothing() {
    let s = server();
    let sent = send(request(&s, "/file/3000000", asked(0)));
    sent.large();
    engine().cancel(sent.id);
    assert_eq!(sent.next(), ExecEvent::Cancelled);
    assert!(engine().store().len(sent.id).is_none());
}

#[test]
fn writes_straight_into_the_chosen_file() {
    let s = server();
    let dir = tempfile::tempdir().unwrap();
    for (name, path, over) in [
        ("known.bin", "/file/3000000", 0),
        // Déjà débordé sur disque quand la question arrive.
        ("unknown.bin", "/file/3000000?length=0", 2_000_000),
        ("text.json", "/gzip", 0),
    ] {
        let sent = send(request(&s, path, asked(over)));
        sent.large();
        let (done, saved) = mpsc::channel();
        let path = dir.path().join(name);
        engine().accept(
            sent.id,
            Some(Destination {
                path: path.clone(),
                done,
            }),
        );
        assert_eq!(saved.recv_timeout(Duration::from_secs(20)), Ok(Ok(())));
        let meta = sent.done();
        assert_eq!(meta.saved.as_deref(), path.to_str());
        assert!(engine().store().len(sent.id).is_none());
        let read = std::fs::read(&path).unwrap();
        assert_eq!(read.len() as f64, meta.size);
        if name == "text.json" {
            assert!(read.starts_with(b"{\"encoding\""));
        } else {
            assert!(read == file(LEN), "{name}");
        }
    }
    let left = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(left, 3, "aucun .part");
}

#[test]
fn a_cut_file_is_kept_then_continued() {
    let s = server();
    let first = send(request(&s, "/file/3000000?cut=1200000", asked(9_000_000)));
    let meta = first.done();
    let partial = meta.partial.expect("coupée");
    assert!(partial.error.is_some() && partial.resumable);
    assert_eq!(partial.expected, Some(LEN as f64));
    assert_eq!(meta.size, 1_200_000.0);
    assert!(first.body() == file(LEN)[..1_200_000]);

    let next = send(engine().unfinished(first.id).unwrap());
    let mut totals = Vec::new();
    let meta = loop {
        match next.next() {
            ExecEvent::Progress { total, down, .. } => {
                assert!(down >= 1_200_000.0 || total.is_none());
                totals.extend(total);
            }
            ExecEvent::Done { meta } => break meta,
            ExecEvent::Failed { error } => panic!("{error:?}"),
            _ => {}
        }
    };
    assert!(totals.iter().all(|total| *total == LEN as f64));
    assert_eq!((meta.status, meta.restarted), (206, false));
    assert!(meta.partial.is_none() && next.body() == file(LEN));
    assert!(engine().store().len(first.id).is_none());
    assert!(engine().unfinished(first.id).is_none());
}

#[test]
fn a_server_without_ranges_starts_again() {
    let s = server();
    let path = "/file/3000000?ranges=0&rate=4000000";
    let first = send(request(&s, path, asked(9_000_000)));
    while !matches!(first.next(), ExecEvent::Progress { down, .. } if down > 0.0) {}
    engine().cancel(first.id);
    let partial = first.done().partial.unwrap();
    assert!(partial.error.is_none() && partial.resumable);
    let next = send(engine().unfinished(first.id).unwrap());
    let meta = next.done();
    assert_eq!((meta.status, meta.restarted), (200, true));
    assert!(next.body() == file(LEN));
    // Le début n'a pas été repris : il reste tant que personne ne le remplace.
    assert!(engine().store().len(first.id).is_some());
}

#[test]
fn a_refused_continuation_keeps_the_beginning() {
    let s = server();
    let first = send(request(&s, "/file/3000000?cut=100000", asked(9_000_000)));
    first.done();
    let mut again = engine().unfinished(first.id).unwrap();
    again.url = format!("{}/status/503", s.url());
    let error = send(again).error();
    assert_eq!(error.code, "http-resume-refused");
    assert_eq!(first.body().len(), 100_000);
    assert!(engine().unfinished(first.id).is_some());
}

#[test]
fn nobody_in_front_loses_a_cut_response() {
    let s = server();
    let path = "/file/3000000?cut=1200000";
    let sent = send(request(&s, path, Reception::default()));
    assert_ne!(sent.error().code, "http-timeout");
    assert!(engine().store().len(sent.id).is_none());
}

#[test]
fn the_default_timeout_only_counts_silence() {
    let s = server();
    let slow = "/drip?bytes=2000&duration=1500";
    let limited = |path: &str, reception: Reception| {
        let mut request = request(&s, path, reception);
        request.settings.timeout_ms = Some(600);
        send(request)
    };
    let idle = |attended: bool| Reception {
        idle: true,
        attended,
        ..Reception::default()
    };
    assert_eq!(limited(slow, idle(false)).done().size, 2000.0);
    // Délai choisi : durée totale.
    let error = limited(slow, Reception::default()).error();
    assert_eq!(error.code, "http-timeout");
    let received = error.args.get("received").map(|arg| format!("{arg:?}"));
    assert!(
        received.is_some_and(|text| !text.contains("(0")),
        "{error:?}"
    );
    // Le silence, avant ou après les en-têtes, est compté.
    let error = limited("/delay/3000", idle(true)).error();
    assert_eq!(error.code, "http-timeout");
    // Une durée totale s'ajoute au délai par défaut.
    let mut both = idle(true);
    both.deadline = Some(Duration::from_millis(500));
    let partial = limited(slow, both).done().partial.unwrap();
    assert_eq!(partial.error.unwrap().code, "http-timeout");
}

#[test]
fn time_spent_on_the_question_is_not_counted() {
    let s = server();
    let mut request = request(&s, "/file/3000000", asked(1000));
    request.settings.timeout_ms = Some(700);
    let start = Instant::now();
    let sent = send(request);
    sent.large();
    std::thread::sleep(Duration::from_millis(1200));
    engine().accept(sent.id, None);
    let meta = sent.done();
    assert!(meta.partial.is_none() && start.elapsed() > Duration::from_millis(1200));
    assert!(meta.timings.total < 900.0, "{:?}", meta.timings);
}

#[test]
fn text_of_unknown_length_is_shown_as_it_arrives() {
    let s = server();
    let sent = send(request(&s, "/endless?every=20", asked(9_000_000)));
    let mut text = String::new();
    while !text.contains("ligne 30, été\n") {
        if let ExecEvent::Text { text: more } = sent.next() {
            text += &more;
        }
    }
    assert!(text.starts_with("ligne 1, été\n"));
    engine().cancel(sent.id);
    let meta = sent.done();
    let partial = meta.partial.unwrap();
    assert!(partial.error.is_none() && !partial.resumable && partial.expected.is_none());
    assert!(String::from_utf8(sent.body()).unwrap().starts_with(&text));

    let lines = "/endless?every=20&type=application/x-ndjson";
    let sent = send(request(&s, lines, asked(9_000_000)));
    let mut seen = Vec::new();
    while seen.len() < 3 {
        if let ExecEvent::Stream { events, .. } = sent.next() {
            seen.extend(events.into_iter().map(|event| event.text));
        }
    }
    assert_eq!(seen[2], "{\"n\":3}");
    engine().cancel(sent.id);
    sent.done();
}

#[test]
fn a_relayed_response_is_never_kept() {
    let s = server();
    let (chunks, chunk) = mpsc::sync_channel::<Vec<u8>>(2);
    let (tx, events) = mpsc::channel();
    let id = engine().relay(
        request(&s, "/file/3000000", Reception::default()),
        move |event| {
            let _ = tx.send(event);
        },
        move |data| chunks.try_send(data.to_vec()).is_ok(),
    );
    let mut out = Vec::new();
    while let Ok(data) = chunk.recv_timeout(Duration::from_secs(20)) {
        out.extend(data);
        engine().resume(id);
    }
    assert!(out == file(LEN));
    let done = events.iter().any(|e| matches!(e, ExecEvent::Done { .. }));
    assert!(done && engine().store().len(id) == Some(0));
}

/// À lancer seul, en regardant la mémoire du processus : elle ne doit pas suivre la
/// taille du fichier.
#[test]
#[ignore = "écrit 2 Go sur disque"]
fn two_gigabytes_go_to_disk() {
    const SIZE: u64 = 2 << 30;
    let s = server();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big");
    let sent = send(request(&s, &format!("/file/{SIZE}"), asked(0)));
    sent.large();
    let (done, saved) = mpsc::channel();
    engine().accept(
        sent.id,
        Some(Destination {
            path: path.clone(),
            done,
        }),
    );
    let minutes = Duration::from_secs(300);
    assert_eq!(saved.recv_timeout(minutes), Ok(Ok(())));
    assert_eq!(sent.done().size, SIZE as f64);

    let mut read = std::io::BufReader::new(std::fs::File::open(&path).unwrap());
    let mut block = vec![0; 64 * 1024];
    for n in 0..(SIZE / (64 * 1024)) as u32 {
        std::io::Read::read_exact(&mut read, &mut block).unwrap();
        assert!(block[..4] == n.to_be_bytes() && block[4..8] == (!n).to_be_bytes());
        assert!(block[8..].iter().all(|byte| *byte == 0x2e), "bloc {n}");
    }
}
