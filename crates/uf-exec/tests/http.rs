//! Moteur HTTP contre le backend de test local (`uf_testkit::TestServer`).

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};
use uf_exec::cookies::CookieJar;
use uf_exec::{
    ExecEvent, FormPart, Header, HttpEngine, PartValue, RequestBody, ResolvedRequest, ResponseMeta,
};
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::{HttpVersion, RequestDefaults};
use uf_testkit::{TestServer, ca_cert};

/// Serveur partagé : un `static` ne serait jamais détruit et laisserait `node`
/// tourner après les tests. Chaque test garde une référence ; le dernier l'arrête.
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

fn settings() -> RequestDefaults {
    RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap()
}

fn request(s: &TestServer, method: &str, path: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: format!("{}{path}", s.url()),
        headers: Vec::new(),
        body: RequestBody::None,
        settings: settings(),
        ca_file: None,
        digest: None,
        client_cert: None,
        proxy: None,
    }
}

/// Envoie et renvoie tous les événements, le dernier étant terminal.
fn send(req: ResolvedRequest) -> (u32, Vec<ExecEvent>) {
    let (tx, rx) = mpsc::channel();
    let id = engine().send(req, move |e| {
        let _ = tx.send(e);
    });
    let mut events = Vec::new();
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(20)) {
        let last = matches!(
            e,
            ExecEvent::Done { .. } | ExecEvent::Failed { .. } | ExecEvent::Cancelled
        );
        events.push(e);
        if last {
            break;
        }
    }
    (id, events)
}

fn done(req: ResolvedRequest) -> (u32, ResponseMeta, Vec<u8>) {
    let (id, events) = send(req);
    match events.last() {
        Some(ExecEvent::Done { meta }) => {
            let body = engine()
                .store()
                .read(id, 0, u64::MAX)
                .expect("body")
                .unwrap();
            (id, meta.clone(), body)
        }
        other => panic!("Done attendu : {other:?}"),
    }
}

fn json(req: ResolvedRequest) -> Value {
    let (_, meta, body) = done(req);
    assert_eq!(meta.status, 200, "{}", String::from_utf8_lossy(&body));
    serde_json::from_slice(&body).unwrap()
}

fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn error_code(req: ResolvedRequest) -> String {
    match send(req).1.pop() {
        Some(ExecEvent::Failed { error }) => error.code,
        other => panic!("Failed attendu : {other:?}"),
    }
}

fn temp_file(name: &str, data: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-exec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, data).unwrap();
    path
}

#[test]
fn get_reports_status_headers_timings_and_events() {
    let s = server();
    let mut req = request(&s, "GET", "/get?x=1");
    req.headers.push(Header::new("X-Test", "oui"));
    let (id, events) = send(req);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, ExecEvent::Headers { status: 200, .. }))
    );
    let Some(ExecEvent::Done { meta }) = events.last() else {
        panic!("{events:?}")
    };
    assert_eq!(meta.version, "HTTP/1.1");
    assert!(meta.timings.total > 0.0);
    assert!(meta.timings.total >= meta.timings.starttransfer);
    assert_eq!(meta.remote_ip.as_deref(), Some("127.0.0.1"));
    let body = engine().store().read(id, 0, u64::MAX).unwrap().unwrap();
    let echo: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(echo["headers"]["x-test"], "oui");
    assert_eq!(echo["query"]["x"], "1");
    assert!(echo["headers"].get("expect").is_none());
}

#[test]
fn custom_methods_and_head() {
    let s = server();
    let echo = json(request(&s, "PURGE", "/anything"));
    assert_eq!(echo["method"], "PURGE");
    let (_, meta, body) = done(request(&s, "HEAD", "/get"));
    assert_eq!(meta.status, 200);
    assert!(body.is_empty());
}

#[test]
fn raw_json_body_arrives_intact() {
    let s = server();
    let data = br#"{"name":"\u00e9t\u00e9","n":[1,2,3]}"#.to_vec();
    let mut req = request(&s, "POST", "/post");
    req.headers
        .push(Header::new("Content-Type", "application/json"));
    req.body = RequestBody::Bytes(data.clone());
    let echo = json(req);
    assert_eq!(echo["content"]["kind"], "json");
    assert_eq!(echo["content"]["sha256"], sha(&data));
    assert_eq!(echo["content"]["json"]["name"], "été");
}

#[test]
fn raw_body_with_get_keeps_the_method() {
    let s = server();
    let mut req = request(&s, "GET", "/anything");
    req.headers.push(Header::new("Content-Type", "text/plain"));
    req.body = RequestBody::Bytes(b"corps".to_vec());
    let echo = json(req);
    assert_eq!(echo["method"], "GET");
    assert_eq!(echo["body"], "corps");
}

#[test]
fn urlencoded_body_arrives_intact() {
    let s = server();
    let mut req = request(&s, "PUT", "/put");
    req.headers.push(Header::new(
        "Content-Type",
        "application/x-www-form-urlencoded",
    ));
    req.body = RequestBody::Bytes(b"a=1&b=%C3%A9+%26".to_vec());
    let echo = json(req);
    assert_eq!(echo["content"]["fields"][1]["value"], "é &");
}

#[test]
fn binary_body_is_streamed_from_file() {
    let s = server();
    let data: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let path = temp_file("binary.bin", &data);
    let mut req = request(&s, "PATCH", "/patch");
    req.headers
        .push(Header::new("Content-Type", "application/octet-stream"));
    req.body = RequestBody::File(path);
    let echo = json(req);
    assert_eq!(echo["content"]["size"], data.len());
    assert_eq!(echo["content"]["sha256"], sha(&data));
}

#[test]
fn form_data_fields_and_files_arrive_intact() {
    let s = server();
    let file = vec![0u8, 1, 2, 255, 13, 10, 45, 45, 0];
    let path = temp_file("avatar.png", &file);
    let mut req = request(&s, "POST", "/post");
    req.body = RequestBody::Form(vec![
        FormPart {
            name: "label".into(),
            value: PartValue::Text("profil".into()),
            content_type: None,
        },
        FormPart {
            name: "avatar".into(),
            value: PartValue::File(path),
            content_type: Some("image/png".into()),
        },
    ]);
    let echo = json(req);
    let fields = &echo["content"]["fields"];
    assert_eq!(fields[0]["value"], "profil");
    assert_eq!(fields[1]["filename"], "avatar.png");
    assert_eq!(fields[1]["contentType"], "image/png");
    assert_eq!(fields[1]["sha256"], sha(&file));
}

#[test]
fn missing_body_file_fails_before_sending() {
    let s = server();
    let mut req = request(&s, "POST", "/post");
    req.body = RequestBody::File(PathBuf::from("does-not-exist.bin"));
    assert_eq!(error_code(req), "http-body-file");
}

#[test]
fn redirects_are_followed_or_not() {
    let s = server();
    let (_, meta, _) = done(request(&s, "GET", "/redirect/3"));
    assert_eq!(meta.status, 200);
    assert_eq!(meta.redirects, 3);
    assert!(meta.url.ends_with("/get"));

    let mut req = request(&s, "GET", "/redirect/2");
    req.settings.follow_redirects = Some(false);
    let (_, meta, _) = done(req);
    assert_eq!(meta.status, 302);
    assert!(
        meta.headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("location"))
    );

    let mut req = request(&s, "GET", "/redirect/5");
    req.settings.max_redirects = Some(2);
    assert_eq!(error_code(req), "http-too-many-redirects");
}

#[test]
fn post_becomes_get_after_302_unless_kept() {
    let s = server();
    let mut req = request(&s, "POST", "/redirect-to?url=/anything&status=302");
    req.body = RequestBody::Bytes(b"x".to_vec());
    assert_eq!(json(req)["method"], "GET");
    let mut req = request(&s, "POST", "/redirect-to?url=/anything&status=302");
    req.body = RequestBody::Bytes(b"x".to_vec());
    req.settings.keep_method_on_redirect = Some(true);
    assert_eq!(json(req)["method"], "POST");
}

#[test]
fn timeout_and_connection_errors_have_codes() {
    let s = server();
    let mut req = request(&s, "GET", "/delay/3000");
    req.settings.timeout_ms = Some(200);
    assert_eq!(error_code(req), "http-timeout");
    let mut req = request(&s, "GET", "/");
    req.url = "http://127.0.0.1:1/".into();
    assert_eq!(error_code(req), "http-connect");
    let mut req = request(&s, "GET", "/");
    req.url = "http://does-not-exist.invalid/".into();
    assert_eq!(error_code(req), "http-dns");
}

#[test]
fn cancel_interrupts_a_drip_immediately() {
    let s = server();
    let (tx, rx) = mpsc::channel();
    let id = engine().send(
        request(&s, "GET", "/drip?bytes=100&duration=10000"),
        move |e| {
            let _ = tx.send(e);
        },
    );
    // Attendre que la réponse ait commencé.
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            ExecEvent::Headers { .. } => break,
            ExecEvent::Done { .. } | ExecEvent::Failed { .. } => panic!("terminé trop tôt"),
            _ => {}
        }
    }
    let start = Instant::now();
    engine().cancel(id);
    loop {
        if let ExecEvent::Cancelled = rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            break;
        }
    }
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_millis(100), "{elapsed:?}");
}

#[test]
fn concurrent_sends_do_not_block_each_other() {
    let s = server();
    let (tx, rx) = mpsc::channel();
    engine().send(request(&s, "GET", "/delay/1500"), {
        let tx = tx.clone();
        move |e| {
            if matches!(e, ExecEvent::Done { .. }) {
                let _ = tx.send("slow");
            }
        }
    });
    engine().send(request(&s, "GET", "/get"), move |e| {
        if matches!(e, ExecEvent::Done { .. }) {
            let _ = tx.send("fast");
        }
    });
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "fast");
}

#[test]
fn large_bodies_go_to_disk_and_read_by_range() {
    let s = server();
    let mut req = request(&s, "GET", "/bytes/3000000?seed=1");
    req.settings.max_response_in_memory_mb = Some(1);
    let (id, meta, body) = done(req);
    assert!(meta.on_disk);
    assert_eq!(meta.size, 3_000_000.0);
    assert_eq!(body.len(), 3_000_000);
    let part = engine().store().read(id, 1_000, 10).unwrap().unwrap();
    assert_eq!(part, body[1_000..1_010]);
}

#[test]
fn https_negotiates_http2_with_the_test_ca() {
    let s = server();
    let base = s.https_url().expect("https");
    let mut req = request(&s, "GET", "/get");
    req.url = format!("{base}/get");
    req.ca_file = Some(ca_cert());
    let (_, events) = send(req.clone());
    assert!(events.iter().any(|e| matches!(e, ExecEvent::Tls { .. })));
    let Some(ExecEvent::Done { meta }) = events.last() else {
        panic!("{events:?}")
    };
    assert_eq!(meta.version, "HTTP/2");

    req.settings.http_version = Some(HttpVersion::V1_1);
    let (_, meta, _) = done(req.clone());
    assert_eq!(meta.version, "HTTP/1.1");

    // Sans la CA de test : erreur TLS, sauf vérification désactivée.
    req.ca_file = None;
    assert_eq!(error_code(req.clone()), "http-tls");
    req.settings.verify_tls = Some(false);
    assert_eq!(done(req).1.status, 200);
}

#[test]
fn soap_envelope_is_accepted() {
    let s = server();
    let mut req = request(&s, "POST", "/soap/raw");
    req.headers
        .push(Header::new("Content-Type", "text/xml; charset=utf-8"));
    req.headers.push(Header::new("SOAPAction", "\"urn:Echo\""));
    req.body = RequestBody::Bytes(
        br#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body/></soap:Envelope>"#
            .to_vec(),
    );
    let (_, meta, body) = done(req);
    assert_eq!(meta.status, 200, "{}", String::from_utf8_lossy(&body));
    assert!(String::from_utf8_lossy(&body).contains("urn:Echo"));
}
#[test]
fn auth_schemes_work_against_the_test_server() {
    use uf_exec::auth::{AuthContext, apply_auth};
    use uf_model::collection::{ApiKeyIn, AuthConfig};

    let s = server();
    let status = |path: &str, config: &AuthConfig| {
        let mut req = request(&s, "GET", path);
        apply_auth(&mut req, config, &AuthContext::default()).unwrap();
        done(req).1.status
    };
    let basic = AuthConfig::Basic {
        username: "demo".into(),
        password: "demo".into(),
    };
    assert_eq!(status("/basic-auth/demo/demo", &basic), 200);
    let wrong = AuthConfig::Basic {
        username: "demo".into(),
        password: "faux".into(),
    };
    assert_eq!(status("/basic-auth/demo/demo", &wrong), 401);
    assert_eq!(status("/basic-auth/demo/demo", &AuthConfig::None), 401);

    let bearer = AuthConfig::Bearer {
        token: "test-token".into(),
        prefix: None,
    };
    assert_eq!(status("/bearer", &bearer), 200);
    let prefixed = AuthConfig::Bearer {
        token: "test-token".into(),
        prefix: Some("Token".into()),
    };
    assert_eq!(status("/bearer", &prefixed), 401);
    let bad_bearer = AuthConfig::Bearer {
        token: "faux".into(),
        prefix: None,
    };
    assert_eq!(status("/bearer", &bad_bearer), 401);

    let api_header = AuthConfig::ApiKey {
        key: "X-Api-Key".into(),
        value: "test-api-key".into(),
        place: ApiKeyIn::Header,
    };
    assert_eq!(status("/api-key", &api_header), 200);
    let api_query = AuthConfig::ApiKey {
        key: "api_key".into(),
        value: "test-api-key".into(),
        place: ApiKeyIn::Query,
    };
    assert_eq!(status("/api-key", &api_query), 200);
    let api_bad = AuthConfig::ApiKey {
        key: "X-Api-Key".into(),
        value: "fausse".into(),
        place: ApiKeyIn::Header,
    };
    assert_eq!(status("/api-key", &api_bad), 401);

    let digest = AuthConfig::Digest {
        username: "demo".into(),
        password: "demo".into(),
    };
    assert_eq!(status("/digest-auth/demo/demo", &digest), 200);
    let digest_wrong = AuthConfig::Digest {
        username: "demo".into(),
        password: "faux".into(),
    };
    assert_eq!(status("/digest-auth/demo/demo", &digest_wrong), 401);
}
#[test]
fn compressed_response_bodies_are_decoded() {
    let s = server();
    for (path, encoding) in [("/gzip", "test"), ("/deflate", "test"), ("/brotli", "test")] {
        let req = request(&s, "GET", path);
        let (_, meta, body) = done(req);
        assert_eq!(meta.status, 200, "{path}");
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["encoding"], encoding, "{path}");
        assert_eq!(value["ok"], true, "{path}");
        // Le body exposé est décompressé par libcurl (taille du contenu clair).
        assert!(meta.size >= body.len() as f64);
    }
}
#[test]
fn set_cookie_from_redirect_is_collected_and_sent_back() {
    let s = server();
    let (_, meta, _) = done(request(&s, "GET", "/cookies/set?session=abc"));
    assert!(
        meta.set_cookies
            .iter()
            .any(|h| h.value.starts_with("session=abc")),
        "{:?}",
        meta.set_cookies
    );
    let mut jar = CookieJar::new();
    let values: Vec<String> = meta.set_cookies.iter().map(|h| h.value.clone()).collect();
    jar.ingest(&meta.url, &values);
    let cookie = jar.header_for(&meta.url).expect("cookie du jar");
    assert!(cookie.contains("session=abc"));
    let other_host = meta.url.replacen("127.0.0.1", "localhost", 1);
    assert!(jar.header_for(&other_host).is_none());
    let mut next = request(&s, "GET", "/cookies");
    next.headers.push(Header::new("Cookie", cookie));
    let (_, _, body) = done(next);
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["cookies"]["session"], "abc");
}

#[test]
fn libcurl_build_has_ntlm_and_spnego() {
    let version = curl::Version::get();
    println!(
        "libcurl {} NTLM={} SPNEGO={} GSSNEGOTIATE={} SSPI={}",
        version.version(),
        version.feature_ntlm(),
        version.feature_spnego(),
        version.feature_gss_negotiate(),
        version.feature_sspi()
    );
    assert!(version.feature_ntlm(), "NTLM absent de libcurl");
}

/// Negotiate contre un vrai serveur Windows (`HttpListener`), avec la session
/// ouverte : ni mot de passe ni fenêtre. À lancer à la main : sans identifiants
/// réutilisables (compte Microsoft, connexion sans mot de passe), Windows répond
/// `SEC_E_NO_CREDENTIALS`, au `curl.exe` du système comme à nous.
#[cfg(windows)]
#[test]
#[ignore = "exige une session Windows qui fournit ses identifiants à SSPI"]
fn negotiate_uses_the_windows_session() {
    use std::io::{BufRead, BufReader};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .unwrap()
        .port();
    // Une poignée de main Negotiate finit par une seule requête authentifiée.
    let script = format!(
        "$l = New-Object Net.HttpListener; $l.Prefixes.Add('http://localhost:{port}/'); \
         $l.AuthenticationSchemes = 'Negotiate'; $l.Start(); 'ready'; \
         $c = $l.GetContext(); $b = [Text.Encoding]::UTF8.GetBytes(\
         \"$($c.User.Identity.IsAuthenticated) $($c.User.Identity.Name)\"); \
         $c.Response.OutputStream.Write($b, 0, $b.Length); $c.Response.Close(); $l.Stop()"
    );
    let mut listener = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdout(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(listener.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready.trim(), "ready");

    let (_, events) = send(ResolvedRequest {
        method: "GET".into(),
        url: format!("http://localhost:{port}/"),
        headers: Vec::new(),
        body: RequestBody::None,
        settings: settings(),
        ca_file: None,
        digest: Some(uf_exec::auth::DigestAuth {
            username: String::new(),
            password: String::new(),
            kind: uf_exec::auth::CurlAuthKind::Negotiate,
        }),
        client_cert: None,
        proxy: None,
    });
    let _ = listener.kill();
    let _ = listener.wait();
    let Some(ExecEvent::Done { meta }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(meta.status, 200, "{meta:?}");
}
