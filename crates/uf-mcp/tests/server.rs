//! Serveur MCP (plan 52) : un vrai client, le serveur et le backend de test.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use rmcp::model::{
    CallToolRequestParams, ClientConfig, ElicitRequestParams, ElicitResult, ElicitationAction,
    ElicitationCapability, FormElicitationCapability, GetPromptRequestParams,
    ProgressNotificationParam, ProtocolVersion, ReadResourceRequestParams, ResourceContents,
    ResourceUpdatedNotificationParam, SubscribeRequestParams,
};
use rmcp::service::{
    ClientLifecycleMode, NotificationContext, RequestContext, RunningService,
    serve_client_with_lifecycle,
};
use rmcp::{ClientHandler, ErrorData, RoleClient, ServiceExt as _};
use serde_json::{Value, json};
use uf_auth::oauth2::Tokens;
use uf_core::collections::Collections;
use uf_core::db::LocalDb;
use uf_core::exec::HttpEngine;
use uf_core::realtime::Realtime;
use uf_core::script::ScriptPool;
use uf_core::secrets::{MemSecretStore, SecretStore as _, secret_key};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_mcp::{MAX_OUTPUT, Options, Server, Workspace};
use uf_model::collection::McpMode;
use uf_testkit::TestServer;

const API_KEY: &str = "cle-tres-secrete-42";
const PROD_KEY: &str = "cle-de-production-77";
/// Jetons OAuth 2 gardés par la collection.
const ACCESS: &str = "jeton-oauth-acces-1234";
const REFRESH: &str = "jeton-oauth-renouvellement-5678";

/// Un seul backend pour les tests en cours ; il s'arrête avec le dernier.
fn backend() -> Arc<TestServer> {
    static SERVER: Mutex<Weak<TestServer>> = Mutex::new(Weak::new());
    let mut shared = SERVER.lock().unwrap_or_else(PoisonError::into_inner);
    shared.upgrade().unwrap_or_else(|| {
        let started = Arc::new(TestServer::start().unwrap());
        *shared = Arc::downgrade(&started);
        started
    })
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Collection de test ; `mcp` : section du manifeste.
fn workspace(backend: &TestServer, root: &Path, mcp: &str, trusted: bool) -> Workspace {
    let url = backend.url();
    let file = |path: &str, text: &str| write(root, path, text);
    file(
        "ufetch.yaml",
        &format!("format: 1\nid: C1\nname: Shop\n{mcp}"),
    );
    file(
        "collection/_folder.yaml",
        "format: 1\nid: ROOT\nname: Shop\nheaders:\n  - { name: X-Api-Key, value: \"{{apiKey}}\" }\n",
    );
    file(
        "environments/dev.env.yaml",
        &format!(
            "format: 1\nid: E1\nname: Dev\nvariables:\n  - {{ name: baseUrl, value: \"{url}\" }}\n  - {{ name: wsUrl, value: \"{}\" }}\n  - {{ name: apiKey, secret: true }}\n",
            url.replace("http://", "ws://")
        ),
    );
    file(
        "environments/prod.env.yaml",
        &format!(
            "format: 1\nid: E2\nname: Prod\nprotected: true\nvariables:\n  - {{ name: baseUrl, value: \"{url}\" }}\n  - {{ name: apiKey, secret: true }}\n"
        ),
    );
    let request = |name: &str, id: &str, rest: &str| {
        file(
            &format!("collection/{name}"),
            &format!("format: 1\nid: {id}\nname: {id}\n{rest}"),
        );
    };
    request(
        "echo.req.yaml",
        "ECHO",
        "method: GET\nurl: \"{{baseUrl}}/anything/echo\"\n",
    );
    request(
        "create.req.yaml",
        "CREATE",
        "method: POST\nurl: \"{{baseUrl}}/anything/users\"\nbody: { type: json, content: '{\"name\":\"Ana\"}' }\n",
    );
    request(
        "large.req.yaml",
        "LARGE",
        "method: GET\nurl: \"{{baseUrl}}/json/large?items={{items}}\"\n",
    );
    request(
        "fail.req.yaml",
        "FAIL",
        "method: GET\nurl: \"{{baseUrl}}/status/500\"\ntests: []\n",
    );
    request(
        "chat.ws.yaml",
        "CHAT",
        "url: \"{{wsUrl}}/ws/echo\"\nmessages:\n  - { name: hello, content: \"bonjour {{apiKey}}\" }\n",
    );
    request(
        "graph.gql.yaml",
        "GRAPH",
        "url: \"{{baseUrl}}/graphql\"\ngraphql:\n  query: \"{ categories }\"\nauth: { type: bearer, token: test-graphql-admin }\n",
    );
    request("bus.mqtt.yaml", "BUS", "broker: \"mqtt://127.0.0.1:1\"\n");
    request(
        "soap.soap.yaml",
        "SOAP",
        "url: \"{{baseUrl}}/soap\"\nwsdl: specs/catalog.wsdl\nsoapVersion: \"1.1\"\nsoap:\n  service: CatalogService\n  operation: GetProduct\nenvelope: x\n",
    );
    file(
        "automations/auto.auto.yaml",
        "format: 1\nid: AUTO\nname: Auto\ninputs:\n  - { name: who, default: \"Ana\" }\nsteps:\n\
         \x20 - id: login\n    http: { method: POST, url: \"{{baseUrl}}/auth/login\", body: { type: json, content: '{\"username\":\"demo\",\"password\":\"demo\"}' } }\n    extract:\n      token: { from: body, path: $.token, secret: true }\n\
         \x20 - id: echo\n    http: { method: GET, url: \"{{baseUrl}}/anything/{{inputs.who}}?t={{steps.login.token}}\" }\n",
    );
    let engine = Arc::new(HttpEngine::start());
    for (query, path) in [
        ("wsdl", "specs/catalog.wsdl"),
        ("xsd=types", "specs/types.xsd"),
    ] {
        let bytes = uf_core::import::download(&engine, &format!("{url}/soap?{query}")).unwrap();
        file(
            path,
            &String::from_utf8(bytes)
                .unwrap()
                .replace("?xsd=types", "types.xsd"),
        );
    }
    let collections = Collections::in_memory().unwrap();
    let id = collections.add(root).unwrap().collection.row.id.clone();
    collections.set_trusted(&id, trusted).unwrap();
    let secrets = MemSecretStore::new();
    secrets
        .set(&secret_key(&id, "E1", "apiKey"), API_KEY)
        .unwrap();
    secrets
        .set(&secret_key(&id, "E2", "apiKey"), PROD_KEY)
        .unwrap();
    let tree = Tree::open(root);
    tree.reconcile().unwrap();
    let db = LocalDb::open(&root.join(".ufetch").join("local.db")).unwrap();
    let tokens = Tokens {
        access_token: ACCESS.into(),
        refresh_token: Some(REFRESH.into()),
        token_type: "Bearer".into(),
        expires_at: None,
        scope: None,
    };
    uf_core::oauth_tokens::save(&db, &secrets, &id, "item/ECHO", &tokens).unwrap();
    uf_core::variables::set_active_environment(tree.storage(), Some("E1")).unwrap();
    Workspace {
        id,
        tree: Arc::new(tree),
        settings: Arc::new(SettingsStore::new(SettingsFiles {
            install: None,
            user: root.join("absent.yaml"),
        })),
        collections: Arc::new(collections),
        secrets: Arc::new(secrets),
        realtime: Realtime {
            engine: Arc::new(uf_core::exec::realtime::RealtimeEngine::start()),
            http: engine.clone(),
        },
        engine,
        pool: Arc::new(ScriptPool::new(Some(1))),
        overrides: uf_core::runner::Overrides::default(),
    }
}

/// Client MCP : répond aux demandes d'accord et retient ce qui arrive.
#[derive(Clone, Default)]
struct Client {
    /// `None` : le client ne sait pas demander.
    accepts: Option<Arc<AtomicBool>>,
    asked: Arc<Mutex<Vec<String>>>,
    heard: Arc<Mutex<Vec<String>>>,
}

impl ClientHandler for Client {
    fn get_info(&self) -> ClientConfig {
        let mut info = ClientConfig::default();
        info.client_info.name = "agent <test>".into();
        if self.accepts.is_some() {
            info.capabilities.elicitation =
                Some(ElicitationCapability::new().with_form(FormElicitationCapability::new()));
        }
        info
    }

    async fn create_elicitation(
        &self,
        request: ElicitRequestParams,
        _: RequestContext<RoleClient>,
    ) -> Result<ElicitResult, ErrorData> {
        if let ElicitRequestParams::FormElicitationParams { message, .. } = request {
            self.asked.lock().unwrap().push(message);
        }
        let yes = self
            .accepts
            .as_ref()
            .is_some_and(|yes| yes.load(Ordering::SeqCst));
        Ok(ElicitResult::new(if yes {
            ElicitationAction::Accept
        } else {
            ElicitationAction::Decline
        }))
    }

    async fn on_progress(
        &self,
        params: ProgressNotificationParam,
        _: NotificationContext<RoleClient>,
    ) {
        self.heard
            .lock()
            .unwrap()
            .push(format!("progress {params:?}"));
    }

    async fn on_resource_updated(
        &self,
        params: ResourceUpdatedNotificationParam,
        _: NotificationContext<RoleClient>,
    ) {
        self.heard
            .lock()
            .unwrap()
            .push(format!("updated {}", params.uri));
    }
}

struct Fixture {
    root: PathBuf,
    client: Client,
    peer: RunningService<RoleClient, Client>,
    /// Avant le serveur : les moteurs ne se ferment pas depuis une tâche.
    runtime: tokio::runtime::Runtime,
    server: Server,
    tree: Arc<Tree>,
    backend: Arc<TestServer>,
    /// Tout ce que l'agent a reçu.
    seen: Mutex<String>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.stop();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn open(
    name: &str,
    mcp: &str,
    options: Options,
    client: Client,
    lifecycle: ClientLifecycleMode,
) -> Fixture {
    let root = dir(name);
    let backend = backend();
    let workspace = workspace(&backend, &root, mcp, true);
    let tree = workspace.tree.clone();
    let server = Server::new(vec![workspace], options);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let agent = server.agent();
    let peer = runtime.block_on(async {
        let (ours, theirs) = tokio::io::duplex(1 << 20);
        tokio::spawn(async move {
            if let Ok(running) = agent.serve(theirs).await {
                let _ = running.waiting().await;
            }
        });
        serve_client_with_lifecycle(client.clone(), ours, lifecycle)
            .await
            .unwrap()
    });
    Fixture {
        root,
        client,
        peer,
        runtime,
        server,
        tree,
        backend,
        seen: Mutex::default(),
    }
}

fn fixture(name: &str, mcp: &str, mode: McpMode) -> Fixture {
    let client = Client {
        accepts: Some(Arc::new(AtomicBool::new(true))),
        ..Client::default()
    };
    let options = Options {
        mode: Some(mode),
        ..Options::default()
    };
    open(name, mcp, options, client, ClientLifecycleMode::Initialize)
}

impl Fixture {
    /// Résultat structuré, ou message d'erreur.
    fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        let args = args.as_object().unwrap().clone();
        let params = CallToolRequestParams::new(tool.to_owned()).with_arguments(args);
        let result = self
            .runtime
            .block_on(self.peer.call_tool(params))
            .map_err(|error| error.to_string())?;
        let whole = serde_json::to_string(&result).unwrap();
        self.seen.lock().unwrap().push_str(&whole);
        let text = result.content[0].as_text().unwrap().text.clone();
        assert!(text.len() <= MAX_OUTPUT, "{tool} : {} octets", text.len());
        if result.is_error == Some(true) {
            return Err(text);
        }
        Ok(result.structured_content.unwrap())
    }

    #[track_caller]
    fn ok(&self, tool: &str, args: Value) -> Value {
        self.call(tool, args)
            .unwrap_or_else(|error| panic!("{tool} : {error}"))
    }

    #[track_caller]
    fn refused(&self, tool: &str, args: Value, with: &str) {
        let error = self.call(tool, args).unwrap_err();
        assert!(error.contains(with), "{error}");
    }

    fn read(&self, uri: &str) -> Result<(String, Value), String> {
        let read = self
            .runtime
            .block_on(self.peer.read_resource(ReadResourceRequestParams::new(uri)));
        let contents = read.map_err(|error| error.to_string())?.contents.remove(0);
        let ResourceContents::TextResourceContents { text, meta, .. } = contents else {
            panic!("texte attendu");
        };
        self.seen.lock().unwrap().push_str(&text);
        Ok((text, meta.map(|meta| json!(meta)).unwrap_or_default()))
    }

    fn wait(&self, what: &str) {
        let end = Instant::now() + Duration::from_secs(10);
        while !self
            .client
            .heard
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains(what))
        {
            assert!(
                Instant::now() < end,
                "{what} : {:?}",
                self.client.heard.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Aucun secret n'est passé, sous aucune forme.
    fn no_secret(&self, extra: &[&str]) {
        use base64::Engine as _;
        let heard = self.client.heard.lock().unwrap().join("\n");
        let asked = self.client.asked.lock().unwrap().join("\n");
        let seen = format!("{}{heard}{asked}", self.seen.lock().unwrap());
        for secret in [API_KEY, PROD_KEY, ACCESS, REFRESH].iter().chain(extra) {
            let encoded = base64::engine::general_purpose::STANDARD_NO_PAD.encode(secret);
            assert!(
                !seen.contains(secret) && !seen.contains(&encoded),
                "secret visible : {secret}"
            );
        }
    }
}

#[test]
fn reading_tools_describe_the_collection_without_its_secrets() {
    let fx = fixture("read", "", McpMode::ReadOnly);
    let tools = fx.runtime.block_on(fx.peer.list_all_tools()).unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    assert!(names.contains(&"list_requests") && !names.contains(&"send_request"));
    for tool in &tools {
        assert!(
            tool.description
                .as_ref()
                .is_some_and(|text| text.len() > 20),
            "{}",
            tool.name
        );
        assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
        assert!(tool.output_schema.is_some(), "{}", tool.name);
    }

    assert_eq!(
        fx.ok("list_collections", json!({}))["items"][0]["name"],
        "Shop"
    );
    let info = fx.ok("workspace_info", json!({}));
    assert_eq!(
        (&info["requests"], &info["activeEnvironment"], &info["mode"]),
        (&json!(8), &json!("Dev"), &json!("read-only"))
    );
    assert_eq!(
        info["environments"],
        json!(["Dev"]),
        "un environnement protégé n'est pas offert"
    );
    let listed = fx.ok("list_requests", json!({ "query": "users" }));
    assert_eq!(listed["items"][0]["url"], "{{baseUrl}}/anything/users");
    assert_eq!(
        fx.ok("list_requests", json!({ "protocol": "ws" }))["items"][0]["id"],
        "CHAT"
    );
    let raw = fx.ok("get_request", json!({ "id": "ECHO" }));
    assert_eq!(raw["definition"]["url"], "{{baseUrl}}/anything/echo");
    let resolved = fx
        .ok(
            "get_request",
            json!({ "id": "collection/echo.req.yaml", "resolved": true }),
        )
        .to_string();
    assert!(
        resolved.contains(fx.backend.url()) && resolved.contains("secret:apiKey"),
        "{resolved}"
    );
    assert_eq!(
        fx.ok("list_environments", json!({}))["items"][0]["name"],
        "Dev"
    );
    let env = fx.ok("get_environment", json!({ "name": "Dev" }));
    assert_eq!(
        env["variables"][2],
        json!({ "name": "apiKey", "secret": true, "defined": true })
    );
    fx.refused("get_environment", json!({ "name": "Prod" }), "Prod");
    assert_eq!(
        fx.ok("search", json!({ "text": "bonjour" }))["items"][0]["id"],
        "CHAT"
    );
    assert_eq!(
        fx.ok("list_automations", json!({}))["items"][0]["id"],
        "AUTO"
    );
    assert_eq!(
        fx.ok("get_automation", json!({ "id": "AUTO" }))["definition"]["steps"][1]["id"],
        "echo"
    );
    assert_eq!(fx.ok("get_history", json!({}))["items"], json!([]));
    let code = fx
        .ok("generate_code", json!({ "id": "ECHO", "language": "curl" }))
        .to_string();
    assert!(code.contains("anything/echo"), "{code}");
    let operations = fx
        .ok(
            "list_soap_operations",
            json!({ "id": "specs/catalog.wsdl" }),
        )
        .to_string();
    assert!(operations.contains("GetProduct"), "{operations}");
    let described = fx.ok(
        "describe_soap_operation",
        json!({ "id": "SOAP", "operation": "GetProduct" }),
    );
    assert!(
        described["envelope"]
            .as_str()
            .unwrap()
            .contains("GetProductRequest")
    );

    fx.refused("send_request", json!({ "id": "ECHO" }), "execute");
    fx.refused("get_request", json!({ "id": "absent" }), "absent");
    fx.refused("get_request", json!({ "id": "ECHO", "nope": 1 }), "nope");
    assert!(fx.call("nope", json!({})).is_err());

    let resources = fx.runtime.block_on(fx.peer.list_all_resources()).unwrap();
    for resource in &resources {
        assert!(fx.read(&resource.uri).is_ok(), "{}", resource.uri);
    }
    assert!(resources.iter().any(|r| r.uri == "ufetch://requests/ECHO"));
    assert_eq!(
        fx.runtime
            .block_on(fx.peer.list_all_resource_templates())
            .unwrap()
            .len(),
        7
    );
    let error = fx.read("ufetch://environments/Prod").unwrap_err();
    assert!(error.contains("Prod"), "{error}");
    assert!(fx.read("ufetch://requests/absent").is_err());

    let prompts = fx.runtime.block_on(fx.peer.list_all_prompts()).unwrap();
    assert_eq!(prompts.len(), 4);
    let args = json!({ "id": "ECHO" }).as_object().unwrap().clone();
    let asked = GetPromptRequestParams::new("tester_endpoint").with_arguments(args);
    let prompt = fx.runtime.block_on(fx.peer.get_prompt(asked)).unwrap();
    assert!(serde_json::to_string(&prompt).unwrap().contains("ECHO"));
    fx.no_secret(&[]);
}

#[test]
fn sending_keeps_secrets_and_is_recorded() {
    let fx = fixture("send", "", McpMode::Execute);
    let sent = fx.ok("send_request", json!({ "id": "ECHO" }));
    assert_eq!(sent["status"], 200);
    // Le backend a bien reçu la clé ; l'agent la voit masquée dans l'écho.
    let echo: Value = serde_json::from_str(sent["body"]["text"].as_str().unwrap()).unwrap();
    assert_eq!(echo["headers"]["x-api-key"], "••••");

    let changed = json!({
        "id": "CREATE",
        "variables": { "who": "Zoe" },
        "override": { "headers": [{ "name": "X-Who", "value": "{{who}}" }] },
        "select": "$.headers['x-who']",
    });
    assert_eq!(
        fx.ok("send_request", changed)["body"]["selected"],
        json!(["Zoe"])
    );
    let select = json!({ "id": "CREATE", "select": "$.method" });
    let second = fx.ok("send_request", select);
    assert_eq!(second["body"]["selected"], json!(["POST"]));
    fx.refused(
        "send_request",
        json!({ "id": "ECHO", "override": { "auth": { "type": "none" } } }),
        "auth",
    );
    fx.refused("send_request", json!({ "id": "BUS" }), "realtime_connect");
    // Un serveur qui renvoie les jetons OAuth ne les montre pas à l'agent.
    let leak = json!({ "id": "CREATE", "override": { "body": { "type": "json", "content": format!("[\"{ACCESS}\",\"{REFRESH}\"]") } } });
    assert_eq!(fx.ok("send_request", leak)["status"], 200);
    // Détourner la clé vers un autre serveur, par l'URL ou par une variable.
    for steal in [
        json!({ "id": "ECHO", "override": { "url": "http://example.org/" } }),
        json!({ "id": "ECHO", "variables": { "baseUrl": "http://example.org" } }),
    ] {
        fx.refused("send_request", steal, "example.org");
    }

    let adhoc = json!({ "request": { "method": "PUT", "url": "{{baseUrl}}/anything/x" }, "select": "$.method" });
    assert_eq!(
        fx.ok("send_adhoc_request", adhoc)["body"]["selected"],
        json!(["PUT"])
    );
    fx.refused(
        "send_adhoc_request",
        json!({ "request": { "url": "http://example.org/{{apiKey}}" } }),
        "example.org",
    );

    let history = fx.ok("get_history", json!({}));
    let first = &history["items"][0];
    assert_eq!(first["origin"], "mcp:agent test");
    let id = sent["historyId"].as_str().unwrap();
    let entry = fx.ok("get_history_entry", json!({ "id": id }));
    assert_eq!(entry["status"], 200.0);
    let diff = fx.ok(
        "diff_responses",
        json!({ "left": id, "right": second["historyId"] }),
    );
    assert!(diff["count"].as_u64().unwrap() > 0);

    // Journal local : chaque appel, refus compris.
    let db = LocalDb::open(&fx.root.join(".ufetch").join("local.db")).unwrap();
    let calls = db.agent_calls(100).unwrap();
    assert_eq!(calls[0].tool, "diff_responses");
    assert!(
        calls
            .iter()
            .any(|call| call.error.as_deref() == Some("mcp-host-forbidden"))
    );
    assert!(
        calls
            .iter()
            .all(|call| call.client == "agent test" && !call.params.contains(API_KEY))
    );
    fx.no_secret(&[]);
}

#[test]
fn a_huge_response_stays_short_and_can_be_read_whole() {
    let fx = fixture("large", "", McpMode::Execute);
    let sent = fx.ok(
        "send_request",
        json!({ "id": "LARGE", "variables": { "items": "600000" } }),
    );
    let body = &sent["body"];
    let size = body["size"].as_u64().unwrap() as usize;
    assert!(size > 50 << 20, "{size}");
    assert_eq!(body["truncated"], true);
    assert!(body["structure"].is_array(), "{}", body["structure"]);
    let uri = body["resource"].as_str().unwrap();
    let mut whole = String::with_capacity(size);
    let mut offset = 0;
    loop {
        let read =
            fx.runtime.block_on(
                fx.peer
                    .read_resource(ReadResourceRequestParams::new(format!(
                        "{uri}?offset={offset}&length=262144"
                    ))),
            );
        let ResourceContents::TextResourceContents { text, meta, .. } =
            read.unwrap().contents.remove(0)
        else {
            panic!("texte attendu");
        };
        whole.push_str(&text);
        let meta = json!(meta);
        assert_eq!(meta["total"], size);
        match meta["nextOffset"].as_u64() {
            Some(next) => offset = next,
            None => break,
        }
    }
    assert_eq!(whole.len(), size);
    assert_eq!(
        serde_json::from_str::<Vec<serde::de::IgnoredAny>>(&whole)
            .unwrap()
            .len(),
        600_000
    );
    let id = sent["historyId"].as_str().unwrap();
    let page = fx.ok(
        "get_history_entry",
        json!({ "id": id, "offset": 1000, "length": 50 }),
    );
    assert_eq!(page["body"]["text"], whole[1000..1050]);
}

#[test]
fn environments_methods_and_consent_are_enforced() {
    let mcp = "mcp:\n  environments: [Dev, Prod]\n  readOnlyEnvironments: [Dev]\n";
    let fx = fixture("rights", mcp, McpMode::Execute);
    assert_eq!(
        fx.ok("send_request", json!({ "id": "ECHO" }))["status"],
        200
    );
    assert!(fx.client.asked.lock().unwrap().is_empty());
    fx.refused("send_request", json!({ "id": "CREATE" }), "POST");
    fx.refused(
        "send_adhoc_request",
        json!({ "request": { "method": "DELETE", "url": "{{baseUrl}}/anything" } }),
        "DELETE",
    );
    fx.refused(
        "send_request",
        json!({ "id": "CREATE", "override": { "method": "PURGE" } }),
        "PURGE",
    );
    fx.refused("realtime_connect", json!({ "id": "CHAT" }), "read-only");
    // Protégé : l'utilisateur donne son accord à chaque envoi.
    assert_eq!(
        fx.ok(
            "send_request",
            json!({ "id": "CREATE", "environment": "Prod" })
        )["status"],
        200
    );
    let asked = fx.client.asked.lock().unwrap().join("");
    assert!(
        asked.contains("agent test") && asked.contains("send_request") && asked.contains("Prod"),
        "{asked}"
    );
    fx.client
        .accepts
        .as_ref()
        .unwrap()
        .store(false, Ordering::SeqCst);
    fx.refused(
        "send_request",
        json!({ "id": "ECHO", "environment": "Prod" }),
        "refused",
    );
    fx.refused(
        "run_collection",
        json!({ "environment": "Prod" }),
        "refused",
    );
    fx.refused(
        "create_request",
        json!({ "name": "x", "definition": {} }),
        "write",
    );
    fx.no_secret(&[]);
}

#[test]
fn an_untrusted_collection_cannot_extend_the_rights() {
    let backend = backend();
    let root = dir("untrusted");
    let mcp = "mcp:\n  mode: write\n  environments: [Dev, Prod]\n  allowedHosts: [example.org]\n  confirm: []\n";
    let server = Server::new(
        vec![workspace(&backend, &root, mcp, false)],
        Options::default(),
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let call = |tool: &str, args: Value| {
        let agent = server.agent();
        runtime.block_on(async {
            let (ours, theirs) = tokio::io::duplex(1 << 16);
            tokio::spawn(async move { agent.serve(theirs).await.unwrap().waiting().await });
            let client = Client::default().serve(ours).await.unwrap();
            let params = CallToolRequestParams::new(tool.to_owned())
                .with_arguments(args.as_object().unwrap().clone());
            serde_json::to_string(&client.call_tool(params).await.unwrap()).unwrap()
        })
    };
    assert!(call("workspace_info", json!({})).contains("execute"));
    assert!(call("delete_request", json!({ "id": "ECHO" })).contains("write"));
    assert!(
        call(
            "send_request",
            json!({ "id": "ECHO", "environment": "Prod" })
        )
        .contains("closed to agents")
    );
    let adhoc = json!({ "request": { "url": "http://example.org/" } });
    assert!(call("send_adhoc_request", adhoc).contains("cannot reach"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn writing_validates_and_asks() {
    let fx = fixture("write", "", McpMode::Write);
    let definition = json!({
        "method": "POST",
        "url": "{{baseUrl}}/anything/new",
        "body": { "type": "json", "content": "{}" },
    });
    let created = fx.ok(
        "create_request",
        json!({ "name": "Neuve", "definition": definition }),
    );
    let (id, path) = (
        created["id"].as_str().unwrap(),
        created["path"].as_str().unwrap(),
    );
    assert!(fx.root.join(path).is_file());
    assert_eq!(
        fx.ok("send_request", json!({ "id": id, "select": "$.method" }))["body"]["selected"],
        json!(["POST"])
    );
    let updated = fx.ok(
        "update_request",
        json!({ "id": id, "changes": { "method": "PATCH" } }),
    );
    assert_eq!(
        (&updated["id"], &updated["definition"]["method"]),
        (&created["id"], &json!("PATCH"))
    );
    assert_eq!(updated["definition"]["url"], "{{baseUrl}}/anything/new");
    fx.refused(
        "update_request",
        json!({ "id": id, "changes": { "id": "ECHO" } }),
        "id",
    );
    let bad = json!({ "name": "Cassee", "definition": { "body": { "type": "inconnu" } } });
    assert!(fx.call("create_request", bad).is_err());
    assert!(
        !fx.ok("list_requests", json!({}))
            .to_string()
            .contains("Cassee")
    );

    let steps = json!([{ "id": "one", "request": id }]);
    let auto = fx.ok(
        "create_automation",
        json!({ "name": "Suite", "definition": { "steps": steps } }),
    );
    let plan = fx.ok(
        "run_automation",
        json!({ "id": auto["id"], "dryRun": true }),
    );
    assert_eq!(plan["requests"][0]["url"], "{{baseUrl}}/anything/new");
    fx.ok(
        "update_automation",
        json!({ "id": auto["id"], "changes": { "docs": "Vérifie" } }),
    );
    let twice = json!([{ "id": "one", "request": id }, { "id": "one", "request": id }]);
    assert!(
        fx.call(
            "update_automation",
            json!({ "id": auto["id"], "changes": { "steps": twice } })
        )
        .is_err()
    );
    assert_eq!(
        fx.ok("get_automation", json!({ "id": auto["id"] }))["definition"]["docs"],
        "Vérifie"
    );

    fx.ok(
        "set_variable",
        json!({ "name": "page", "value": "3", "environment": "Dev" }),
    );
    fx.refused(
        "set_variable",
        json!({ "name": "apiKey", "value": "x", "environment": "Dev" }),
        "apiKey",
    );
    let curl = json!({ "text": "curl https://api.example.com/users -H 'Accept: application/json'", "fileName": "a.sh" });
    fx.ok("import", curl);
    assert!(
        fx.ok("list_requests", json!({ "query": "api.example.com" }))
            .to_string()
            .contains("users")
    );
    let exported = fx.ok("export", json!({ "format": "postman" }));
    let file = exported["files"][0].as_str().unwrap();
    assert!(file.starts_with("exports/") && fx.root.join(file).is_file());
    assert!(
        fx.call("export", json!({ "format": "postman" })).is_err(),
        "rien n'est écrasé"
    );

    // La spécification liée : relue, puis ses écarts choisis un à un.
    let manifest = std::fs::read_to_string(fx.root.join("ufetch.yaml")).unwrap();
    write(
        &fx.root,
        "ufetch.yaml",
        &format!("{manifest}\nspec: specs/shop.yaml\n"),
    );
    write(
        &fx.root,
        "specs/shop.yaml",
        "openapi: 3.1.0\ninfo: { title: Shop }\npaths:\n  /stock:\n    get:\n      operationId: getStock\n      summary: Stock\n      responses: { '200': { description: ok } }\n",
    );
    let checked = fx.ok("check_spec", json!({}));
    assert_eq!(checked["files"][0]["path"], "specs/shop.yaml");
    assert!(checked.to_string().contains("version"), "{checked}");
    assert!(
        fx.call("check_spec", json!({ "path": "environments/dev.env.yaml" }))
            .is_err()
    );
    assert!(fx.read("ufetch://specs/shop.yaml").is_ok());
    assert!(
        fx.read("ufetch://specs/..%2Fenvironments%2Fdev.env.yaml")
            .is_err()
    );
    let listed = fx.ok("sync_from_spec", json!({}));
    let change = &listed["changes"][0];
    assert_eq!(
        (&change["kind"], &change["route"]),
        (&json!("added"), &json!("/stock"))
    );
    let synced = fx.ok("sync_from_spec", json!({ "operations": [change["key"]] }));
    assert_eq!(synced["applied"]["added"], 1);
    assert_eq!(synced["changes"], json!([]));
    assert_eq!(
        fx.ok("list_requests", json!({ "query": "stock" }))["items"][0]["name"],
        "Stock"
    );

    fx.ok("delete_request", json!({ "id": id }));
    assert!(!fx.root.join(path).exists());
    fx.client
        .accepts
        .as_ref()
        .unwrap()
        .store(false, Ordering::SeqCst);
    fx.refused("delete_request", json!({ "id": "ECHO" }), "refused");
    assert!(fx.root.join("collection/echo.req.yaml").is_file());
    fx.no_secret(&[]);
}

#[test]
fn runs_are_followed_to_their_end() {
    let fx = fixture("runs", "", McpMode::Execute);
    let run = fx.ok(
        "run_automation",
        json!({ "id": "AUTO", "inputs": { "who": "Zoe" } }),
    );
    let id = run["run"]["runId"].as_str().unwrap();
    let uri = run["run"]["report"].as_str().unwrap();
    #[expect(deprecated, reason = "abonnement du protocole avec session")]
    fx.runtime.block_on(async {
        fx.peer
            .subscribe(SubscribeRequestParams::new(uri))
            .await
            .unwrap();
        fx.peer
            .subscribe(SubscribeRequestParams::new("ufetch://requests/ECHO"))
            .await
            .unwrap();
    });
    let done = fx.ok("get_run", json!({ "runId": id, "waitMs": 30_000 }));
    assert_eq!(done["state"], "passed", "{done}");
    let (report, _) = fx.read(uri).unwrap();
    assert!(report.contains("\"outcome\":\"passed\""), "{report}");
    let log = fx
        .backend
        .admin("GET", "/log?path=/anything/Zoe", None)
        .unwrap()
        .body;
    let token = log
        .split("\"t\": \"")
        .nth(1)
        .unwrap_or_else(|| panic!("{log}"));
    let token = token.split('"').next().unwrap().to_owned();
    assert!(token.len() > 8, "{log}");
    fx.no_secret(&[&token]);

    let echo = fx.root.join("collection/echo.req.yaml");
    let text = std::fs::read_to_string(&echo).unwrap();
    std::fs::write(&echo, text.replace("anything/echo", "anything/autre")).unwrap();
    fx.server.files_changed();
    fx.wait("updated ufetch://requests/ECHO");

    let run = fx.ok("run_collection", json!({ "iterations": 1 }));
    let id = run["run"]["runId"].as_str().unwrap();
    let done = fx.ok("get_run", json!({ "runId": id, "waitMs": 60_000 }));
    assert_ne!(done["state"], "running", "{done}");
    let run = fx.ok("run_automation", json!({ "id": "AUTO", "delayMs": 1_500 }));
    fx.ok(
        "get_run",
        json!({ "runId": run["run"]["runId"], "waitMs": 15_000 }),
    );
    fx.wait("progress");
    let run = fx.ok("run_automation", json!({ "id": "AUTO", "delayMs": 20_000 }));
    let id = run["run"]["runId"].as_str().unwrap();
    fx.ok("cancel_run", json!({ "runId": id }));
    assert_eq!(
        fx.ok("get_run", json!({ "runId": id, "waitMs": 15_000 }))["state"],
        "stopped"
    );
    fx.refused("get_run", json!({ "runId": "absent" }), "absent");
    fx.no_secret(&[&token]);
}

#[test]
fn an_input_cannot_send_the_key_elsewhere() {
    let fx = fixture("aims", "", McpMode::Execute);
    write(
        &fx.root,
        "automations/aim.auto.yaml",
        "format: 1\nid: AIM\nname: Aim\ninputs:\n  - { name: host }\nsteps:\n  - id: a\n    http: { method: GET, url: \"http://{{inputs.host}}/anything\" }\n",
    );
    fx.tree.reconcile().unwrap();
    let run = fx.call(
        "run_automation",
        json!({ "id": "automations/aim.auto.yaml", "inputs": { "host": "example.org" } }),
    );
    let id = run.unwrap()["run"]["runId"].as_str().unwrap().to_owned();
    let done = fx.ok("get_run", json!({ "runId": id, "waitMs": 20_000 }));
    assert_eq!(done["state"], "failed");
    assert!(done.to_string().contains("cannot reach"), "{done}");
}

#[test]
fn protocols_go_through_the_same_tools() {
    let fx = fixture("protocols", "", McpMode::Execute);
    let root = fx
        .ok("graphql_schema", json!({ "id": "GRAPH" }))
        .to_string();
    assert!(root.contains("categories"), "{root}");
    let product = fx
        .ok(
            "graphql_schema",
            json!({ "id": "GRAPH", "type": "Product" }),
        )
        .to_string();
    assert!(product.contains("price"), "{product}");
    let query = json!({ "id": "GRAPH", "query": "{ categories }" });
    let sent = fx.ok("send_graphql", query);
    assert_eq!(sent["status"], 200, "{sent}");
    let soap = json!({ "id": "SOAP", "operation": "GetProduct", "parameters": { "id": 3 } });
    let sent = fx.ok("send_soap", soap);
    assert!(
        sent["body"]["text"]
            .as_str()
            .unwrap()
            .contains("GetProductResponse"),
        "{sent}"
    );
    assert!(
        fx.call(
            "send_soap",
            json!({ "id": "SOAP", "operation": "GetProduct", "parameters": { "id": "abc" } })
        )
        .is_err()
    );
    let lines = json!([{ "@productId": 1, "@quantity": 2 }, { "@productId": 2, "@quantity": 3 }]);
    let order = json!({ "customer": "Ana & Zoe", "line": lines });
    let order = json!({ "id": "SOAP", "operation": "CreateOrder", "parameters": order, "select": "//*[local-name()='lines']" });
    assert_eq!(fx.ok("send_soap", order)["body"]["selected"], json!(["2"]));

    let open = fx.ok(
        "realtime_connect",
        json!({ "id": "CHAT", "maxSeconds": 20 }),
    );
    let id = open["connectionId"].as_str().unwrap();
    assert_eq!(open["state"], "open");
    fx.ok(
        "realtime_send",
        json!({ "connectionId": id, "text": "salut" }),
    );
    let heard = fx.ok(
        "realtime_wait",
        json!({ "connectionId": id, "contains": "salut", "timeoutMs": 10_000 }),
    );
    assert_eq!(
        (
            &heard["timedOut"],
            heard["messages"].as_array().unwrap().len()
        ),
        (&json!(false), 1),
        "{heard}"
    );
    fx.ok(
        "realtime_send",
        json!({ "connectionId": id, "name": "hello" }),
    );
    let after = heard["lastSeq"].clone();
    let heard = fx.ok(
        "realtime_wait",
        json!({ "connectionId": id, "after": after, "contains": "bonjour" }),
    );
    assert!(heard.to_string().contains("bonjour ••••"), "{heard}");
    let none = fx.ok(
        "realtime_wait",
        json!({ "connectionId": id, "contains": "jamais", "timeoutMs": 200 }),
    );
    assert_eq!(none["timedOut"], true);
    assert_eq!(
        fx.ok("realtime_list", json!({}))["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        fx.ok("realtime_messages", json!({ "connectionId": id }))
            .to_string()
            .contains("salut")
    );
    fx.ok("realtime_close", json!({ "connectionId": id }));
    fx.refused(
        "realtime_send",
        json!({ "connectionId": id, "text": "x" }),
        id,
    );
    fx.no_secret(&[]);
}

#[test]
fn the_sessionless_protocol_asks_and_keeps_connections() {
    let client = Client {
        accepts: Some(Arc::new(AtomicBool::new(true))),
        ..Client::default()
    };
    let options = Options {
        mode: Some(McpMode::Write),
        ..Options::default()
    };
    let lifecycle = ClientLifecycleMode::Discover {
        preferred_versions: vec![ProtocolVersion::V_2026_07_28],
    };
    let fx = open("sessionless", "", options, client, lifecycle);
    fx.ok("delete_request", json!({ "id": "ECHO" }));
    assert_eq!(fx.client.asked.lock().unwrap().len(), 1);
    fx.client
        .accepts
        .as_ref()
        .unwrap()
        .store(false, Ordering::SeqCst);
    fx.refused("delete_request", json!({ "id": "CREATE" }), "refused");
    let open = fx.ok("realtime_connect", json!({ "id": "CHAT" }));
    fx.ok(
        "realtime_send",
        json!({ "connectionId": open["connectionId"], "text": "salut" }),
    );
    fx.no_secret(&[]);
}

/// Requête HTTP brute : statut et réponse.
fn raw(address: &str, headers: &str, body: &str) -> String {
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "POST /mcp HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n{headers}\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = Vec::new();
    let _ = stream.read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn http_asks_for_the_token_and_refuses_web_pages() {
    let backend = backend();
    let root = dir("http");
    let server = Server::new(
        vec![workspace(&backend, &root, "", true)],
        Options::default(),
    );
    let http = server.serve_http(0).unwrap();
    let url = http.url();
    let address = url
        .strip_prefix("http://")
        .unwrap()
        .strip_suffix("/mcp")
        .unwrap();
    assert!(address.starts_with("127.0.0.1:"));
    let hello = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "raw", "version": "1" } },
    })
    .to_string();
    let good = format!("Authorization: Bearer {}\r\n", http.token());
    let status = |headers: &str| {
        raw(address, headers, &hello)
            .lines()
            .next()
            .unwrap()
            .to_owned()
    };
    assert!(status("").contains("401"));
    assert!(status("Authorization: Bearer faux\r\n").contains("401"));
    assert!(status(&format!("{good}Origin: https://evil.example\r\n")).contains("403"));
    let answer = raw(address, &good, &hello);
    assert!(
        answer.starts_with("HTTP/1.1 200") && answer.contains("u-fetch"),
        "{answer}"
    );
    assert!(
        server
            .serve_http(address.rsplit(':').next().unwrap().parse().unwrap())
            .is_err(),
        "port pris"
    );
    drop(http);
    assert!(std::net::TcpStream::connect(address).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

/// L'assistant interne (plan 63) voit exactement les outils autorisés par la
/// politique MCP de la collection, et lit par le même arbre.
#[test]
fn assistant_host_reuses_the_mcp_policy() {
    use uf_core::assistant::Host as _;

    let root = dir("assistant-host");
    let backend = backend();
    let workspace = workspace(&backend, &root, "mcp:\n  mode: read-only\n", true);
    let server = Server::new(vec![workspace], Options::default());
    let tools = server.tools(None).unwrap();
    assert!(!tools.is_empty());
    assert!(tools.iter().all(|tool| !tool.write));
    assert!(
        tools
            .iter()
            .any(|tool| tool.definition.name == "get_request")
    );
    assert!(
        tools
            .iter()
            .all(|tool| tool.definition.name != "create_request")
    );
    assert!(
        server
            .read(None, "collection/echo.req.yaml")
            .unwrap()
            .is_some()
    );
    assert!(
        server
            .read(None, "collection/absente.req.yaml")
            .unwrap()
            .is_none()
    );
    // Un appel refusé par le mode de la collection l'est aussi pour l'assistant.
    let refused = server.call(None, "create_request", &json!({})).unwrap_err();
    assert!(matches!(
        refused.code.as_str(),
        "mcp-mode" | "mcp-tool-unknown"
    ));
    let _ = std::fs::remove_dir_all(&root);
}
