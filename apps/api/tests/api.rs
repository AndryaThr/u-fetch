//! Le serveur entier, du routeur à la base : parcours normal et attaques.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use u_fetch_api::config::Config;
use u_fetch_api::state::{Shared, Site};
use u_fetch_api::{account, crypto, db, retention, seed, server};
use uf_model::feedback::proof_holds;

const ORIGIN: &str = "https://u-fetch.example";
const EMAIL: &str = "admin@example.com";
const PASSWORD: &str = "un long mot de passe";
const START: i64 = 1_800_000_000;
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0) Chrome/140 Safari/537";

struct Server {
    site: Shared,
    app: Router,
    clock: Arc<AtomicI64>,
    _dir: tempfile::TempDir,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }

    fn error(&self) -> String {
        self.json()["error"].as_str().unwrap_or_default().to_owned()
    }
}

/// Session d'administration : cookie et jeton contre les demandes forgées.
#[derive(Clone)]
struct Admin {
    cookie: String,
    csrf: String,
}

impl Server {
    fn new() -> Self {
        Self::with(500)
    }

    fn with(max_mb: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let versions = dir.path().join("versions.json");
        std::fs::write(
            &versions,
            json!({"releases": [{"version": "0.1.0", "channel": "stable", "date": "2026-12-01",
                "files": [{"name": "u-fetch.exe", "system": "windows", "kind": "installer",
                           "size": 1, "sha256": "00"}]}]})
            .to_string(),
        )
        .unwrap();
        let clock = Arc::new(AtomicI64::new(START));
        let hands = clock.clone();
        let site = Site::with_clock(
            Config {
                origin: ORIGIN.into(),
                data: dir.path().join("data"),
                addr: "127.0.0.1:0".parse().unwrap(),
                secret: "0123456789abcdefghijklmnopqrstuv".into(),
                versions,
                max_bytes: max_mb * 1024 * 1024,
            },
            Box::new(move || hands.load(Ordering::SeqCst)),
        )
        .unwrap();
        Self {
            app: server::router(site.clone()),
            site,
            clock,
            _dir: dir,
        }
    }

    fn pass(&self, seconds: i64) {
        self.clock.fetch_add(seconds, Ordering::SeqCst);
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: impl Into<Body>,
    ) -> Answer {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut request = request.body(body.into()).unwrap();
        let peer: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        request.extensions_mut().insert(ConnectInfo(peer));
        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.unwrap();
        Answer {
            status: parts.status,
            headers: parts.headers,
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    async fn get(&self, path: &str) -> Answer {
        self.call(Method::GET, path, &[("user-agent", AGENT)], "")
            .await
    }

    /// Feedback valide, défi résolu ; `change` abîme ce que le test veut.
    async fn post(&self, ip: &str, change: Value) -> Answer {
        let challenge = self
            .call(
                Method::GET,
                "/api/feedback/challenge",
                &[("x-forwarded-for", ip)],
                "",
            )
            .await
            .json()["challenge"]
            .as_str()
            .unwrap()
            .to_owned();
        let answer = (0u32..)
            .find(|n| proof_holds(&Sha256::digest(format!("{challenge}.{n}"))))
            .unwrap();
        let mut body = json!({
            "kind": "bug", "title": "Un titre", "message": "Un message", "steps": "1. Ouvrir",
            "source": "desktop", "challenge": challenge, "answer": answer, "elapsed": 10_000,
        });
        for (key, value) in change.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.call(
            Method::POST,
            "/api/feedback",
            &[("x-forwarded-for", ip)],
            body.to_string(),
        )
        .await
    }

    async fn ticket(&self, ip: &str, change: Value) -> String {
        let answer = self.post(ip, change).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
        answer.json()["ticket"].as_str().unwrap().to_owned()
    }

    async fn account(&self, second_factor: bool) -> Option<account::SecondFactor> {
        let secret = self.site.config.secret.clone();
        self.site
            .db(move |conn| account::set(conn, &secret, EMAIL, PASSWORD, second_factor))
            .await
            .unwrap()
    }

    async fn try_login(&self, ip: &str, email: &str, password: &str, code: &str) -> Answer {
        self.call(
            Method::POST,
            "/api/admin/login",
            &[("origin", ORIGIN), ("x-forwarded-for", ip)],
            json!({"email": email, "password": password, "code": code}).to_string(),
        )
        .await
    }

    async fn login(&self) -> Admin {
        let answer = self.try_login("198.51.100.1", EMAIL, PASSWORD, "").await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
        let cookie = answer.headers["set-cookie"].to_str().unwrap();
        for part in ["Secure", "HttpOnly", "SameSite=Strict", "Path=/api/admin"] {
            assert!(cookie.contains(part), "{cookie}");
        }
        Admin {
            cookie: cookie.split(';').next().unwrap().to_owned(),
            csrf: answer.json()["csrf"].as_str().unwrap().to_owned(),
        }
    }

    async fn admin_get(&self, admin: &Admin, path: &str) -> Answer {
        self.call(
            Method::GET,
            &format!("/api/admin{path}"),
            &[("cookie", &admin.cookie)],
            "",
        )
        .await
    }

    async fn admin_post(&self, admin: &Admin, path: &str, body: Value) -> Answer {
        self.call(
            Method::POST,
            &format!("/api/admin{path}"),
            &[
                ("cookie", &admin.cookie),
                ("origin", ORIGIN),
                ("x-csrf", &admin.csrf),
            ],
            body.to_string(),
        )
        .await
    }

    async fn count(&self, sql: &'static str) -> i64 {
        self.site
            .db(move |conn| Ok(conn.query_row(sql, [], |row| row.get(0))?))
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn a_feedback_is_received_sorted_and_deleted() {
    let server = Server::new();
    server.account(false).await;
    let admin = server.login().await;
    let technical = json!({"version": "0.1.0", "system": "Windows", "language": "fr"});
    let first = server
        .ticket(
            "203.0.113.1",
            json!({"email": "a@example.com", "technical": technical}),
        )
        .await;
    server.pass(60);
    let second = server
        .ticket(
            "203.0.113.2",
            json!({"kind": "remark", "title": "Merci", "steps": "ignoré"}),
        )
        .await;

    let list = server.admin_get(&admin, "/feedback").await.json();
    assert_eq!(list["total"], 2);
    assert_eq!(list["items"][0]["ticket"], second.as_str());
    assert_eq!(list["versions"], json!(["0.1.0"]));
    for (query, expected) in [
        ("kind=bug", vec![&first]),
        ("status=done", vec![]),
        ("version=0.1.0&system=Windows", vec![&first]),
        ("search=merci", vec![&second]),
        ("search=%25", vec![]),
        ("oldest=true", vec![&first, &second]),
        ("page=1", vec![]),
    ] {
        let list = server
            .admin_get(&admin, &format!("/feedback?{query}"))
            .await
            .json();
        let found: Vec<_> = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["ticket"].clone())
            .collect();
        assert_eq!(json!(found), json!(expected), "{query}");
    }

    let detail = server
        .admin_get(&admin, &format!("/feedback/{second}"))
        .await
        .json();
    assert_eq!(detail["steps"], "", "les étapes sont réservées aux bugs");

    let to_itself = json!({"tickets": [first], "status": "duplicate", "duplicateOf": first});
    let answer = server
        .admin_post(&admin, "/feedback/update", to_itself)
        .await;
    assert_eq!(answer.error(), "original");
    for body in [
        json!({"tickets": [first, second], "status": "todo"}),
        json!({"tickets": [first], "note": "à revoir"}),
        json!({"tickets": [second], "status": "duplicate", "duplicateOf": first}),
    ] {
        let answer = server.admin_post(&admin, "/feedback/update", body).await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT, "{}", answer.text);
    }
    let detail = server
        .admin_get(&admin, &format!("/feedback/{first}"))
        .await
        .json();
    assert_eq!(
        (&detail["status"], &detail["note"]),
        (&json!("todo"), &json!("à revoir"))
    );
    assert_eq!(detail["duplicates"], json!([second]));
    let detail = server
        .admin_get(&admin, &format!("/feedback/{second}"))
        .await
        .json();
    assert_eq!(detail["history"].as_array().unwrap().len(), 2);

    let one = server
        .admin_post(&admin, "/feedback/delete", json!({"tickets": [first]}))
        .await;
    assert_eq!(one.status, StatusCode::NO_CONTENT);
    let gone = server
        .admin_get(&admin, &format!("/feedback/{first}"))
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    let actions = server.admin_get(&admin, "/audit").await.json();
    let actions: Vec<_> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["action"].clone())
        .collect();
    assert_eq!(
        json!(actions),
        json!(["delete", "update", "update", "update", "login"])
    );
}

#[tokio::test]
async fn bulk_deletion_and_exports_ask_for_the_password_again() {
    let server = Server::new();
    server.account(false).await;
    let admin = server.login().await;
    let first = server
        .ticket(
            "203.0.113.1",
            json!({"title": "=HYPERLINK(\"http://evil\")", "message": "<img src=x>"}),
        )
        .await;
    let second = server.ticket("203.0.113.1", json!({"title": "Deux"})).await;
    let export =
        |password: &str, csv: bool| json!({"filter": {}, "csv": csv, "password": password});
    let refused = server
        .admin_post(&admin, "/feedback/export", export("faux", true))
        .await;
    assert_eq!(refused.error(), "password");
    let csv = server
        .admin_post(&admin, "/feedback/export", export(PASSWORD, true))
        .await;
    assert!(
        csv.text.contains("\"'=HYPERLINK(\"\"http://evil\"\")\""),
        "{}",
        csv.text
    );
    assert!(
        csv.headers["content-disposition"]
            .to_str()
            .unwrap()
            .contains("attachment")
    );
    let json = server
        .admin_post(&admin, "/feedback/export", export(PASSWORD, false))
        .await;
    assert_eq!(json.json().as_array().unwrap().len(), 2);
    let both = |password: &str| json!({"tickets": [first, second], "password": password});
    let refused = server
        .admin_post(&admin, "/feedback/delete", both(""))
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    server
        .admin_post(&admin, "/feedback/delete", both(PASSWORD))
        .await;
    assert_eq!(server.count("SELECT count(*) FROM feedback").await, 0);
}

#[tokio::test]
async fn robots_and_malformed_feedback_are_refused() {
    let server = Server::new();
    let cases = [
        (json!({"website": "http://spam"}), "robot"),
        (json!({"elapsed": 200}), "robot"),
        (json!({"title": "  "}), "empty"),
        (json!({"title": "x".repeat(121)}), "too-long"),
        (json!({"message": "x".repeat(5_001)}), "too-long"),
        (json!({"email": "pas un e-mail"}), "email"),
        (json!({"kind": "autre chose"}), "invalid"),
        (json!({"challenge": "1.2.3"}), "challenge"),
    ];
    for (index, (change, error)) in cases.into_iter().enumerate() {
        let answer = server.post(&format!("203.0.113.{index}"), change).await;
        assert_eq!(answer.error(), error);
    }
    let huge = server
        .call(Method::POST, "/api/feedback", &[], "x".repeat(10_000_000))
        .await;
    assert_eq!(huge.status, StatusCode::PAYLOAD_TOO_LARGE);
    let elsewhere = server
        .call(
            Method::POST,
            "/api/feedback",
            &[("origin", "https://evil.example")],
            "{}",
        )
        .await;
    assert_eq!(elsewhere.status, StatusCode::FORBIDDEN);
    assert_eq!(server.count("SELECT count(*) FROM feedback").await, 0);

    server.ticket("198.51.100.9", json!({})).await;
    let again = server
        .post("198.51.100.8", json!({"title": "un  TITRE"}))
        .await;
    assert_eq!(again.error(), "already-received");
}

#[tokio::test]
async fn a_challenge_serves_once_and_expires() {
    let server = Server::new();
    let challenge = server.get("/api/feedback/challenge").await.json()["challenge"]
        .as_str()
        .unwrap()
        .to_owned();
    let answer = (0u32..)
        .find(|n| proof_holds(&Sha256::digest(format!("{challenge}.{n}"))))
        .unwrap();
    let reuse = |title: &str| json!({"title": title, "challenge": challenge, "answer": answer});
    server.ticket("203.0.113.1", reuse("Un")).await;
    let replayed = server.post("203.0.113.2", reuse("Deux")).await;
    assert_eq!(replayed.error(), "challenge");
    let unsolved = server
        .post("203.0.113.3", json!({"answer": 0, "title": "Trois"}))
        .await;
    assert_eq!(unsolved.error(), "challenge");
    server.pass(700);
    let late = server.post("203.0.113.4", reuse("Quatre")).await;
    assert_eq!(late.error(), "challenge");
}

#[tokio::test]
async fn a_burst_is_stopped_and_a_forged_address_does_not_help() {
    let server = Server::new();
    for index in 0..5 {
        server
            .ticket("203.0.113.1", json!({"title": format!("n° {index}")}))
            .await;
    }
    let stopped = server.post("203.0.113.1", json!({"title": "encore"})).await;
    assert_eq!(stopped.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(stopped.headers["retry-after"], "3600");
    // Le serveur web ajoute la vraie adresse à la fin de ce que le client prétend.
    let forged = server
        .post("9.9.9.9, 203.0.113.1", json!({"title": "ruse"}))
        .await;
    assert_eq!(forged.status, StatusCode::TOO_MANY_REQUESTS);
    server.pass(3_600);
    server
        .ticket("203.0.113.1", json!({"title": "plus tard"}))
        .await;
}

#[tokio::test]
async fn a_full_database_refuses_visitors_but_not_the_administrator() {
    let server = Server::with(0);
    server.account(false).await;
    let answer = server.post("203.0.113.1", json!({})).await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(answer.headers.contains_key("retry-after"));
    let admin = server.login().await;
    assert_eq!(
        server.admin_get(&admin, "/feedback").await.status,
        StatusCode::OK
    );
}

const ADMIN_ROUTES: [(Method, &str); 11] = [
    (Method::GET, "/session"),
    (Method::POST, "/logout"),
    (Method::POST, "/logout-all"),
    (Method::GET, "/feedback"),
    (Method::GET, "/feedback/UF-AAAA-AAAA"),
    (Method::POST, "/feedback/update"),
    (Method::POST, "/feedback/delete"),
    (Method::POST, "/feedback/export"),
    (Method::GET, "/dashboard?from=1&to=2"),
    (Method::GET, "/downloads?from=1&to=2"),
    (Method::GET, "/audit"),
];

#[tokio::test]
async fn every_admin_route_needs_a_session_and_every_change_a_token() {
    let server = Server::new();
    server.account(false).await;
    let source = include_str!("../src/server.rs");
    let nested = source.split("let admin = Router::new()").nth(1).unwrap();
    let nested = nested.split(".route_layer").next().unwrap();
    assert_eq!(nested.matches(".route(").count(), ADMIN_ROUTES.len());

    let admin = server.login().await;
    for (method, path) in ADMIN_ROUTES {
        let path = format!("/api/admin{path}");
        for cookie in ["", "u-fetch-admin=", "u-fetch-admin=0000"] {
            let headers = [
                ("cookie", cookie),
                ("origin", ORIGIN),
                ("x-csrf", &admin.csrf),
            ];
            let answer = server.call(method.clone(), &path, &headers, "{}").await;
            assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{method} {path}");
            assert_eq!(answer.headers["cache-control"], "no-store");
        }
        if method == Method::GET {
            continue;
        }
        for (origin, csrf) in [
            ("https://evil.example", admin.csrf.as_str()),
            (ORIGIN, ""),
            (ORIGIN, "0000"),
        ] {
            let headers = [
                ("cookie", admin.cookie.as_str()),
                ("origin", origin),
                ("x-csrf", csrf),
            ];
            let answer = server.call(method.clone(), &path, &headers, "{}").await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {path}");
        }
        let headers = [
            ("cookie", admin.cookie.as_str()),
            ("x-csrf", admin.csrf.as_str()),
        ];
        let answer = server.call(method.clone(), &path, &headers, "{}").await;
        assert_eq!(
            answer.status,
            StatusCode::FORBIDDEN,
            "sans origine : {method} {path}"
        );
    }
    assert_eq!(
        server.admin_get(&admin, "/session").await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_session_ends_and_a_stolen_one_can_be_closed() {
    let server = Server::new();
    server.account(false).await;
    let open = async |admin: &Admin| {
        server
            .admin_get(admin, "/session")
            .await
            .status
            .is_success()
    };
    let admin = server.login().await;
    server.pass(29 * 60);
    assert!(open(&admin).await);
    server.pass(29 * 60);
    assert!(open(&admin).await);
    server.pass(31 * 60);
    assert!(!open(&admin).await, "30 minutes sans activité");

    let admin = server.login().await;
    for _ in 0..36 {
        server.pass(20 * 60);
        let _ = open(&admin).await;
    }
    assert!(!open(&admin).await, "12 heures au plus");

    let (mine, stolen) = (server.login().await, server.login().await);
    server.admin_post(&mine, "/logout", json!({})).await;
    assert!(!open(&mine).await && open(&stolen).await);
    let mine = server.login().await;
    server.admin_post(&mine, "/logout-all", json!({})).await;
    assert!(!open(&stolen).await && !open(&mine).await);
    let kept = server
        .count("SELECT count(*) FROM sessions WHERE length(token_hash) <> 64")
        .await;
    assert_eq!(kept, 0);
}

#[tokio::test]
async fn login_failures_look_alike_and_slow_down() {
    let server = Server::new();
    let missing = server.try_login("203.0.113.1", EMAIL, PASSWORD, "").await;
    let factor = server.account(true).await.unwrap();
    let mut answers = vec![missing];
    answers.push(
        server
            .try_login("203.0.113.1", "autre@example.com", PASSWORD, "")
            .await,
    );
    answers.push(
        server
            .try_login("203.0.113.1", EMAIL, "un autre mot de passe", "")
            .await,
    );
    answers.push(
        server
            .try_login("203.0.113.1", EMAIL, PASSWORD, "000000")
            .await,
    );
    for answer in &answers {
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        assert_eq!(answer.text, answers[0].text);
    }
    server
        .try_login("203.0.113.1", EMAIL, "encore faux", "")
        .await;
    let waiting = server.try_login("203.0.113.1", EMAIL, PASSWORD, "").await;
    assert_eq!(waiting.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(waiting.headers["retry-after"], "5");
    server.pass(5);
    let good = server
        .try_login("203.0.113.1", EMAIL, PASSWORD, &factor.recovery[0])
        .await;
    assert_eq!(good.status, StatusCode::OK);
    let spent = server
        .try_login("203.0.113.1", EMAIL, PASSWORD, &factor.recovery[0])
        .await;
    assert_eq!(
        spent.status,
        StatusCode::UNAUTHORIZED,
        "un code de secours sert une fois"
    );

    let key = data_encoding::BASE32_NOPAD
        .decode(factor.key.as_bytes())
        .unwrap();
    let code = crypto::totp(&key, server.site.now() / 30);
    let good = server
        .try_login("203.0.113.1", EMAIL, PASSWORD, &code)
        .await;
    assert_eq!(good.status, StatusCode::OK);
    let replayed = server
        .try_login("203.0.113.1", EMAIL, PASSWORD, &code)
        .await;
    assert_eq!(replayed.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn simultaneous_logins_get_no_extra_guesses() {
    let server = Arc::new(Server::new());
    server.account(false).await;
    let tries: Vec<_> = (0..12)
        .map(|_| {
            let server = server.clone();
            tokio::spawn(async move {
                server
                    .try_login("203.0.113.1", EMAIL, "faux faux faux faux", "")
                    .await
                    .status
            })
        })
        .collect();
    let mut judged = 0;
    for answer in tries {
        judged += usize::from(answer.await.unwrap() == StatusCode::UNAUTHORIZED);
    }
    assert_eq!(judged, 5);
}

async fn view(server: &Server, ip: &str, extra: &[(&str, &str)], body: Value) -> StatusCode {
    let mut headers = vec![
        ("origin", ORIGIN),
        ("x-forwarded-for", ip),
        ("user-agent", AGENT),
    ];
    headers.extend_from_slice(extra);
    server
        .call(Method::POST, "/api/view", &headers, body.to_string())
        .await
        .status
}

#[tokio::test]
async fn the_dashboard_counts_pages_and_downloads() {
    let server = Server::new();
    server.account(false).await;
    let page = json!({"page": "/docs/", "referrer": "news.example", "language": "fr-FR"});
    view(&server, "203.0.113.1", &[], page.clone()).await;
    view(&server, "203.0.113.1", &[], page.clone()).await;
    view(&server, "203.0.113.2", &[], page.clone()).await;
    view(
        &server,
        "203.0.113.2",
        &[],
        json!({"page": "/", "open": true}),
    )
    .await;
    for ignored in [("dnt", "1"), ("sec-gpc", "1")] {
        view(&server, "203.0.113.3", &[ignored], page.clone()).await;
    }
    assert_eq!(
        view(&server, "203.0.113.4", &[], json!({"page": "/app/"})).await,
        StatusCode::BAD_REQUEST
    );

    let path = "/api/download/0.1.0/u-fetch.exe";
    let answer = server.get(path).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(answer.headers["location"], "/downloads/0.1.0/u-fetch.exe");
    server.get(path).await;
    for header in [
        ("range", "bytes=500-"),
        ("dnt", "1"),
        ("user-agent", "Googlebot/2.1"),
    ] {
        let headers = [header, ("x-forwarded-for", "203.0.113.9")];
        let answer = server.call(Method::GET, path, &headers, "").await;
        assert_eq!(answer.status, StatusCode::FOUND, "{header:?}");
    }
    for refused in [
        "0.1.0/autre.exe",
        "9.9.9/u-fetch.exe",
        "0.1.0/https:%2F%2Fevil.example",
    ] {
        let answer = server.get(&format!("/api/download/{refused}")).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{refused}");
    }

    let admin = server.login().await;
    let day = START / 86_400;
    let board = server
        .admin_get(&admin, &format!("/dashboard?from={}&to={day}", day - 6))
        .await
        .json();
    assert_eq!(
        board["current"],
        json!({"views": 3, "visitors": 2, "downloads": 1, "openApp": 1, "feedback": 0})
    );
    assert_eq!(board["days"]["views"], json!([0, 0, 0, 0, 0, 0, 3]));
    assert_eq!(
        board["splits"]["page"],
        json!([{"key": "/docs/", "count": 3}])
    );
    assert_eq!(
        board["splits"]["download-system"],
        json!([{"key": "windows", "count": 1}])
    );
    let next = server
        .admin_get(
            &admin,
            &format!("/dashboard?from={}&to={}", day + 1, day + 7),
        )
        .await
        .json();
    assert_eq!(next["previous"]["views"], 3);
    let downloads = server
        .admin_get(&admin, &format!("/downloads?from={day}&to={day}"))
        .await;
    assert_eq!(downloads.json()["items"][0]["at"], START);
    let wide = server
        .admin_get(&admin, "/dashboard?from=0&to=999999")
        .await;
    assert_eq!(wide.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn data_is_erased_after_the_published_delays() {
    let server = Server::new();
    server.account(false).await;
    let admin = server.login().await;
    let kept = server
        .ticket(
            "203.0.113.1",
            json!({"title": "ouvert", "email": "a@example.com"}),
        )
        .await;
    let closed = server
        .ticket(
            "203.0.113.1",
            json!({"title": "clos", "email": "b@example.com"}),
        )
        .await;
    server.get("/api/download/0.1.0/u-fetch.exe").await;
    let done = json!({"tickets": [closed], "status": "done"});
    server.admin_post(&admin, "/feedback/update", done).await;
    let clean = async |days: i64| {
        server.pass(days * 86_400);
        let now = server.site.now();
        server
            .site
            .db(move |conn| retention::clean(conn, now))
            .await
            .unwrap();
    };
    let emails = "SELECT count(*) FROM feedback WHERE email <> ''";
    clean(89).await;
    assert_eq!(server.count(emails).await, 2);
    clean(1).await;
    assert_eq!(
        server.count(emails).await,
        1,
        "{kept} attend encore une réponse"
    );
    clean(305).await;
    assert_eq!(server.count("SELECT count(*) FROM downloads").await, 0);
    let totals = "SELECT count FROM daily WHERE metric = 'downloads'";
    assert_eq!(server.count(totals).await, 1);
    clean(335).await;
    assert_eq!(server.count("SELECT count(*) FROM feedback").await, 0);
}

#[tokio::test]
async fn nothing_stored_contains_an_address_and_errors_say_nothing() {
    let server = Server::new();
    server.ticket("203.0.113.77", json!({})).await;
    view(&server, "203.0.113.77", &[], json!({"page": "/"})).await;
    let data = server.site.config.data.clone();
    for file in std::fs::read_dir(data).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap_or_default();
        assert!(!bytes.windows(12).any(|w| w == b"203.0.113.77"));
    }
    std::fs::remove_file(&server.site.config.versions).unwrap();
    let broken = server.get("/api/download/0.1.0/u-fetch.exe").await;
    assert_eq!(
        broken.json(),
        json!({"error": "internal", "retryAfter": null})
    );
    let nowhere = server.get("/api/admin").await;
    assert_eq!(nowhere.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_new_schema_is_preceded_by_a_copy_and_an_old_server_stops() {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open(dir.path()).unwrap();
    db::backup(&conn, &dir.path().join("copie.db")).unwrap();
    assert!(db::backup(&conn, &dir.path().join("copie.db")).is_err());
    conn.execute_batch("PRAGMA user_version = 99").unwrap();
    drop(conn);
    assert!(db::open(dir.path()).unwrap_err().contains("plus récente"));
}

/// Champs publiés : tout nom entre accents graves dans une ligne de tableau, sauf les
/// chemins.
fn published(text: &str) -> Vec<String> {
    let mut names: Vec<String> = text
        .lines()
        .filter(|line| line.starts_with('|'))
        .flat_map(|line| line.split('`').skip(1).step_by(2))
        .filter(|name| !name.contains('/'))
        .map(str::to_owned)
        .collect();
    names.sort();
    names
}

/// Ajouter un champ à la base sans l'annoncer dans les trois langues échoue ici.
#[tokio::test]
async fn the_privacy_page_lists_exactly_what_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open(dir.path()).unwrap();
    let names = |sql: &str| -> Vec<String> {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    // Le compte et le journal de l'administrateur ne concernent aucun visiteur.
    let internal = ["admin", "audit", "daily", "recovery", "sessions"];
    let mut stored: Vec<String> = db::METRICS
        .iter()
        .map(|metric| (*metric).to_owned())
        .collect();
    for table in names("SELECT name FROM sqlite_schema WHERE type = 'table'") {
        if !internal.contains(&table.as_str()) {
            stored.extend(
                names(&format!("SELECT name FROM pragma_table_info('{table}')"))
                    .into_iter()
                    .map(|column| format!("{table}.{column}")),
            );
        }
    }
    stored.sort();
    for language in ["en", "fr", "es"] {
        let page = format!(
            "{}/../docs/content/{language}/legal/privacy.md",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(page).unwrap();
        assert_eq!(published(&text), stored, "{language}");
    }
}

/// 100 000 feedbacks et 1 000 000 de visites : chaque écran en moins d'une seconde.
#[tokio::test]
async fn a_large_database_stays_fast() {
    let server = Server::new();
    server.account(false).await;
    let now = server.site.now();
    server
        .site
        .db(move |conn| seed::fill(conn, now, 100_000, 1_000_000))
        .await
        .unwrap();
    let admin = server.login().await;
    let day = now / 86_400;
    for path in [
        "/feedback".to_owned(),
        "/feedback?kind=bug&status=todo&search=sombre&page=3".to_owned(),
        "/feedback?search=introuvable".to_owned(),
        format!("/dashboard?from={}&to={day}", day - 394),
        format!("/downloads?from={}&to={day}", day - 394),
    ] {
        let start = std::time::Instant::now();
        let answer = server.admin_get(&admin, &path).await;
        let elapsed = start.elapsed();
        assert_eq!(answer.status, StatusCode::OK, "{path}");
        println!("{path} : {elapsed:?}");
        assert!(elapsed.as_millis() < 1_000, "{path} : {elapsed:?}");
    }
}
