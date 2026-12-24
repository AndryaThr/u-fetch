//! Assistant IA local (plan 63) : externe désactivé par défaut, boucle d'outils
//! MCP, masquage des secrets et propositions en attente de confirmation.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use uf_core::assistant::{self, Host, Model, Options, Proposal, Request, ToolSpec};
use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::exec::llm::{LlmCall, LlmReply};
use uf_core::runner::Pipeline;
use uf_core::script::ScriptPool;
use uf_core::secrets::{MemSecretStore, SecretStore};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_model::CoreError;
use uf_model::node::Node;
use uf_model::protocol::{Any, LlmRequest, LlmTool};
use uf_model::settings::{AppSettings, builtin};
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

const SECRET: &str = "sk-super-secret-value-0123456789";

fn empty_tool(name: &str) -> LlmTool {
    LlmTool {
        name: name.to_owned(),
        description: Some("test".to_owned()),
        input_schema: Some(Any(Node::plain("json"))),
        extra: Default::default(),
    }
}

#[derive(Default)]
struct FakeHost {
    calls: Mutex<Vec<String>>,
    existing: Mutex<Option<String>>,
}

impl Host for FakeHost {
    fn tools(&self, _collection: Option<&str>) -> Result<Vec<ToolSpec>, CoreError> {
        Ok(vec![
            ToolSpec {
                definition: empty_tool("list_things"),
                write: false,
            },
            ToolSpec {
                definition: empty_tool("write_thing"),
                write: true,
            },
        ])
    }

    fn call(
        &self,
        _collection: Option<&str>,
        name: &str,
        arguments: &Value,
    ) -> Result<Value, CoreError> {
        self.calls.lock().unwrap().push(name.to_owned());
        Ok(json!({ "items": ["alpha"], "arguments": arguments }))
    }

    fn read(&self, _collection: Option<&str>, _path: &str) -> Result<Option<String>, CoreError> {
        Ok(self.existing.lock().unwrap().clone())
    }

    fn check(
        &self,
        _collection: Option<&str>,
        _path: &str,
        _content: &str,
    ) -> Result<Vec<String>, CoreError> {
        Ok(Vec::new())
    }
}

struct Scripted {
    replies: Mutex<Vec<LlmReply>>,
    sent: Mutex<Vec<String>>,
}

impl Scripted {
    fn new(replies: Vec<LlmReply>) -> Self {
        Self {
            replies: Mutex::new(replies),
            sent: Mutex::new(Vec::new()),
        }
    }
}

impl Model for Scripted {
    fn complete(&self, request: &LlmRequest) -> Result<LlmReply, CoreError> {
        self.sent.lock().unwrap().push(format!("{request:?}"));
        Ok(self.replies.lock().unwrap().remove(0))
    }
}

fn reply(text: &str, calls: Vec<LlmCall>) -> LlmReply {
    LlmReply {
        text: text.to_owned(),
        calls,
        ..LlmReply::default()
    }
}

fn call(id: &str, name: &str, arguments: Value) -> LlmCall {
    LlmCall {
        id: id.to_owned(),
        name: name.to_owned(),
        arguments: arguments.to_string(),
    }
}

fn enabled() -> AppSettings {
    let mut settings = builtin("0.1.0");
    let assistant = settings.assistant.as_mut().unwrap();
    assistant.enabled = true;
    assistant.model = Some("factice".to_owned());
    settings
}

const NEW_REQUEST: &str = "format: 1\nid: R1\nname: Hello\nmethod: POST\nurl: https://example.test/hello\nauthorization: none\n";

#[test]
fn default_settings_never_call_a_model() {
    let settings = builtin("0.1.0");
    let error = assistant::options(&settings, Some(SECRET.to_owned()), Vec::new()).unwrap_err();
    assert_eq!(error.code, "assistant-disabled");

    // Le garde-fou de la boucle refuse aussi une configuration fabriquée à la main.
    let options = Options {
        enabled: false,
        provider: settings.assistant.as_ref().unwrap().provider,
        url: None,
        model: "factice".to_owned(),
        api_key: None,
        max_steps: 1,
        secrets: Vec::new(),
    };
    let model = Scripted::new(vec![reply("jamais", Vec::new())]);
    let host = FakeHost::default();
    let error = assistant::run(
        &options,
        &host,
        &model,
        &Request {
            prompt: "Bonjour".to_owned(),
            context: None,
            collection: None,
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "assistant-disabled");
    assert!(model.sent.lock().unwrap().is_empty());
}

#[test]
fn the_loop_uses_mcp_tools_and_only_proposes_writes() {
    let host = FakeHost::default();
    *host.existing.lock().unwrap() = Some(
        "format: 1\nid: R1\nname: Hello\nmethod: GET\nurl: https://example.test/hello\n".to_owned(),
    );
    let options =
        assistant::options(&enabled(), Some("cle".to_owned()), vec![SECRET.to_owned()]).unwrap();
    let model = Scripted::new(vec![
        reply(
            "Je regarde.",
            vec![call("c1", "list_things", json!({ "all": true }))],
        ),
        reply("", vec![call("c2", "write_thing", json!({}))]),
        reply(
            "",
            vec![call(
                "c3",
                "propose_change",
                json!({ "path": "collection/hello.req.yaml", "content": NEW_REQUEST }),
            )],
        ),
        reply("La proposition est prête.", Vec::new()),
    ]);
    let outcome = assistant::run(
        &options,
        &host,
        &model,
        &Request {
            prompt: format!("Corrige la requête, mon secret est {SECRET}."),
            context: None,
            collection: Some("C1".to_owned()),
        },
    )
    .unwrap();

    assert_eq!(outcome.text, "La proposition est prête.");
    assert_eq!(outcome.steps, 4);
    assert_eq!(outcome.stopped, "done");
    assert_eq!(host.calls.lock().unwrap().as_slice(), ["list_things"]);
    assert_eq!(outcome.proposals.len(), 1);
    let proposal = &outcome.proposals[0];
    assert_eq!(proposal.path, "collection/hello.req.yaml");
    assert_eq!(proposal.kind, "request");
    assert_eq!(proposal.after, NEW_REQUEST);
    assert!(proposal.before.is_some());
    assert!(
        proposal
            .changes
            .iter()
            .any(|change| change.path == "method" && change.after.as_deref() == Some("POST")),
        "{:?}",
        proposal.changes
    );
    assert!(proposal.patch.contains("+method: POST"));
    assert!(proposal.validation.is_empty());

    // Chaque envoi au modèle est dépouillé du secret.
    for sent in model.sent.lock().unwrap().iter() {
        assert!(!sent.contains(SECRET), "{sent}");
        assert!(sent.contains("••••"));
    }
}

#[test]
fn propose_dry_runs_and_produces_a_new_file_diff() {
    let host = FakeHost::default();
    let proposal = assistant::propose(
        &host,
        None,
        &json!({ "path": "collection/new.req.yaml", "content": NEW_REQUEST }),
    )
    .unwrap();
    assert!(proposal.before.is_none());
    assert_eq!(proposal.after, NEW_REQUEST);
    assert!(
        proposal
            .changes
            .iter()
            .any(|c| c.kind == uf_store::semantic::ChangeKind::Added)
    );
    let patch = Proposal {
        id: "x".into(),
        ..proposal.clone()
    };
    assert!(patch.patch.contains("+method: POST"));

    // Un chemin hors collection ou un contenu invalide est refusé.
    let error = assistant::propose(
        &host,
        None,
        &json!({ "path": "../secret.req.yaml", "content": NEW_REQUEST }),
    )
    .unwrap_err();
    assert_eq!(error.code, "assistant-path-invalid");
    let error = assistant::propose(
        &host,
        None,
        &json!({ "path": "collection/bad.req.yaml", "content": "pas du yaml: [" }),
    )
    .unwrap_err();
    assert!(
        error.code.starts_with("format-") || error.code.starts_with("yaml-"),
        "{}",
        error.code
    );
}

struct Fixture {
    root: std::path::PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: MemSecretStore,
    collections: Collections,
    id: String,
    pool: ScriptPool,
    engine: Arc<HttpEngine>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("uf-core-assistant-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let storage = FsStorage::new(&root);
        storage
            .write("ufetch.yaml", b"format: 1\nid: C1\nname: Shop\n")
            .unwrap();
        storage
            .write(
                "collection/_folder.yaml",
                b"format: 1\nid: ROOT\nvariables:\n  - { name: jeton, value: 'sk-variable', secret: true }\n",
            )
            .unwrap();
        let collections = Collections::in_memory().unwrap();
        let id = collections.add(&root).unwrap().collection.row.id.clone();
        collections.set_trusted(&id, true).unwrap();
        let tree = Tree::open(&root);
        tree.reconcile().unwrap();
        let settings = SettingsStore::new(SettingsFiles {
            install: None,
            user: root.join("absent.yaml"),
        });
        let secrets = MemSecretStore::new();
        secrets
            .set(
                &uf_core::secrets::secret_key(&id, "ROOT", "jeton"),
                "sk-variable",
            )
            .unwrap();
        Fixture {
            root,
            tree,
            settings,
            secrets,
            collections,
            id,
            pool: ScriptPool::new(Some(1)),
            engine: Arc::new(HttpEngine::start()),
        }
    }

    fn pipeline(&self) -> Pipeline<'_> {
        let engine = self.engine.clone();
        Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: &self.secrets,
            send: Arc::new(move |request| uf_core::send::wait(&engine, request)),
            realtime: None,
            collection_id: self.id.clone(),
            overrides: Default::default(),
        }
    }
}

#[test]
fn a_real_http_call_through_the_llm_pipeline_masks_secrets() {
    let server = TestServer::start().unwrap();
    let fixture = Fixture::new("http");
    let mut settings = enabled();
    let ours = settings.assistant.as_mut().unwrap();
    ours.url = Some(format!(
        "{}/llm/openai/v1/chat/completions?interval=1",
        server.url()
    ));
    ours.provider = uf_model::protocol::LlmProvider::Openai;
    let secret_values = vec![SECRET.to_owned(), "sk-variable".to_owned()];
    let options =
        assistant::options(&settings, Some("cle-de-test".to_owned()), secret_values).unwrap();
    let pipeline = fixture.pipeline();
    let outcome = assistant::run(
        &options,
        &FakeHost::default(),
        &|request: &LlmRequest| assistant::complete(&pipeline, request),
        &Request {
            prompt: format!("Résume cette réponse qui contient {SECRET} et sk-variable."),
            context: None,
            collection: None,
        },
    )
    .unwrap();
    assert!(!outcome.text.contains(SECRET), "{}", outcome.text);
    assert!(!outcome.text.contains("sk-variable"), "{}", outcome.text);
    assert!(outcome.text.contains("••••"), "{}", outcome.text);
    assert!(outcome.input_tokens > 0);
}

#[test]
fn proposals_are_not_written_until_apply_is_called() {
    let fixture = Fixture::new("apply");
    let path = "collection/new.req.yaml";
    assert!(!fixture.tree.storage().exists(path));
    assistant::apply(&fixture.tree, path, NEW_REQUEST).unwrap();
    assert!(fixture.tree.storage().exists(path));
    let read = uf_store::collection::read_file(fixture.tree.storage(), path).unwrap();
    assert_eq!(read.item.name_for_test(), "Hello");
}

trait NameForTest {
    fn name_for_test(&self) -> &str;
}
impl NameForTest for uf_store::file::Item {
    fn name_for_test(&self) -> &str {
        self.head().map(|h| h.name).unwrap_or("")
    }
}
