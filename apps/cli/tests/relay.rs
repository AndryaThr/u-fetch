//! `ufetch serve --relay` (plan 67) : il transmet pour un membre de l'équipe, vers
//! les hôtes autorisés, et ne fait rien d'autre.

mod common;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Child, Stdio};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::Cli;
use serde_json::{Value, json};
use uf_testkit::TestServer;

const TOKEN: &str = "un-jeton-assez-long-pour-ada";

struct Relay {
    child: Child,
    port: u16,
}

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Answer {
    /// Objet JSON d'un en-tête du relais.
    fn read(&self, name: &str) -> Value {
        let prefix = format!("{name}: ");
        let line = self
            .head
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with(&prefix))
            .unwrap_or_else(|| panic!("{name} absent : {}", self.head));
        serde_json::from_slice(&STANDARD.decode(&line[prefix.len()..]).unwrap()).unwrap()
    }
}

impl Relay {
    fn start(cli: &Cli, hosts: &str, args: &[&str]) -> Self {
        cli.write("equipe.txt", &format!("# équipe\nada {TOKEN}\n"));
        let mut all = vec!["serve", "--relay", "--port", "0", "--host", "127.0.0.1"];
        all.extend(["--allowed-hosts", hosts, "--tokens", "equipe.txt"]);
        all.extend(["--output-format", "jsonl"]);
        all.extend(args);
        let mut child = cli
            .command(&all)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let shown: Value = serde_json::from_str(&line).unwrap();
        let port = u16::try_from(shown["port"].as_u64().unwrap()).unwrap();
        Self { child, port }
    }

    fn http(&self, head: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let mut request = format!("{head} HTTP/1.0\r\nHost: relay.test\r\n");
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let answer = String::from_utf8_lossy(&answer).into_owned();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        Answer {
            status: head.split(' ').nth(1).unwrap().parse().unwrap(),
            head: head.to_owned(),
            body: body.to_owned(),
        }
    }

    fn ask(&self, token: &str, ask: &Value, body: &str) -> Answer {
        let mut whole = json!({ "method": "GET", "headers": [], "body": false, "follow": true });
        whole
            .as_object_mut()
            .unwrap()
            .extend(ask.as_object().unwrap().clone());
        let bearer = format!("Bearer {token}");
        let ask = STANDARD.encode(whole.to_string());
        let headers = [
            ("Authorization", bearer.as_str()),
            ("X-Ufetch-Request", &ask),
        ];
        self.http("POST /api/relay", &headers, body)
    }

    fn journal(mut self) -> String {
        let _ = self.child.kill();
        let mut out = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut out)
            .unwrap();
        out
    }
}

/// `127.0.0.1:port` du serveur de test.
fn host(server: &TestServer) -> &str {
    server.url().trim_start_matches("http://")
}

#[test]
fn a_member_reaches_an_allowed_host_with_any_header() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    let relay = Relay::start(&cli, host(&server), &[]);
    let answer = relay.ask(
        TOKEN,
        &json!({
            "method": "post",
            "url": format!("{}/anything?secret=abc", server.url()),
            "headers": [["Cookie", "a=1"], ["Origin", "https://ailleurs.test"], ["Content-Type", "text/plain"]],
            "body": true,
        }),
        "bonjour",
    );
    assert_eq!(answer.status, 200, "{}", answer.head);
    let head = answer.read("x-ufetch-response");
    assert_eq!(head["status"], 200);
    let echo = answer.body.to_ascii_lowercase();
    for part in ["a=1", "https://ailleurs.test", "bonjour", "\"post\""] {
        assert!(echo.contains(part), "{part} : {echo}");
    }
    assert!(!echo.contains(TOKEN), "le jeton du relais reste au relais");

    let journal = relay.journal();
    assert!(journal.contains("ada POST http://127.0.0.1"), "{journal}");
    assert!(journal.contains("/anything 200"), "{journal}");
    assert!(
        !journal.contains("abc"),
        "la requête de l'URL reste hors du journal : {journal}"
    );
}

#[test]
fn a_stranger_or_another_host_is_refused() {
    let server = TestServer::start().unwrap();
    let other = TestServer::start().unwrap();
    let cli = Cli::new();
    let relay = Relay::start(&cli, host(&server), &[]);
    let here = json!({ "url": format!("{}/anything", server.url()) });
    for token in ["", "x", "un-jeton-assez-long-pour-bob"] {
        let answer = relay.ask(token, &here, "");
        assert_eq!(answer.status, 401);
        assert_eq!(answer.read("x-ufetch-error")["code"], "relay-refused");
    }
    let there = format!("{}/anything", other.url());
    // Directement, ou au bout d'une redirection d'un hôte autorisé.
    let through = format!("{}/redirect-to?url={there}", server.url());
    for url in [there.as_str(), &through, "file:///etc/passwd", "nulle part"] {
        let answer = relay.ask(TOKEN, &json!({ "url": url }), "");
        assert_eq!(answer.status, 502, "{url}");
        assert_eq!(
            answer.read("x-ufetch-error")["code"],
            "relay-host-refused",
            "{url}"
        );
    }
    let shown = relay.ask(TOKEN, &json!({ "url": through, "follow": false }), "");
    assert_eq!(shown.read("x-ufetch-response")["status"], 302);
    // Aucune commande de l'application derrière un relais.
    for path in ["/api/socket", "/api/files/1", "/api/body/1"] {
        assert_eq!(relay.http(&format!("GET {path}"), &[], "").status, 404);
    }
}

#[test]
fn redirections_and_event_streams_pass() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    let relay = Relay::start(&cli, host(&server), &[]);
    let answer = relay.ask(
        TOKEN,
        &json!({ "url": format!("{}/redirect/3", server.url()) }),
        "",
    );
    let head = answer.read("x-ufetch-response");
    assert_eq!(
        (&head["status"], &head["redirected"]),
        (&json!(200), &json!(true))
    );
    let events = relay.ask(
        TOKEN,
        &json!({ "url": format!("{}/sse?count=3", server.url()) }),
        "",
    );
    assert_eq!(events.status, 200);
    assert_eq!(events.body.matches("id: ").count(), 3, "{}", events.body);
}

#[test]
fn only_known_pages_are_given_cors() {
    let cli = Cli::new();
    let known = "https://fetch.example.test";
    let relay = Relay::start(&cli, "api.example.test", &["--allow-origin", known]);
    let preflight = |origin: &str| {
        relay
            .http("OPTIONS /api/relay", &[("Origin", origin)], "")
            .head
            .to_ascii_lowercase()
    };
    assert!(preflight(known).contains(&format!("access-control-allow-origin: {known}")));
    assert!(!preflight("https://evil.test").contains("access-control-allow-origin"));
}

#[test]
fn a_relay_needs_members_and_hosts() {
    let cli = Cli::new();
    cli.write("equipe.txt", &format!("ada {TOKEN}\n"));
    for args in [
        vec!["serve", "--relay", "--allowed-hosts", "a.test"],
        vec!["serve", "--relay", "--tokens", "equipe.txt"],
        vec![
            "serve",
            "--relay",
            "--tokens",
            "absent.txt",
            "--allowed-hosts",
            "a.test",
        ],
        vec!["serve", "--allowed-hosts", "a.test"],
    ] {
        let out = cli.command(&args).output().unwrap();
        assert!(!out.status.success(), "{args:?}");
    }
}
