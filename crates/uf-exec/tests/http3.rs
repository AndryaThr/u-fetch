//! HTTP/3 contre un serveur local (`quinn` et `h3`), et inspection des échanges.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use bytes::{Buf, Bytes};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use uf_exec::inspect::{InspectKind, Inspection};
use uf_exec::{
    ExecEvent, ExecId, FormPart, Header, HttpEngine, PartValue, RequestBody, ResolvedRequest,
    ResponseMeta,
};
use uf_model::CoreError;
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::{HttpVersion, RequestDefaults};
use uf_testkit::TestServer;

const LIMIT: Duration = Duration::from_secs(20);

fn cert(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/server/certs")
        .join(name)
}

/// Serveur HTTP/3 minimal, arrêté avec le runtime.
struct Server {
    address: SocketAddr,
    connections: Arc<AtomicUsize>,
    _runtime: tokio::runtime::Runtime,
}

impl Server {
    fn start() -> Self {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let read = |name: &str| pem::parse(std::fs::read(cert(name)).unwrap()).unwrap();
        let chain = ["server.crt", "ca.crt"]
            .map(|name| CertificateDer::from(read(name).into_contents()))
            .to_vec();
        let key = PrivateKeyDer::Pkcs8(read("server.key").into_contents().into());
        #[expect(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut tls = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .unwrap();
        tls.alpn_protocols = vec![b"h3".to_vec()];
        let crypto = quinn::crypto::rustls::QuicServerConfig::try_from(tls).unwrap();
        let config = quinn::ServerConfig::with_crypto(Arc::new(crypto));
        let endpoint = {
            let _guard = runtime.enter();
            quinn::Endpoint::server(config, (Ipv4Addr::LOCALHOST, 0).into()).unwrap()
        };
        let address = endpoint.local_addr().unwrap();
        let connections = Arc::new(AtomicUsize::new(0));
        let count = connections.clone();
        runtime.spawn(async move {
            while let Some(incoming) = endpoint.accept().await {
                let count = count.clone();
                tokio::spawn(async move {
                    let Ok(quic) = incoming.await else { return };
                    count.fetch_add(1, Ordering::Relaxed);
                    let connection = h3_quinn::Connection::new(quic);
                    let mut h3 = h3::server::Connection::<_, Bytes>::new(connection)
                        .await
                        .unwrap();
                    while let Ok(Some(resolver)) = h3.accept().await {
                        tokio::spawn(async move {
                            if let Ok((request, stream)) = resolver.resolve_request().await {
                                answer(request, stream).await;
                            }
                        });
                    }
                });
            }
        });
        Self {
            address,
            connections,
            _runtime: runtime,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("https://localhost:{}{path}", self.address.port())
    }
}

type Stream = h3::server::RequestStream<h3_quinn::BidiStream<Bytes>, Bytes>;

/// `/echo` : méthode, en-têtes et body reçus ; `/slow`, `/redirect`, `/big`, `/sse`.
async fn answer(request: http::Request<()>, mut stream: Stream) {
    let mut body = Vec::new();
    while let Ok(Some(mut data)) = stream.recv_data().await {
        body.extend_from_slice(&data.copy_to_bytes(data.remaining()));
    }
    let builder = http::Response::builder();
    let (response, content) = match request.uri().path() {
        "/redirect" => (
            builder.status(302).header("location", "/echo?after=1"),
            Vec::new(),
        ),
        "/loop" => (builder.status(302).header("location", "/loop"), Vec::new()),
        "/slow" => {
            tokio::time::sleep(Duration::from_secs(30)).await;
            (builder, Vec::new())
        }
        "/big" => (builder, vec![b'a'; 3 * 1024 * 1024]),
        "/sse" => (
            builder.header("content-type", "text/event-stream"),
            b"data: un\n\ndata: deux\n\n".to_vec(),
        ),
        _ => {
            let mut text = format!("{} {}\n", request.method(), request.uri());
            for (name, value) in request.headers() {
                text.push_str(&format!("{name}: {}\n", value.to_str().unwrap()));
            }
            text.push('\n');
            text.push_str(&String::from_utf8_lossy(&body));
            (
                builder
                    .header("content-type", "text/plain")
                    .header("set-cookie", "a=1"),
                text.into_bytes(),
            )
        }
    };
    let _ = stream.send_response(response.body(()).unwrap()).await;
    let _ = stream.send_data(content.into()).await;
    let _ = stream.finish().await;
}

fn request(method: &str, url: String) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url,
        headers: Vec::new(),
        body: RequestBody::None,
        settings: RequestDefaults {
            http_version: Some(HttpVersion::V3),
            proxy: Some("none".into()),
            ..RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap()
        },
        ca_files: vec![cert("ca.crt")],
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

struct Outcome {
    id: ExecId,
    events: Vec<ExecEvent>,
    result: Result<ResponseMeta, CoreError>,
}

fn send(engine: &HttpEngine, request: ResolvedRequest) -> Outcome {
    let (tx, rx) = mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    let mut events = Vec::new();
    loop {
        let event = rx.recv_timeout(LIMIT).expect("fin de l'envoi");
        events.push(event.clone());
        let result = match event {
            ExecEvent::Done { meta } => Ok(meta),
            ExecEvent::Failed { error } => Err(error),
            ExecEvent::Cancelled => Err(CoreError::new("cancelled")),
            _ => continue,
        };
        return Outcome { id, events, result };
    }
}

fn text(engine: &HttpEngine, id: ExecId) -> String {
    String::from_utf8(engine.store().read(id, 0, u64::MAX).unwrap().unwrap()).unwrap()
}

#[test]
fn a_request_gets_its_response_and_timings() {
    let (server, engine) = (Server::start(), HttpEngine::start());
    let mut post = request("post", server.url("/echo?q=1"));
    post.headers = vec![
        Header::new("X-Test", "é"),
        Header::new("Connection", "close"),
    ];
    post.body = RequestBody::Bytes(b"bonjour".to_vec());
    post.headers[0].value = "oui".into();
    let sent = send(&engine, post);
    let meta = sent.result.unwrap();
    assert_eq!((meta.status, &*meta.version), (200, "HTTP/3"));
    assert_eq!(meta.remote_ip.as_deref(), Some("127.0.0.1"));
    assert_eq!(meta.set_cookies, [Header::new("Set-Cookie", "a=1")]);
    let t = meta.timings;
    assert!(0.0 < t.namelookup && t.namelookup <= t.connect, "{t:?}");
    assert!(
        t.connect <= t.starttransfer && t.starttransfer <= t.total,
        "{t:?}"
    );
    let names: Vec<_> = sent
        .events
        .iter()
        .filter_map(|event| match event {
            ExecEvent::Dns { .. } => Some("dns"),
            ExecEvent::Connected { .. } => Some("connected"),
            ExecEvent::Tls { .. } => Some("tls"),
            ExecEvent::Headers { .. } => Some("headers"),
            ExecEvent::Done { .. } => Some("done"),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["dns", "connected", "tls", "headers", "done"]);
    let body = text(&engine, sent.id);
    assert!(body.starts_with("POST https://localhost:"), "{body}");
    assert!(
        body.contains("x-test: oui\n") && body.ends_with("\n\nbonjour"),
        "{body}"
    );
    assert!(body.contains("content-length: 7\n") && !body.contains("connection:"));

    // La connexion ressert.
    let again = send(&engine, request("GET", server.url("/echo")));
    assert_eq!(again.result.unwrap().timings.connect, 0.0);
    assert_eq!(server.connections.load(Ordering::Relaxed), 1);
}

#[test]
fn forms_redirects_large_bodies_and_streams() {
    let (server, engine) = (Server::start(), HttpEngine::start());
    let mut form = request("POST", server.url("/echo"));
    form.body = RequestBody::Form(vec![
        FormPart {
            name: "a".into(),
            value: PartValue::Text("1".into()),
            content_type: None,
        },
        FormPart {
            name: "f".into(),
            value: PartValue::File(cert("ca.crt")),
            content_type: None,
        },
    ]);
    let sent = send(&engine, form);
    sent.result.unwrap();
    let body = text(&engine, sent.id);
    assert!(body.contains("content-type: multipart/form-data; boundary=----ufetch"));
    assert!(body.contains("name=\"a\"\r\n\r\n1\r\n--") && body.contains("filename=\"ca.crt\""));
    assert!(body.contains("BEGIN CERTIFICATE"));

    let mut moved = request("POST", server.url("/redirect"));
    moved.body = RequestBody::Bytes(b"x".to_vec());
    let sent = send(&engine, moved);
    let meta = sent.result.unwrap();
    assert_eq!(
        (meta.redirects, &*meta.url),
        (1, &*server.url("/echo?after=1"))
    );
    assert!(text(&engine, sent.id).starts_with("GET "));
    let mut looping = request("GET", server.url("/loop"));
    looping.settings.max_redirects = Some(3);
    let error = send(&engine, looping).result.unwrap_err();
    assert_eq!(error.code, "http-too-many-redirects");

    let sent = send(&engine, request("GET", server.url("/big")));
    let meta = sent.result.unwrap();
    assert!(meta.on_disk);
    assert_eq!(engine.store().len(sent.id), Some(3 * 1024 * 1024));

    let sent = send(&engine, request("GET", server.url("/sse")));
    let streamed: usize = sent
        .events
        .iter()
        .map(|event| match event {
            ExecEvent::Stream { events, .. } => events.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(streamed, 2);
}

#[test]
fn a_full_reader_pauses_the_stream() {
    let (server, engine) = (Server::start(), Arc::new(HttpEngine::start()));
    let (tx, rx) = mpsc::channel();
    let (full_tx, full_rx) = mpsc::channel();
    let mut refused = false;
    let mut seen = Vec::new();
    let id = engine.stream(
        request("GET", server.url("/sse")),
        false,
        move |event| {
            let _ = tx.send(event);
        },
        move |data| {
            if !std::mem::replace(&mut refused, true) {
                let _ = full_tx.send(Vec::new());
                return false;
            }
            seen.extend_from_slice(data);
            let _ = full_tx.send(seen.clone());
            true
        },
    );
    full_rx.recv_timeout(LIMIT).unwrap();
    assert!(full_rx.recv_timeout(Duration::from_millis(200)).is_err());
    engine.resume(id);
    let done = std::iter::from_fn(|| rx.recv_timeout(LIMIT).ok())
        .any(|event| matches!(event, ExecEvent::Done { .. }));
    assert!(done);
    assert_eq!(
        full_rx.try_iter().last().unwrap(),
        b"data: un\n\ndata: deux\n\n"
    );
}

#[test]
fn failures_are_explicit() {
    let (server, engine) = (Server::start(), HttpEngine::start());
    let code = |request| send(&engine, request).result.unwrap_err();
    let mut slow = request("GET", server.url("/slow"));
    slow.settings.timeout_ms = Some(300);
    assert_eq!(code(slow).code, "http-timeout");
    let mut unknown = request("GET", server.url("/echo"));
    unknown.ca_files.clear();
    assert_eq!(code(unknown).code, "tls-unknown-ca");
    let mut open = request("GET", server.url("/echo"));
    open.ca_files.clear();
    open.settings.verify_tls = Some(false);
    assert!(send(&engine, open).result.unwrap().tls_unverified);

    let clear = code(request("GET", "http://localhost/".into()));
    assert_eq!(
        clear,
        CoreError::new("http3-unsupported").arg("feature", "http://")
    );
    let mut proxied = request("GET", server.url("/echo"));
    proxied.settings.proxy = Some("http://127.0.0.1:1".into());
    assert_eq!(
        code(proxied),
        CoreError::new("http3-unsupported").arg("feature", "proxy")
    );
    let mut ntlm = request("GET", server.url("/echo"));
    ntlm.digest = Some(uf_exec::auth::DigestAuth {
        username: "a".into(),
        password: "b".into(),
        kind: uf_exec::auth::CurlAuthKind::Ntlm,
    });
    assert_eq!(
        code(ntlm),
        CoreError::new("http3-unsupported").arg("feature", "NTLM")
    );

    let (tx, rx) = mpsc::channel();
    let id = engine.send(request("GET", server.url("/slow")), move |event| {
        let _ = tx.send(event);
    });
    std::thread::sleep(Duration::from_millis(100));
    engine.cancel(id);
    let last = std::iter::from_fn(|| rx.recv_timeout(LIMIT).ok()).last();
    assert_eq!(last, Some(ExecEvent::Cancelled));
}

fn inspected(engine: &HttpEngine, mut request: ResolvedRequest) -> (ResponseMeta, Inspection) {
    request.inspect = Some(vec!["s3cret".into()]);
    request.headers.push(Header::new("X-Key", "s3cret"));
    let sent = send(engine, request);
    (sent.result.unwrap(), engine.inspection(sent.id).unwrap())
}

#[test]
fn inspection_shows_http2_frames_bytes_and_certificates() {
    let server = TestServer::start_https().unwrap();
    let engine = HttpEngine::start();
    let url = format!("{}/anything", server.https_url().unwrap());
    let mut post = request("POST", url.clone());
    post.settings.http_version = Some(HttpVersion::V2);
    post.body = RequestBody::Bytes(b"{\"a\":1}".to_vec());
    let (meta, seen) = inspected(&engine, post.clone());
    assert_eq!(meta.version, "HTTP/2");
    assert!(!seen.connection.reused && seen.connection.remote_port.is_some());

    // Séquence complète : réglages, requête, réponse, fin du flux.
    let frames: Vec<_> = seen
        .entries
        .iter()
        .filter(|entry| entry.kind == InspectKind::Frame)
        .map(|entry| {
            (
                entry.frame.as_deref().unwrap(),
                entry.sent.unwrap(),
                &*entry.text,
            )
        })
        .collect();
    let position = |name: &str, sent: bool, detail: &str| {
        frames
            .iter()
            .position(|(n, s, text)| *n == name && *s == sent && text.contains(detail))
            .unwrap_or_else(|| panic!("{name} {sent} {detail} : {frames:?}"))
    };
    position("SETTINGS", true, "len=");
    position("SETTINGS", false, "len=");
    position("SETTINGS", true, "ack=1");
    let steps = [
        position("HEADERS", true, "eos=0"),
        position("DATA", true, "eos=1"),
        position("HEADERS", false, "hend=1"),
        position("DATA", false, "eos=1"),
    ];
    assert!(steps.is_sorted(), "{frames:?}");

    let find = |kind: InspectKind, sent: bool| {
        seen.entries
            .iter()
            .find(|entry| entry.kind == kind && entry.sent == Some(sent))
            .unwrap()
    };
    let head = &find(InspectKind::Headers, true).text;
    assert!(head.starts_with("POST /anything HTTP/2\r\n"), "{head}");
    assert!(head.to_lowercase().contains("x-key: ***"), "{head}");
    assert_eq!(find(InspectKind::Data, true).text, "{\"a\":1}");

    let tls = seen.tls.unwrap();
    assert_eq!(tls.alpn.as_deref(), Some("h2"));
    assert!(
        tls.version.as_deref().unwrap().starts_with("TLSv1."),
        "{tls:?}"
    );
    assert!(
        tls.cipher.as_deref().unwrap().starts_with("TLS_"),
        "{tls:?}"
    );
    check_leaf(&tls.certificates[0]);

    // Réutilisée : plus de négociation, mais on sait encore à qui on parle.
    let (_, again) = inspected(&engine, post);
    assert!(again.connection.reused);
    check_leaf(&again.tls.unwrap().certificates[0]);
    let mut plain = request("GET", url);
    plain.settings.http_version = Some(HttpVersion::V1_1);
    let sent = send(&engine, plain);
    sent.result.unwrap();
    assert!(engine.inspection(sent.id).is_none());
}

/// Le certificat montré est bien celui du serveur de test.
fn check_leaf(leaf: &uf_exec::inspect::Certificate) {
    use sha2::Digest as _;
    let der = pem::parse(std::fs::read(cert("server.crt")).unwrap()).unwrap();
    let wanted: String = sha2::Sha256::digest(der.contents())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(leaf.sha256, wanted);
    assert!(
        leaf.names.iter().any(|name| name == "localhost"),
        "{leaf:?}"
    );
    assert!(leaf.not_before < leaf.not_after && leaf.issuer != leaf.subject);
}

#[test]
fn inspection_covers_http3() {
    let (server, engine) = (Server::start(), HttpEngine::start());
    let mut get = request("GET", server.url("/echo?q=1"));
    get.headers.push(Header::new("A", "b"));
    let (_, seen) = inspected(&engine, get);
    assert_eq!(seen.connection.remote_port, Some(server.address.port()));
    let tls = seen.tls.unwrap();
    assert_eq!(
        (tls.version.as_deref(), tls.alpn.as_deref()),
        (Some("TLSv1.3"), Some("h3"))
    );
    assert_eq!(tls.certificates.len(), 2);
    check_leaf(&tls.certificates[0]);
    let kinds: Vec<_> = seen.entries.iter().map(|e| (e.kind, e.sent)).collect();
    assert_eq!(
        kinds,
        [
            (InspectKind::Headers, Some(true)),
            (InspectKind::Headers, Some(false)),
            (InspectKind::Data, Some(false)),
        ]
    );
    assert!(
        seen.entries[0]
            .text
            .starts_with("GET /echo?q=1 HTTP/3\r\nHost: localhost:")
    );
    assert!(seen.entries[0].text.contains("x-key: ***\r\n"));
}

/// Serveur HTTPS dont les réponses annoncent le serveur HTTP/3.
#[test]
fn alt_svc_moves_to_http3_and_back() {
    let h3 = Server::start();
    let https = TestServer::start_https().unwrap();
    let engine = HttpEngine::start();
    let base = https.https_url().unwrap().replace("127.0.0.1", "localhost");
    let announce = |port: u16| {
        let mut post = request("POST", format!("{base}/__admin/faults"));
        post.settings.http_version = None;
        post.headers = vec![Header::new("Content-Type", "application/json")];
        let fault = format!(
            r#"{{"path":"/alt","status":200,"times":1,"headers":{{"alt-svc":"h3=\":{port}\"; ma=60"}}}}"#
        );
        post.body = RequestBody::Bytes(fault.into_bytes());
        assert_eq!(send(&engine, post).result.unwrap().status, 201);
    };
    let version = |use_alt_svc: Option<bool>| {
        let mut get = request("GET", format!("{base}/alt"));
        get.settings.http_version = None;
        get.settings.use_alt_svc = use_alt_svc;
        send(&engine, get).result.unwrap().version
    };
    announce(h3.address.port());
    assert_eq!(version(Some(true)), "HTTP/2");
    assert_eq!(version(Some(true)), "HTTP/3");
    // Sans le réglage, libcurl ; l'annonce qui suit remplace la première.
    announce(1);
    assert_eq!(version(None), "HTTP/2");
    // Le service annoncé ne répond pas : libcurl prend le relais, puis reste.
    assert_eq!(version(Some(true)), "HTTP/2");
    let start = std::time::Instant::now();
    assert_eq!(version(Some(true)), "HTTP/2");
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_large_file_waits_then_goes_to_disk() {
    let (server, engine) = (Server::start(), HttpEngine::start());
    let mut request = request("GET", server.url("/big"));
    request.reception = uf_exec::Reception {
        attended: true,
        ask_over: Some(1_000_000),
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    let mut events = std::iter::from_fn(|| rx.recv_timeout(LIMIT).ok());
    assert!(events.any(|event| matches!(event, ExecEvent::Large { .. })));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big");
    let (done, saved) = mpsc::channel();
    engine.accept(
        id,
        Some(uf_exec::Destination {
            path: path.clone(),
            done,
        }),
    );
    assert_eq!(saved.recv_timeout(LIMIT), Ok(Ok(())));
    assert!(events.any(|event| matches!(event, ExecEvent::Done { .. })));
    assert!(std::fs::read(&path).unwrap() == vec![b'a'; 3 * 1024 * 1024]);
}
