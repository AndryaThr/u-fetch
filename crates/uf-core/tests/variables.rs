//! Variables, environnements, surcharges et lint (plan 14).

use std::path::{Path, PathBuf};

use uf_core::lint;
use uf_core::request::{self, apply_query_params};
use uf_core::secrets::{MemSecretStore, SecretStore, secret_key};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::variables::{self, MissingSecret};
use uf_db::GlobalVariable;
use uf_model::collection::KeyValue;
use uf_store::collection::{GITIGNORE, ignores_local_state, read_file};
use uf_store::storage::{FsStorage, Storage};

const SECRET: &str = "s3cret-token-value";

struct Fixture {
    root: PathBuf,
    storage: FsStorage,
    settings: SettingsStore,
    secrets: MemSecretStore,
    globals: Vec<GlobalVariable>,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("uf-core-vars-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let storage = FsStorage::new(&root);
        let write = |path: &str, text: &str| storage.write(path, text.as_bytes()).unwrap();
        write(
            "ufetch.yaml",
            "format: 1\nid: C1\nname: Shop\ndefaultEnvironment: ENV1\n",
        );
        write(".gitignore", GITIGNORE);
        write(
            "collection/_folder.yaml",
            "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: https://initial.example\n  - name: shared\n    value: root\n  - name: userId\n    value: \"7\"\n  - name: loop\n    value: \"{{loop2}}\"\n  - name: loop2\n    value: \"{{loop}}\"\n",
        );
        write(
            "collection/users/_folder.yaml",
            "format: 1\nid: USERS\nname: Users\nvariables:\n  - name: shared\n    value: users\n",
        );
        write(
            "collection/users/me.req.yaml",
            "format: 1\nid: R1\nname: Me\nmethod: GET\nurl: \"{{baseUrl}}/users/{{userId}}/me?keep=1\"\nparams:\n  - name: expand\n    value: \"{{expand}}\"\n  - name: disabled\n    value: x\n    enabled: false\nheaders:\n  - name: X-Shared\n    value: \"{{shared}}\"\n  - name: X-Token\n    value: \"Bearer {{token}}\"\nbody:\n  type: json\n  content: |\n    {\"name\":\"{{$randomFirstName}}\",\"base\":\"{{baseUrl}}\"}\n",
        );
        write(
            "collection/plain.req.yaml",
            "format: 1\nid: R2\nname: Plain\nmethod: GET\nurl: \"{{baseUrl}}/plain\"\n",
        );
        write(
            "collection/bad.req.yaml",
            "format: 1\nid: R3\nname: Bad\nmethod: GET\nurl: \"{{missingVariable}}/x\"\nheaders:\n  - name: X-Test\n    value: \"{{missingVariable}}\"\n",
        );
        write(
            "collection/cycle.req.yaml",
            "format: 1\nid: R4\nname: Cycle\nmethod: GET\nurl: \"{{loop}}\"\n",
        );
        write(
            "collection/hard.req.yaml",
            "format: 1\nid: R5\nname: Hard\nmethod: GET\nurl: https://dev.example/hard\n",
        );
        write(
            "environments/dev.yaml",
            "format: 1\nid: ENV1\nname: dev\ncolor: green\nvariables:\n  - name: baseUrl\n    value: https://dev.example\n  - name: expand\n    value: profile\n  - name: token\n    secret: true\n  - name: disabledEnv\n    value: nope\n    enabled: false\n",
        );
        write(
            "environments/prod.yaml",
            "format: 1\nid: ENV2\nname: prod\nprotected: true\nvariables:\n  - name: baseUrl\n    value: https://prod.example\n",
        );
        let secrets = MemSecretStore::new();
        secrets
            .set(&secret_key("C1", "ENV1", "token"), SECRET)
            .unwrap();
        let globals = vec![
            GlobalVariable {
                name: "globalOnly".into(),
                value: "G".into(),
                secret: false,
            },
            GlobalVariable {
                name: "baseUrl".into(),
                value: "https://global.example".into(),
                secret: false,
            },
        ];
        let settings = SettingsStore::new(SettingsFiles {
            install: None,
            user: root.join("absent-user.yaml"),
        });
        Self {
            root,
            storage,
            settings,
            secrets,
            globals,
        }
    }

    fn loaded(&self, path: &str) -> variables::LoadedVariables {
        variables::load_variables(
            &self.storage,
            path,
            &self.globals,
            &self.secrets,
            "C1",
            Vec::new(),
        )
        .unwrap()
    }

    fn effective(&self, path: &str) -> request::EffectiveRequest {
        let item = read_file(&self.storage, path).unwrap().item;
        request::effective(&self.storage, &self.root, path, &item, &self.settings).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn kv(name: &str, value: &str) -> KeyValue {
    KeyValue {
        name: name.into(),
        value: Some(value.into()),
        enabled: true,
        description: None,
        extra: Default::default(),
    }
}

#[test]
fn precedence_and_current_values_come_from_overrides() {
    let fixture = Fixture::new("precedence");
    let loaded = fixture.loaded("collection/users/me.req.yaml");
    let resolve = |name: &str| loaded.resolver.resolve(name).unwrap();
    assert_eq!(resolve("baseUrl").value, "https://dev.example");
    assert_eq!(resolve("baseUrl").scope_name, "dev");
    assert_eq!(resolve("shared").value, "users");
    assert_eq!(resolve("shared").scope_name, "Users");
    assert_eq!(resolve("globalOnly").value, "G");
    assert_eq!(resolve("globalOnly").scope, uf_vars::ScopeKind::Global);
    assert_eq!(resolve("userId").value, "7");
    assert_eq!(resolve("token").value, SECRET);
    assert!(resolve("token").secret);
    assert!(loaded.resolver.resolve("disabledEnv").is_none());

    // Valeur courante d'environnement : le fichier initial reste intact.
    variables::set_current(
        &fixture.storage,
        "environment",
        Some("ENV1"),
        "baseUrl",
        Some("https://override.example"),
    )
    .unwrap();
    let loaded = fixture.loaded("collection/users/me.req.yaml");
    assert_eq!(
        loaded.resolver.resolve("baseUrl").unwrap().value,
        "https://override.example"
    );
    let dev = std::fs::read_to_string(fixture.root.join("environments/dev.yaml")).unwrap();
    assert!(dev.contains("https://dev.example"));
    assert!(!dev.contains("override.example"));
    let overrides = std::fs::read_to_string(fixture.root.join(".ufetch/overrides.yaml")).unwrap();
    assert!(overrides.contains("override.example"));
    assert!(ignores_local_state(GITIGNORE));

    // Valeur courante de collection : la dernière portée collection gagne.
    variables::set_current(
        &fixture.storage,
        "collection",
        None,
        "shared",
        Some("forced"),
    )
    .unwrap();
    let loaded = fixture.loaded("collection/users/me.req.yaml");
    assert_eq!(loaded.resolver.resolve("shared").unwrap().value, "forced");
    variables::set_current(&fixture.storage, "collection", None, "shared", None).unwrap();
    let loaded = fixture.loaded("collection/users/me.req.yaml");
    assert_eq!(loaded.resolver.resolve("shared").unwrap().value, "users");

    // Désactivation explicite, puis activation de prod.
    variables::set_active_environment(&fixture.storage, None).unwrap();
    let loaded = fixture.loaded("collection/users/me.req.yaml");
    assert_eq!(
        loaded.resolver.resolve("baseUrl").unwrap().value,
        "https://initial.example"
    );
    variables::set_active_environment(&fixture.storage, Some("ENV2")).unwrap();
    let loaded = fixture.loaded("collection/users/me.req.yaml");
    assert_eq!(
        loaded.resolver.resolve("baseUrl").unwrap().value,
        "https://prod.example"
    );
    assert_eq!(loaded.active_environment.as_deref(), Some("prod"));
}

#[test]
fn state_exposes_views_without_secret_values() {
    let fixture = Fixture::new("state");
    let state =
        variables::state(&fixture.storage, "C1", &fixture.globals, &fixture.secrets).unwrap();
    assert_eq!(state.active.as_deref(), Some("ENV1"));
    assert_eq!(state.default_environment.as_deref(), Some("ENV1"));
    assert_eq!(state.environments.len(), 2);
    let dev = state
        .environments
        .iter()
        .find(|env| env.id == "ENV1")
        .unwrap();
    assert!(dev.active);
    assert_eq!(dev.color.as_deref(), Some("green"));
    let token = dev
        .variables
        .iter()
        .find(|var| var.name == "token")
        .unwrap();
    assert!(token.secret);
    assert!(token.defined);
    assert_eq!(token.initial, None);
    assert_eq!(token.current, None);
    let prod = state
        .environments
        .iter()
        .find(|env| env.id == "ENV2")
        .unwrap();
    assert!(prod.protected);
    assert!(!prod.active);
    assert_eq!(state.globals.len(), 2);
    assert_eq!(
        state
            .collection
            .iter()
            .find(|v| v.name == "baseUrl")
            .unwrap()
            .initial
            .as_deref(),
        Some("https://initial.example")
    );
    // Le brouillon JSON peut être relu et réenregistré.
    let saved =
        variables::save_environment(&fixture.storage, &dev.draft.0, Some(&dev.path)).unwrap();
    assert_eq!(saved, dev.path);
}

#[test]
fn environments_are_created_updated_activated_and_deleted() {
    let fixture = Fixture::new("envs");
    let draft = serde_json::json!({
        "format": 1,
        "id": "",
        "name": "Staging",
        "color": "orange",
        "protected": true,
        "variables": [{ "name": "baseUrl", "value": "https://staging.example" }]
    });
    let path = variables::save_environment(&fixture.storage, &draft, None).unwrap();
    assert_eq!(path, "environments/staging.yaml");
    let state =
        variables::state(&fixture.storage, "C1", &fixture.globals, &fixture.secrets).unwrap();
    let staging = state
        .environments
        .iter()
        .find(|env| env.name == "Staging")
        .unwrap();
    assert!(staging.protected);
    assert_eq!(staging.color.as_deref(), Some("orange"));
    assert!(!staging.id.is_empty());
    variables::activate_environment(&fixture.storage, Some(&staging.id)).unwrap();
    let loaded = fixture.loaded("collection/plain.req.yaml");
    assert_eq!(
        loaded.resolver.resolve("baseUrl").unwrap().value,
        "https://staging.example"
    );
    assert_eq!(loaded.active_environment.as_deref(), Some("Staging"));
    assert_eq!(
        variables::activate_environment(&fixture.storage, Some("nope"))
            .unwrap_err()
            .code,
        "environment-unknown"
    );
    variables::delete_environment(&fixture.storage, &path).unwrap();
    let state =
        variables::state(&fixture.storage, "C1", &fixture.globals, &fixture.secrets).unwrap();
    assert_eq!(state.active, None);
    assert!(!state.environments.iter().any(|env| env.name == "Staging"));
}

#[test]
fn render_variables_applies_url_params_headers_body_and_settings() {
    let fixture = Fixture::new("render");
    let effective = fixture.effective("collection/users/me.req.yaml");
    let loaded = fixture.loaded("collection/users/me.req.yaml");
    let rendered = request::render_variables(&effective, &loaded).unwrap();
    assert_eq!(
        rendered.url,
        "https://dev.example/users/7/me?keep=1&expand=profile"
    );
    let header = |name: &str| {
        rendered
            .headers
            .iter()
            .find(|h| h.name == name)
            .and_then(|h| h.value.clone())
            .unwrap()
    };
    assert_eq!(header("X-Shared"), "users");
    assert_eq!(header("X-Token"), format!("Bearer {SECRET}"));
    let content = rendered.body.as_ref().unwrap().content.clone().unwrap();
    assert!(
        content.contains("\"base\":\"https://dev.example\""),
        "{content}"
    );
    assert!(!content.contains("{{$randomFirstName}}"));
    assert!(!content.contains("{{"));
    // Le paramètre déclaré mais absent de l'URL est ajouté ; le désactivé non.
    assert!(rendered.url.contains("expand=profile"));
    assert!(!rendered.url.contains("disabled"));

    // Les en-têtes implicites sont calculés APRÈS résolution des variables.
    let implicit = request::implicit_headers(&rendered);
    assert!(
        implicit
            .iter()
            .any(|h| h.name == "Host" && h.value.as_deref() == Some("dev.example"))
    );
    assert!(
        implicit
            .iter()
            .any(|h| h.name == "Content-Type" && h.value.as_deref() == Some("application/json"))
    );

    // Un paramètre déjà présent dans l'URL n'est pas dupliqué.
    let url = apply_query_params("https://h/p?expand=a%20b", &[kv("expand", "other")]);
    assert_eq!(url, "https://h/p?expand=a%20b");
    let url = apply_query_params("https://h/p#frag", &[kv("a b", "é&")]);
    assert_eq!(url, "https://h/p?a+b=%C3%A9%26#frag");

    // Les réglages textuels passent aussi par les variables.
    let mut with_agent = effective.clone();
    with_agent.settings.user_agent = Some("u-fetch/{{userId}}".into());
    let rendered = request::render_variables(&with_agent, &loaded).unwrap();
    assert_eq!(rendered.settings.user_agent.as_deref(), Some("u-fetch/7"));
}

#[test]
fn a_missing_secret_is_an_explicit_error_only_when_used() {
    let fixture = Fixture::new("missing-secret");
    let empty = MemSecretStore::new();
    let loaded = variables::load_variables(
        &fixture.storage,
        "collection/users/me.req.yaml",
        &fixture.globals,
        &empty,
        "C1",
        Vec::new(),
    )
    .unwrap();
    assert_eq!(
        loaded.missing_secrets,
        vec![MissingSecret {
            name: "token".into(),
            environment: Some("dev".into()),
        }]
    );
    let effective = fixture.effective("collection/users/me.req.yaml");
    let error = request::render_variables(&effective, &loaded).unwrap_err();
    assert_eq!(error.code, "secret-missing");
    assert_eq!(
        error.args.get("name"),
        Some(&uf_model::ErrorArg::Text("token".into()))
    );
    assert_eq!(
        error.args.get("environment"),
        Some(&uf_model::ErrorArg::Text("dev".into()))
    );
    // Un secret manquant non référencé ne bloque pas les autres requêtes.
    let loaded = variables::load_variables(
        &fixture.storage,
        "collection/plain.req.yaml",
        &fixture.globals,
        &empty,
        "C1",
        Vec::new(),
    )
    .unwrap();
    assert_eq!(loaded.missing_secrets.len(), 1);
    let effective = fixture.effective("collection/plain.req.yaml");
    assert_eq!(
        request::render_variables(&effective, &loaded).unwrap().url,
        "https://dev.example/plain"
    );
}

#[test]
fn lint_reports_undefined_cycles_hardcoded_urls_and_leaked_secrets() {
    let fixture = Fixture::new("lint");
    fixture
        .storage
        .write(
            "collection/leak.txt",
            format!("token = {SECRET}").as_bytes(),
        )
        .unwrap();
    let diagnostics = lint::collection(
        &fixture.storage,
        &fixture.root,
        "C1",
        &fixture.globals,
        &fixture.secrets,
        &fixture.settings,
    )
    .unwrap();
    let has = |code: &str, path: &str| {
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == code && diagnostic.path == path)
    };
    assert!(has("var-undefined", "collection/bad.req.yaml"));
    assert!(has("vars-cycle", "collection/cycle.req.yaml"));
    assert!(has("url-hardcoded", "collection/hard.req.yaml"));
    assert!(has("secret-clear", "collection/leak.txt"));
    let undefined = diagnostics
        .iter()
        .find(|d| d.code == "var-undefined")
        .unwrap();
    assert_eq!(
        undefined.args.get("name").map(String::as_str),
        Some("missingVariable")
    );
    assert!(undefined.args.contains_key("field"));
    let secret = diagnostics
        .iter()
        .find(|d| d.code == "secret-clear")
        .unwrap();
    assert_eq!(secret.args.get("name").map(String::as_str), Some("token"));
    assert!(!secret.args.values().any(|value| value.contains(SECRET)));
}

#[test]
fn current_value_changes_leave_git_clean() {
    let fixture = Fixture::new("git");
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(&fixture.root)
            .output()
            .expect("git");
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "commit",
        "-q",
        "-m",
        "initial",
    ]);
    variables::set_current(
        &fixture.storage,
        "environment",
        Some("ENV1"),
        "baseUrl",
        Some("https://local-only.example"),
    )
    .unwrap();
    assert_eq!(git(&["status", "--porcelain"]).trim(), "");
    assert!(fixture.storage.exists(".ufetch/overrides.yaml"));
    let dev =
        std::fs::read_to_string(Path::new(&fixture.root).join("environments/dev.yaml")).unwrap();
    assert!(!dev.contains("local-only"));
}
