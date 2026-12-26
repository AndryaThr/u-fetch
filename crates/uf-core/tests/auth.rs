//! Authentification de base : héritage, provenance et envoi réel (plan 16).

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use uf_core::exec::{ExecEvent, Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_core::request::{self, render_variables, resolve};
use uf_core::secrets::{MemSecretStore, SecretStore, secret_key};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::variables::load_variables;
use uf_model::collection::{ApiKeyIn, AuthConfig};
use uf_model::node::Node;
use uf_store::collection::read_file;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

struct Fixture {
    root: PathBuf,
    storage: FsStorage,
    settings: SettingsStore,
    secrets: MemSecretStore,
}

fn fixture(url: impl AsRef<str>) -> Fixture {
    let url = url.as_ref();
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("uf-core-auth-{}-{serial}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: String| storage.write(path, text.as_bytes()).unwrap();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n".to_owned());
    write(
        "collection/_folder.yaml",
        format!(
            "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {url}\n  - name: rootToken\n    value: test-token\n  - name: user\n    value: demo\n  - name: password\n    value: demo\nauth:\n  type: bearer\n  token: \"{{{{rootToken}}}}\"\n"
        ),
    );
    write(
        "collection/users/_folder.yaml",
        "format: 1\nid: USERS\nname: Users\nauth:\n  type: basic\n  username: \"{{user}}\"\n  password: \"{{password}}\"\n".to_owned(),
    );
    write(
        "collection/users/get.req.yaml",
        "format: 1\nid: R1\nname: Get\nmethod: GET\nurl: \"{{baseUrl}}/basic-auth/demo/demo\"\nauth:\n  type: inherit\n".to_owned(),
    );
    write(
        "collection/direct.req.yaml",
        "format: 1\nid: R2\nname: Direct\nmethod: GET\nurl: \"{{baseUrl}}/bearer\"\nauth:\n  type: inherit\n".to_owned(),
    );
    write(
        "collection/apikey.req.yaml",
        "format: 1\nid: R3\nname: ApiKey\nmethod: GET\nurl: \"{{baseUrl}}/api-key\"\nauth:\n  type: apikey\n  key: X-Api-Key\n  value: test-api-key\n  in: header\n".to_owned(),
    );
    write(
        "collection/apiq.req.yaml",
        "format: 1\nid: R4\nname: ApiQuery\nmethod: GET\nurl: \"{{baseUrl}}/api-key\"\nauth:\n  type: apikey\n  key: api_key\n  value: test-api-key\n  in: query\n".to_owned(),
    );
    write(
        "collection/digest.req.yaml",
        "format: 1\nid: R5\nname: Digest\nmethod: GET\nurl: \"{{baseUrl}}/digest-auth/demo/demo\"\nauth:\n  type: digest\n  username: demo\n  password: demo\n".to_owned(),
    );
    write(
        "collection/bad.req.yaml",
        "format: 1\nid: R6\nname: Bad\nmethod: GET\nurl: \"{{baseUrl}}/basic-auth/demo/demo\"\nauth:\n  type: basic\n  username: demo\n  password: faux\n".to_owned(),
    );
    write(
        "collection/none.req.yaml",
        "format: 1\nid: R7\nname: None\nmethod: GET\nurl: \"{{baseUrl}}/bearer\"\nauth:\n  type: none\n".to_owned(),
    );
    write(
        "collection/own.req.yaml",
        "format: 1\nid: R8\nname: Own\nmethod: GET\nurl: \"{{baseUrl}}/bearer\"\nauth:\n  type: bearer\n  token: test-token\n".to_owned(),
    );
    write(
        "collection/lone/_folder.yaml",
        "format: 1\nid: LONE\nname: Lone\n".to_owned(),
    );
    write(
        "collection/lone/inherit.req.yaml",
        "format: 1\nid: R9\nname: Inherit\nmethod: GET\nurl: \"{{baseUrl}}/bearer\"\nauth:\n  type: inherit\n".to_owned(),
    );
    write(
        "collection/other-auth.req.yaml",
        "format: 1\nid: R10\nname: Other\nmethod: GET\nurl: \"{{baseUrl}}/bearer\"\nauth:\n  type: oauth9\n  futureField: kept\n".to_owned(),
    );
    let settings = SettingsStore::new(SettingsFiles {
        install: None,
        user: root.join("absent-user.yaml"),
    });
    Fixture {
        root,
        storage,
        settings,
        secrets: MemSecretStore::new(),
    }
}

impl Fixture {
    fn item(&self, path: &str) -> uf_store::file::Item {
        read_file(&self.storage, path).unwrap().item
    }
    fn effective(&self, path: &str) -> request::EffectiveRequest {
        request::effective(
            &self.storage,
            &self.root,
            path,
            &self.item(path),
            &self.settings,
        )
        .unwrap()
    }
    fn rendered(&self, path: &str) -> request::EffectiveRequest {
        let loaded =
            load_variables(&self.storage, path, &[], &self.secrets, "C1", Vec::new()).unwrap();
        let effective = self.effective(path);
        render_variables(&effective, &loaded).unwrap()
    }
    fn status(&self, engine: &HttpEngine, path: &str) -> u16 {
        let effective = self.rendered(path);
        let resolved = resolve(&effective, &self.root).unwrap();
        let (tx, rx) = mpsc::channel();
        engine.send(resolved, move |event| {
            let _ = tx.send(event);
        });
        loop {
            match rx.recv_timeout(Duration::from_secs(15)).unwrap() {
                ExecEvent::Done { meta } => return meta.status,
                ExecEvent::Failed { error } => panic!("{error}"),
                _ => {}
            }
        }
    }
}

#[test]
fn inheritance_on_three_levels_and_provenance() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url());

    let direct = fixture.effective("collection/direct.req.yaml");
    assert_eq!(
        direct.auth_source.as_ref().unwrap().path,
        "collection/_folder.yaml"
    );
    assert_eq!(direct.auth_source.as_ref().unwrap().item_id, "ROOT");
    assert!(matches!(direct.auth, Some(AuthConfig::Bearer { .. })));

    let users = fixture.effective("collection/users/get.req.yaml");
    assert_eq!(
        users.auth_source.as_ref().unwrap().path,
        "collection/users/_folder.yaml"
    );
    assert_eq!(users.auth_source.as_ref().unwrap().item_id, "USERS");
    match users.auth.clone().unwrap() {
        AuthConfig::Basic { username, password } => {
            assert_eq!(username, "{{user}}");
            assert_eq!(password, "{{password}}");
        }
        other => panic!("Basic attendu, {other:?}"),
    }
    // Les variables sont rendues dans l'auth AVANT l'application.
    let rendered = fixture.rendered("collection/users/get.req.yaml");
    assert_eq!(
        rendered.auth,
        Some(AuthConfig::Basic {
            username: "demo".into(),
            password: "demo".into()
        })
    );

    let own = fixture.effective("collection/own.req.yaml");
    assert_eq!(own.auth_source.as_ref().unwrap().item_id, "R8");
    assert!(matches!(own.auth, Some(AuthConfig::Bearer { .. })));
    let none = fixture.effective("collection/none.req.yaml");
    assert!(none.auth.as_ref().unwrap().is_none());

    // Sans auth à la racine : `inherit` n'a plus de parent à reprendre.
    fixture
        .storage
        .write(
            "collection/_folder.yaml",
            format!(
                "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {}\n",
                server.url()
            )
            .as_bytes(),
        )
        .unwrap();
    let lone = fixture.effective("collection/lone/inherit.req.yaml");
    assert!(lone.auth.is_none());
    assert!(lone.auth_source.is_none());
    let diagnostics = uf_core::lint::collection(
        &fixture.storage,
        &fixture.root,
        "C1",
        &[],
        &fixture.secrets,
        &fixture.settings,
    )
    .unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == "auth-inherit-missing"
                && d.path == "collection/lone/inherit.req.yaml"),
        "{diagnostics:?}"
    );

    let other = fixture.item("collection/other-auth.req.yaml");
    let text = format!("{other:?}");
    assert!(text.contains("oauth9") && text.contains("kept"));
}

#[test]
fn every_auth_scheme_reaches_its_test_route() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url());
    let engine = HttpEngine::start();
    assert_eq!(fixture.status(&engine, "collection/direct.req.yaml"), 200);
    assert_eq!(
        fixture.status(&engine, "collection/users/get.req.yaml"),
        200
    );
    assert_eq!(fixture.status(&engine, "collection/apikey.req.yaml"), 200);
    assert_eq!(fixture.status(&engine, "collection/apiq.req.yaml"), 200);
    assert_eq!(fixture.status(&engine, "collection/digest.req.yaml"), 200);
    assert_eq!(fixture.status(&engine, "collection/own.req.yaml"), 200);
    assert_eq!(fixture.status(&engine, "collection/bad.req.yaml"), 401);
    assert_eq!(fixture.status(&engine, "collection/none.req.yaml"), 401);
    // Un type inconnu est conservé mais n'applique rien.
    assert_eq!(
        fixture.status(&engine, "collection/other-auth.req.yaml"),
        401
    );
    drop(engine);
    let _ = std::fs::remove_dir_all(&fixture.root);
}

#[test]
fn auth_config_roundtrips_and_preserves_unknown_types() {
    use uf_model::record::{FromNode, ToNode};

    let configs = [
        AuthConfig::None,
        AuthConfig::Inherit,
        AuthConfig::Bearer {
            token: "t".into(),
            prefix: Some("Token".into()),
        },
        AuthConfig::ApiKey {
            key: "k".into(),
            value: "v".into(),
            place: ApiKeyIn::Query,
        },
        AuthConfig::Basic {
            username: "u".into(),
            password: "p".into(),
        },
        AuthConfig::Digest {
            username: "u".into(),
            password: "p".into(),
        },
    ];
    for config in &configs {
        let node = config.to_node();
        let back = AuthConfig::from_node(node, "auth").unwrap();
        assert_eq!(&back, config);
    }
    let node: Node = uf_store_yaml_placeholder();
    let other = AuthConfig::from_node(node, "auth").unwrap();
    assert!(matches!(other, AuthConfig::Other(_)));
    assert_eq!(other.kind_code(), "oauth9");
    assert_eq!(
        other.to_node(),
        AuthConfig::from_node(other.to_node(), "auth")
            .unwrap()
            .to_node()
    );

    // Champs obligatoires manquants → erreur de schéma explicite.
    let missing = AuthConfig::from_node(
        Node::Map(uf_model::node::Map(vec![(
            "type".into(),
            Node::string("bearer"),
        )])),
        "auth",
    )
    .unwrap_err();
    assert_eq!(missing.code, "format-missing-field");
}

fn uf_store_yaml_placeholder() -> Node {
    use uf_model::node::Map;
    Node::Map(Map(vec![
        ("type".into(), Node::string("oauth9")),
        ("futureField".into(), Node::string("kept")),
    ]))
}
fn send_resolved(engine: &HttpEngine, request: ResolvedRequest) -> (u16, Vec<u8>) {
    let (tx, rx) = mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(15)).unwrap() {
            ExecEvent::Done { meta } => {
                let body = engine.store().read(id, 0, u64::MAX).unwrap().unwrap();
                return (meta.status, body);
            }
            ExecEvent::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
}

#[test]
fn login_token_then_products_with_a_secret_variable() {
    use uf_model::node::Map;
    use uf_model::record::FromNode;

    let server = TestServer::start().unwrap();
    let fixture = fixture(server.url());
    fixture
        .storage
        .write(
            "environments/dev.yaml",
            b"format: 1\nid: ENV1\nname: dev\nvariables:\n  - name: token\n    secret: true\n",
        )
        .unwrap();
    uf_core::variables::set_active_environment(&fixture.storage, Some("ENV1")).unwrap();
    fixture
        .storage
        .write(
            "collection/products.req.yaml",
            b"format: 1\nid: PR\nname: Products\nmethod: GET\nurl: \"{{baseUrl}}/products?size=2\"\nheaders:\n  - name: Authorization\n    value: \"Bearer {{token}}\"\nauth:\n  type: none\n",
        )
        .unwrap();

    let defaults =
        uf_model::settings::RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap();
    let login = ResolvedRequest {
        method: "POST".into(),
        url: format!("{}/auth/login", server.url()),
        headers: vec![Header::new("Content-Type", "application/json")],
        body: RequestBody::Bytes(br#"{"username":"demo","password":"demo"}"#.to_vec()),
        settings: defaults,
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
    let engine = HttpEngine::start();
    let (status, body) = send_resolved(&engine, login);
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let token = payload["token"].as_str().unwrap().to_owned();

    fixture
        .secrets
        .set(&secret_key("C1", "ENV1", "token"), &token)
        .unwrap();
    let effective = fixture.rendered("collection/products.req.yaml");
    let request = resolve(&effective, &fixture.root).unwrap();
    assert_eq!(
        request
            .headers
            .iter()
            .find(|h| h.name == "Authorization")
            .unwrap()
            .value,
        format!("Bearer {token}")
    );
    let (status, body) = send_resolved(&engine, request);
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(payload["total"], 1234);
    assert_eq!(payload["items"].as_array().unwrap().len(), 2);
    drop(engine);
    let _ = std::fs::remove_dir_all(&fixture.root);
}
