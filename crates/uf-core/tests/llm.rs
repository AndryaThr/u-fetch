//! Requêtes LLM de bout en bout : `.llm.yaml` → envoi en flux → réponse réunie
//! (plan 50).

use std::time::{Duration, Instant};

use uf_core::exec::llm::LlmReply;
use uf_core::exec::{ExecEvent, HttpEngine, ResponseMeta};
use uf_core::request::{effective, render_variables, resolve};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_store::collection::read_file;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;
use uf_vars::{Resolver, Scope, ScopeKind, Value};

const PATH: &str = "collection/a.llm.yaml";

struct Sent {
    meta: ResponseMeta,
    /// Texte de chaque morceau, et l'instant de son arrivée.
    pieces: Vec<(String, Instant)>,
}

impl Sent {
    fn reply(&self) -> &LlmReply {
        self.meta.llm.as_ref().unwrap()
    }
}

/// Envoie un fichier LLM ; `texte` et `cle` sont des variables.
fn send(name: &str, provider: &str, url: &str, rest: &str) -> Sent {
    let root = std::env::temp_dir().join(format!("uf-core-llm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let text = format!("format: 1\nid: L\nname: L\nprovider: {provider}\nurl: \"{url}\"\n{rest}");
    storage.write(PATH, text.as_bytes()).unwrap();
    let settings = SettingsStore::new(SettingsFiles {
        install: None,
        user: root.join("absent.yaml"),
    });
    let item = read_file(&storage, PATH).unwrap().item;
    let request = effective(&storage, &root, PATH, &item, &settings).unwrap();
    // Un modèle peut réfléchir plus longtemps qu'une API ordinaire.
    assert_eq!(request.settings.timeout_ms, Some(600_000));
    let mut scope = Scope::new(ScopeKind::Collection, "collection");
    for (name, value) in [("texte", "dit \"oui\"\net **non**"), ("cle", "test")] {
        scope.vars.push((name.into(), Value::new(value)));
    }
    let loaded = uf_core::variables::LoadedVariables {
        resolver: Resolver::new(vec![scope]),
        active_environment: None,
        active_environment_id: None,
        missing_secrets: Vec::new(),
    };
    let request = render_variables(&request, &loaded).unwrap();
    let request = resolve(&request, &root).unwrap();
    let _ = std::fs::remove_dir_all(&root);

    let engine = HttpEngine::start();
    let (tx, rx) = std::sync::mpsc::channel();
    engine.send(request, move |event| {
        let _ = tx.send((event, Instant::now()));
    });
    let mut pieces = Vec::new();
    loop {
        match rx.recv_timeout(Duration::from_secs(300)).unwrap() {
            (ExecEvent::Stream { text, .. }, at) if !text.is_empty() => pieces.push((text, at)),
            (ExecEvent::Done { meta }, _) => return Sent { meta, pieces },
            (ExecEvent::Failed { error }, _) => panic!("{error}"),
            _ => {}
        }
    }
}

const TALK: &str = r#"auth: { type: bearer, token: "{{cle}}" }
model: factice
system: Sois bref.
messages:
  - { role: user, content: "{{texte}}" }
pricing: { inputPerMTok: 1000000, outputPerMTok: 10000000 }
"#;

#[test]
fn a_streamed_conversation_is_joined_and_counted() {
    let server = TestServer::start().unwrap();
    for (provider, base) in [
        ("openai", "openai/v1/chat/completions?interval=30"),
        ("anthropic", "anthropic?interval=30"),
        ("ollama", "ollama?interval=30"),
    ] {
        let url = format!("{}/llm/{base}", server.url());
        let sent = send(provider, provider, &url, TALK);
        let reply = sent.reply();
        assert_eq!(sent.meta.status, 200, "{provider}: {reply:?}");
        assert_eq!(reply.text, "Reçu : dit \"oui\"\net **non**", "{provider}");
        // Un token par mot : 2 consignes et 4 mots, puis 6 mots.
        assert_eq!((reply.input_tokens, reply.output_tokens), (6, 6));
        assert!(!reply.estimated);
        assert_eq!(reply.cost, Some(66.0));
        assert_eq!(reply.model.as_deref(), Some("factice"));

        // Au fil de l'eau : le premier mot arrive bien avant le dernier.
        let joined: String = sent.pieces.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(joined, reply.text, "{provider}");
        let (first, last) = (&sent.pieces[0], sent.pieces.last().unwrap());
        assert!(last.1 - first.1 >= Duration::from_millis(60), "{provider}");
    }
}

#[test]
fn whole_answers_tool_calls_and_missing_counts() {
    let server = TestServer::start().unwrap();
    let base = server.url();
    let whole = format!("{TALK}params: {{ stream: false }}\n");
    let sent = send(
        "whole",
        "anthropic",
        &format!("{base}/llm/anthropic"),
        &whole,
    );
    assert!(sent.pieces.is_empty());
    assert_eq!(sent.reply().output_tokens, 6);

    let tools = format!("{TALK}tools:\n  - name: meteo\n    inputSchema: {{ type: object }}\n");
    // Sans `stream_options`, le serveur ne compte rien : les tokens sont estimés.
    let sent = send(
        "tool",
        "compatible",
        &format!("{base}/llm/openai/v1"),
        &tools,
    );
    let reply = sent.reply();
    assert_eq!(reply.calls[0].name, "meteo");
    let arguments: serde_json::Value = serde_json::from_str(&reply.calls[0].arguments).unwrap();
    assert_eq!(arguments["query"], "dit \"oui\"\net **non**");
    assert!(reply.estimated && reply.input_tokens > 0 && reply.output_tokens > 0);

    let refused = TALK.replace("{{cle}}", "invalid");
    let sent = send(
        "refused",
        "openai",
        &format!("{base}/llm/openai/v1"),
        &refused,
    );
    assert_eq!(sent.meta.status, 401);
    assert_eq!(sent.reply().error.as_deref(), Some("clé d'API refusée"));
}

/// Modèle local, sans Internet : `OLLAMA_URL=http://localhost:11434 OLLAMA_MODEL=…
/// cargo test -p uf-core --test llm -- --ignored`.
#[test]
#[ignore = "demande un serveur Ollama (OLLAMA_URL)"]
fn a_local_ollama_answers() {
    let url = std::env::var("OLLAMA_URL").expect("OLLAMA_URL");
    let model = std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| "llama3.2".into());
    let talk = format!("model: \"{model}\"\nmessages:\n  - {{ role: user, content: Dis oui. }}\n");
    let sent = send("ollama-local", "ollama", &url, &talk);
    let reply = sent.reply();
    assert_eq!(reply.error, None);
    assert!(!reply.text.is_empty() && !reply.estimated && reply.output_tokens > 0);
}
