//! Serveur de mock : exemples, règles, gabarits, spec, GraphQL et SOAP (plan 55).

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;
use uf_core::exec::{ExecEvent, Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_core::tree::Tree;
use uf_mock::{MockServer, Options};
use uf_model::CoreError;
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;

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
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn send_engine(
    engine: &HttpEngine,
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Result<Answer, CoreError> {
    let (tx, rx) = mpsc::channel();
    let request = ResolvedRequest {
        method: method.to_owned(),
        url: url.to_owned(),
        headers: headers
            .iter()
            .map(|(name, value)| Header::new(*name, *value))
            .collect(),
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
                    headers: meta
                        .headers
                        .iter()
                        .map(|header| (header.name.clone(), header.value.clone()))
                        .collect(),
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

fn get(engine: &HttpEngine, url: &str) -> Answer {
    send_engine(engine, "GET", url, &[], None).unwrap()
}

fn post(engine: &HttpEngine, url: &str, body: &str) -> Answer {
    send_engine(
        engine,
        "POST",
        url,
        &[("content-type", "application/json")],
        Some(body),
    )
    .unwrap()
}

fn studio() -> (tempfile::TempDir, Tree, uf_mock::Running, HttpEngine) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "ufetch.yaml", "format: 1\nid: TEST\nname: Mock\n");
    write(root, "collection/_folder.yaml", "format: 1\nid: ROOT\n");
    write(
        root,
        "collection/users/get.req.yaml",
        "format: 1\nid: GETUSER\nname: Get user\nmethod: GET\nurl: \"{{baseUrl}}/users/:id\"\n",
    );
    write(
        root,
        "collection/users/get.examples/ok.yaml",
        "format: 1\nid: EXOK\nname: 200 OK\nresponse:\n  status: 200\n  headers:\n    - name: content-type\n      value: application/json\n  body: '{\"id\": 1, \"name\": \"Ada\"}'\n",
    );
    write(
        root,
        "collection/users/get.examples/absent.yaml",
        "format: 1\nid: EXABSENT\nname: absent\nresponse:\n  status: 404\n  headers:\n    - name: content-type\n      value: application/json\n  body: '{\"error\": \"absent\"}'\n",
    );
    write(
        root,
        "mocks/users.mock.yaml",
        concat!(
            "format: 1\nid: RULE1\nname: Create user\n",
            "match:\n  method: POST\n  path: /users/:id\n  query:\n    - name: verbose\n      value: \"1\"\n",
            "  headers:\n    - name: X-Tenant\n      value: acme\n  body: $.name\n",
            "respond:\n  status: 201\n  headers:\n    - name: content-type\n      value: application/json\n",
            "  body: '{\"id\": \"{{request.path.id}}\", \"name\": \"{{request.body.$.name}}\", \"first\": \"{{$randomFirstName}}\"}'\n",
        ),
    );
    write(
        root,
        "mocks/chaos-error.mock.yaml",
        concat!(
            "format: 1\nid: CHAOSERR\nname: Chaos error\norder: a1\n",
            "match:\n  method: GET\n  path: /chaos/error\n",
            "respond:\n  status: 200\n  body: ok\nchaos:\n  errorRate: 1\n  errorStatus: 503\n",
        ),
    );
    write(
        root,
        "mocks/chaos-drop.mock.yaml",
        concat!(
            "format: 1\nid: CHAOSDROP\nname: Chaos drop\norder: a2\n",
            "match:\n  method: GET\n  path: /chaos/drop\n",
            "respond:\n  status: 200\n  body: ok\nchaos:\n  dropRate: 1\n",
        ),
    );
    write(
        root,
        "mocks/chaos-slow.mock.yaml",
        concat!(
            "format: 1\nid: CHAOSSLOW\nname: Chaos slow\norder: a3\n",
            "match:\n  method: GET\n  path: /chaos/slow\n",
            "respond:\n  status: 200\n  body: ok\ndelayMs: 80\n",
        ),
    );
    let tree = tree(root);
    let server = MockServer::load(
        &tree,
        Options {
            port: 0,
            ..Options::default()
        },
    )
    .unwrap();
    let running = server.start().unwrap();
    let engine = HttpEngine::start();
    (dir, tree, running, engine)
}

#[test]
fn serves_examples_rules_templates_and_the_request_log() {
    let (_dir, _tree, running, engine) = studio();
    let base = running.url();

    let ok = get(&engine, &format!("{base}/users/42"));
    assert_eq!(ok.status, 200);
    assert_eq!(ok.json()["id"], 1);
    assert_eq!(ok.header("content-type"), Some("application/json"));

    let chosen = send_engine(
        &engine,
        "GET",
        &format!("{base}/users/42"),
        &[("X-Mock-Example", "absent")],
        None,
    )
    .unwrap();
    assert_eq!(chosen.status, 404);
    assert_eq!(chosen.json()["error"], "absent");

    let missing = send_engine(
        &engine,
        "GET",
        &format!("{base}/users/42"),
        &[("x-mock-example", "nope")],
        None,
    )
    .unwrap();
    assert_eq!(missing.status, 404);
    assert_eq!(missing.json()["error"], "mock-example-unknown");

    let created = send_engine(
        &engine,
        "POST",
        &format!("{base}/users/7?verbose=1"),
        &[("X-Tenant", "acme"), ("content-type", "application/json")],
        Some("{\"name\": \"Ada\"}"),
    )
    .unwrap();
    assert_eq!(created.status, 201);
    let body = created.json();
    assert_eq!(body["id"], "7");
    assert_eq!(body["name"], "Ada");
    assert!(
        body["first"]
            .as_str()
            .is_some_and(|name| !name.is_empty() && name != "{{$randomFirstName}}")
    );

    // Sans la correspondance du corps, la règle ne s'applique pas.
    let unmatched = send_engine(
        &engine,
        "POST",
        &format!("{base}/users/7?verbose=1"),
        &[("X-Tenant", "acme"), ("content-type", "application/json")],
        Some("{\"other\": 1}"),
    )
    .unwrap();
    assert_eq!(unmatched.status, 404);

    let unknown = get(&engine, &format!("{base}/nope"));
    assert_eq!(unknown.status, 404);
    assert_eq!(unknown.json()["error"], "mock-not-found");

    let chaos = get(&engine, &format!("{base}/chaos/error"));
    assert_eq!(chaos.status, 503);
    assert_eq!(chaos.json()["error"], "mock-chaos");

    let log = running.requests(50);
    assert!(log.len() >= 6);
    assert_eq!(log[0].path, "/chaos/error");
    assert_eq!(log[0].status, 503);
    assert!(
        log.iter()
            .any(|entry| entry.status == 201 && entry.source.starts_with("rule:"))
    );
    assert!(log.iter().any(|entry| entry.source.starts_with("example:")));
}

const OPENAPI: &str = r#"{
  "openapi": "3.0.3",
  "info": { "title": "Pets", "version": "1" },
  "servers": [{ "url": "http://localhost:9999/api" }],
  "paths": {
    "/pets": {
      "get": {
        "operationId": "listPets",
        "responses": {
          "200": { "description": "ok", "content": { "application/json": { "schema": {
            "type": "object",
            "properties": {
              "items": { "type": "array", "items": { "type": "object", "properties": {
                "id": { "type": "integer" },
                "name": { "type": "string" },
                "tag": { "type": "string", "example": "cat" } } } },
              "total": { "type": "integer" } } } } } }
        }
      }
    },
    "/pets/{id}": {
      "get": {
        "operationId": "getPet",
        "responses": {
          "200": { "description": "ok", "content": { "application/json": { "example": { "id": 7, "name": "Rex" } } } },
          "404": { "description": "absent", "content": { "application/json": { "schema": { "type": "object", "properties": { "error": { "type": "string" } } } } } }
        }
      }
    }
  }
}"#;

#[test]
fn openapi_routes_generate_values_and_prefer_examples() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "ufetch.yaml", "format: 1\nid: TEST\nname: Mock\n");
    write(root, "specs/openapi.json", OPENAPI);
    let tree = tree(root);
    let server = MockServer::load(
        &tree,
        Options {
            port: 0,
            ..Options::default()
        },
    )
    .unwrap();
    let running = server.start().unwrap();
    let engine = HttpEngine::start();
    let base = running.url();
    let listed = get(&engine, &format!("{base}/api/pets"));
    assert_eq!(listed.status, 200);
    let json = listed.json();
    assert_eq!(json["total"], 0);
    assert_eq!(json["items"][0]["tag"], "cat");
    assert!(json["items"][0]["name"].is_string());

    let pet = get(&engine, &format!("{base}/api/pets/7"));
    assert_eq!(pet.status, 200);
    assert_eq!(pet.json()["name"], "Rex");

    let absent = send_engine(
        &engine,
        "GET",
        &format!("{base}/api/pets/8"),
        &[("x-mock-example", "404")],
        None,
    )
    .unwrap();
    assert_eq!(absent.status, 404);
    assert_eq!(absent.json()["error"], "string");
}

const SDL: &str = "type Query { product(id: ID!): Product } type Product { id: ID! name: String! tags: [String!]! }\n";

#[test]
fn graphql_generates_data_from_the_schema_and_uses_examples() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "ufetch.yaml", "format: 1\nid: TEST\nname: Mock\n");
    write(root, "specs/schema.graphql", SDL);
    write(
        root,
        "collection/products.gql.yaml",
        concat!(
            "format: 1\nid: GQL1\nname: Products\nurl: \"{{baseUrl}}/graphql\"\n",
            "schema: specs/schema.graphql\ngraphql:\n  query: \"{ product(id: 1) { id name } }\"\n",
        ),
    );
    write(
        root,
        "collection/products.examples/custom.yaml",
        "format: 1\nid: GEX\nname: custom\nresponse:\n  status: 200\n  headers:\n    - name: content-type\n      value: application/json\n  body: '{\"data\":{\"product\":{\"id\":\"9\",\"name\":\"Custom\"}}}'\n",
    );
    let tree = tree(root);
    let server = MockServer::load(
        &tree,
        Options {
            port: 0,
            ..Options::default()
        },
    )
    .unwrap();
    let running = server.start().unwrap();
    let engine = HttpEngine::start();
    let url = format!("{}/graphql", running.url());

    let generated = post(
        &engine,
        &url,
        "{\"query\":\"{ product(id: 1) { id name tags } }\"}",
    );
    assert_eq!(generated.status, 200, "{}", generated.text());
    let data = generated.json();
    assert_eq!(data["data"]["product"]["id"], "1");
    assert_eq!(data["data"]["product"]["name"], "Ada Lovelace");
    assert_eq!(data["data"]["product"]["tags"][0], "string");

    let overridden = send_engine(
        &engine,
        "POST",
        &url,
        &[
            ("content-type", "application/json"),
            ("X-Mock-Example", "custom"),
        ],
        Some("{\"query\":\"{ product(id: 1) { id } }\"}"),
    )
    .unwrap();
    assert_eq!(overridden.json()["data"]["product"]["name"], "Custom");
}

const WSDL: &str = include_str!("../../uf-soap/tests/corpus/authentication.wsdl");
const SOAP_PATH: &str = "/validation/1.0/AuthenticationService";
const SOAP_REQUEST: &str = r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><ns:authenticate xmlns:ns="http://v1_0.ws.auth.order.example.com/"><ns:user>ada</ns:user><ns:password>secret</ns:password></ns:authenticate></soap:Body></soap:Envelope>"#;

#[test]
fn soap_answers_from_the_wsdl_and_simulates_faults() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "ufetch.yaml", "format: 1\nid: TEST\nname: Mock\n");
    write(root, "specs/auth.wsdl", WSDL);
    let tree = tree(root);
    let server = MockServer::load(
        &tree,
        Options {
            port: 0,
            ..Options::default()
        },
    )
    .unwrap();
    let running = server.start().unwrap();
    let engine = HttpEngine::start();
    let url = format!("{}{SOAP_PATH}", running.url());

    let ok = send_engine(
        &engine,
        "POST",
        &url,
        &[("content-type", "text/xml")],
        Some(SOAP_REQUEST),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.text());
    assert!(ok.text().contains("authenticateResponse"), "{}", ok.text());

    let fault = send_engine(
        &engine,
        "POST",
        &url,
        &[("content-type", "text/xml"), ("X-Mock-Fault", "1")],
        Some(SOAP_REQUEST),
    )
    .unwrap();
    assert_eq!(fault.status, 500);
    assert!(fault.text().contains("Fault"), "{}", fault.text());
}
#[test]
fn chaos_delays_and_drops_connections() {
    let (_dir, _tree, running, engine) = studio();
    let base = running.url();
    let started = std::time::Instant::now();
    let slow = get(&engine, &format!("{base}/chaos/slow"));
    assert_eq!(slow.status, 200);
    assert!(
        started.elapsed() >= Duration::from_millis(60),
        "latence appliquée : {:?}",
        started.elapsed()
    );
    let dropped = send_engine(&engine, "GET", &format!("{base}/chaos/drop"), &[], None);
    assert!(dropped.is_err(), "la connexion doit être coupée");
}
