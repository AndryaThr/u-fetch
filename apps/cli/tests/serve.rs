//! `ufetch serve` (plan 67) : une page fait par l'agent ce que fait l'application
//! de bureau, et une page étrangère ne peut rien.

mod common;

use std::collections::VecDeque;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Child, Stdio};
use std::time::Duration;

use common::Cli;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest as _;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};
use uf_testkit::TestServer;

/// Temps laissé à un message pour arriver.
const PATIENCE: Duration = Duration::from_secs(30);

struct Agent {
    child: Child,
    port: u16,
    token: String,
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Agent {
    fn start(cli: &Cli, args: &[&str]) -> Self {
        let mut all = vec!["serve", "--port", "0", "--output-format", "jsonl"];
        all.extend(args);
        let mut child = cli.command(&all).stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let shown: Value = serde_json::from_str(&line).unwrap();
        Self {
            child,
            port: u16::try_from(shown["port"].as_u64().unwrap()).unwrap(),
            token: shown["token"].as_str().unwrap().to_owned(),
        }
    }

    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Requête HTTP brute : statut, en-têtes et corps.
    fn http(&self, head: &str, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let host = format!("127.0.0.1:{}", self.port);
        let mut request = format!("{head} HTTP/1.1\r\nConnection: close\r\n");
        if !headers.iter().any(|(name, _)| *name == "Host") {
            request.push_str(&format!("Host: {host}\r\n"));
        }
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let answer = String::from_utf8_lossy(&answer).into_owned();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_ascii_lowercase(), body.to_owned())
    }

    fn get(&self, path: &str) -> (u16, String, String) {
        let bearer = format!("Bearer {}", self.token);
        self.http(&format!("GET {path}"), &[("Authorization", &bearer)], "")
    }

    fn socket(&self, origin: Option<&str>) -> Result<Socket, tungstenite::Error> {
        let url = format!("ws://127.0.0.1:{}/api/socket", self.port);
        let mut request = url.into_client_request().unwrap();
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert("Origin", origin.parse().unwrap());
        }
        let (socket, _) = tungstenite::connect(request)?;
        // Un message qui n'arrive pas est un échec, pas une attente sans fin.
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream.set_read_timeout(Some(PATIENCE)).unwrap();
        }
        Ok(socket)
    }

    fn page(&self) -> Page {
        let mut socket = self.socket(Some(&self.origin())).unwrap();
        socket
            .send(Message::text(json!({ "token": self.token }).to_string()))
            .unwrap();
        let mut page = Page {
            socket,
            next: 0,
            other: VecDeque::new(),
        };
        assert!(page.read()["ready"].is_string());
        page
    }
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// Une page connectée ; `other` garde les messages arrivés pendant une attente.
struct Page {
    socket: Socket,
    next: u64,
    other: VecDeque<Value>,
}

impl Page {
    fn read(&mut self) -> Value {
        loop {
            let message = self.socket.read();
            let message = message.unwrap_or_else(|e| panic!("{e} ; reçus : {:?}", self.other));
            if let Message::Text(text) = message {
                return serde_json::from_str(&text).unwrap();
            }
        }
    }

    fn send(&mut self, message: &Value) {
        self.socket
            .send(Message::text(message.to_string()))
            .unwrap();
    }

    fn start(&mut self, command: &str, args: Value) -> u64 {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "id": id, "command": command, "args": args }));
        id
    }

    fn wait(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
        if let Some(at) = self.other.iter().position(&wanted) {
            return self.other.remove(at).unwrap();
        }
        loop {
            let message = self.read();
            if wanted(&message) {
                return message;
            }
            self.other.push_back(message);
        }
    }

    fn call(&mut self, command: &str, args: Value) -> Result<Value, Value> {
        let id = self.start(command, args);
        let reply = self.wait(|message| message["id"] == id);
        match reply.get("error") {
            Some(error) => Err(error.clone()),
            None => Ok(reply["value"].clone()),
        }
    }
}

fn shop(cli: &Cli, base: &str) -> String {
    cli.write("shop/ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    cli.write(
        "shop/collection/list.req.yaml",
        &format!("format: 1\nid: R1\nname: Liste\nmethod: GET\nurl: \"{base}/anything\"\n"),
    );
    cli.work().join("shop").display().to_string()
}

#[test]
fn a_page_sends_a_request_and_reads_its_body() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    let agent = Agent::start(&cli, &[]);
    let mut page = agent.page();
    assert_eq!(page.call("app_info", json!({})).unwrap()["name"], "u-fetch");

    let path = shop(&cli, server.url());
    let added = page
        .call("collection_add", json!({ "path": path }))
        .unwrap();
    let id = added["collection"]["id"].as_str().unwrap().to_owned();
    page.call(
        "collection_open",
        json!({ "id": id, "onEvent": { "$channel": 1 } }),
    )
    .unwrap();
    let tree = page.wait(|message| message["channel"] == 1);
    assert!(tree["message"].to_string().contains("Liste"), "{tree}");

    let request = page
        .call(
            "request_read",
            json!({ "collectionId": id, "path": "collection/list.req.yaml" }),
        )
        .unwrap();
    let exec = page
        .call(
            "request_send",
            json!({
                "collectionId": id, "path": "collection/list.req.yaml", "request": request, "save": false,
                "onEvent": { "$channel": 2 }, "onScripts": { "$channel": 3 },
            }),
        )
        .unwrap();
    let done = page.wait(|message| {
        message["channel"] == 2
            && ["done", "failed"]
                .iter()
                .any(|end| message["message"]["event"] == *end)
    });
    assert_eq!(done["message"]["meta"]["status"], 200, "{done}");

    let (status, headers, body) = agent.get(&format!("/api/body/{exec}"));
    assert_eq!(status, 200);
    assert!(headers.contains("x-body-size: "), "{headers}");
    assert!(serde_json::from_str::<Value>(&body).is_ok(), "{body}");
    assert_eq!(agent.get("/api/body/999999").0, 404);
}

#[test]
fn dialogs_open_in_the_page() {
    let cli = Cli::new();
    let agent = Agent::start(&cli, &[]);
    let mut page = agent.page();
    let bearer = format!("Bearer {}", agent.token);

    // Enregistrer : la page télécharge le fichier, une seule fois.
    let saved = page
        .call("save_text", json!({ "name": "a.txt", "text": "bonjour" }))
        .unwrap();
    assert_eq!(saved, true);
    let offer = page.wait(|message| message.get("save").is_some());
    assert_eq!(offer["name"], "a.txt");
    let file = format!("/api/files/{}", offer["save"].as_str().unwrap());
    assert_eq!(agent.get(&file).0, 200);
    assert_eq!(agent.get(&file).0, 404);

    // Choisir un fichier : la page l'envoie puis répond avec son identifiant.
    let id = page.start("run_pick_data", json!({}));
    let asked = page.wait(|message| message.get("ask").is_some());
    assert_eq!(asked["question"]["extensions"], json!(["csv", "json"]));
    let (status, _, upload) = agent.http(
        "POST /api/files?name=users.csv",
        &[("Authorization", &bearer)],
        "name\nAda\n",
    );
    assert_eq!(status, 200);
    page.send(&json!({ "answer": asked["ask"], "value": upload }));
    let data = page.wait(|message| message["id"] == id);
    assert_eq!(data["value"]["name"], "users.csv");
    assert_eq!(data["value"]["text"], "name\nAda\n");

    // Choisir un dossier : un chemin faux est redemandé, `null` annule.
    let id = page.start("pick_folder", json!({}));
    let asked = page.wait(|message| message.get("ask").is_some());
    page.send(&json!({ "answer": asked["ask"], "value": "nulle/part" }));
    let again = page.wait(|message| message.get("ask").is_some());
    assert_eq!(again["question"]["refused"], "nulle/part");
    page.send(&json!({ "answer": again["ask"], "value": Value::Null }));
    assert_eq!(
        page.wait(|message| message["id"] == id)["value"],
        Value::Null
    );
}

#[test]
fn errors_name_what_is_wrong() {
    let cli = Cli::new();
    let agent = Agent::start(&cli, &[]);
    let mut page = agent.page();
    let unknown = page.call("nothing", json!({})).unwrap_err();
    assert_eq!(unknown["code"], "command-unknown");
    let invalid = page.call("save_text", json!({ "name": 1 })).unwrap_err();
    assert_eq!(invalid["code"], "command-argument-invalid");
}

#[test]
fn another_page_cannot_use_the_agent() {
    let cli = Cli::new();
    let agent = Agent::start(&cli, &["--allow-origin", "https://fetch.example.test"]);
    let evil = "http://127.0.0.1:1";
    let bearer = format!("Bearer {}", agent.token);

    // Autre origine, ou aucune : pas de WebSocket, même avec le bon jeton.
    assert!(agent.socket(Some(evil)).is_err());
    assert!(agent.socket(Some("null")).is_err());
    assert!(agent.socket(None).is_err());
    for (headers, status) in [
        (
            vec![("Origin", evil), ("Authorization", bearer.as_str())],
            403,
        ),
        // Un nom étranger qui pointe vers 127.0.0.1 (DNS rebinding).
        (
            vec![("Host", "evil.test"), ("Authorization", bearer.as_str())],
            403,
        ),
        (vec![], 401),
        (vec![("Authorization", "Bearer x")], 401),
        (vec![("Authorization", bearer.as_str())], 404),
    ] {
        assert_eq!(
            agent.http("GET /api/body/1", &headers, "").0,
            status,
            "{headers:?}"
        );
    }

    // Sans le jeton, une page de la bonne origine n'obtient rien non plus.
    let mut socket = agent.socket(Some(&agent.origin())).unwrap();
    socket
        .send(Message::text(json!({ "token": "x" }).to_string()))
        .unwrap();
    let Message::Close(Some(frame)) = socket.read().unwrap() else {
        panic!("la connexion devait se fermer")
    };
    assert_eq!(u16::from(frame.code), 4401);

    // L'origine ajoutée passe, avec CORS.
    let known = "https://fetch.example.test";
    assert!(agent.socket(Some(known)).is_ok());
    let (status, headers, _) = agent.http("OPTIONS /api/files", &[("Origin", known)], "");
    assert_eq!(status, 204);
    assert!(headers.contains(&format!("access-control-allow-origin: {known}")));
}
