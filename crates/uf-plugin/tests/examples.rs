//! Les plugins de `examples/plugins`, compilés en `wasm32-wasip2`, dans le vrai hôte.

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use uf_model::CoreError;
use uf_plugin::{
    AuthContext, AuthRequest, CodegenOptions, CodegenRequest, Header, Host, HttpRequest,
    HttpResponse, ImportInput, ImportedRequest, Limits, Manifest, Network, Package, Permission,
    Plugin, WASM_FILE,
};
use uf_testkit::example_plugins;

/// Un vrai client, minimal : HTTP/1.1 en clair.
struct PlainHttp;

impl Network for PlainHttp {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, String> {
        let rest = request.url.strip_prefix("http://").ok_or("https")?;
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let mut stream = std::net::TcpStream::connect(authority).map_err(|e| e.to_string())?;
        // D'un seul envoi : le serveur du test ne lit qu'une fois.
        let head = format!(
            "{} /{path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n",
            request.method
        );
        stream
            .write_all(head.as_bytes())
            .map_err(|e| e.to_string())?;
        let mut text = String::new();
        stream
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        let (_, body) = text.split_once("\r\n\r\n").ok_or("no body")?;
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        })
    }
}

fn host() -> Host {
    let limits = Limits {
        timeout: Duration::from_secs(20),
        ..Limits::default()
    };
    Host::new(limits, Arc::new(PlainHttp)).unwrap()
}

fn load(host: &Host, dir: &Path, folder: &str, data: &Path) -> Plugin {
    let package = Package::read(&dir.join(folder)).unwrap();
    let manifest = &package.manifest;
    let plugin = host
        .load(
            manifest,
            &package.wasm,
            &manifest.permissions,
            data.to_owned(),
        )
        .unwrap();
    host.probe(&plugin, manifest.kind).unwrap();
    plugin
}

fn header(name: &str, value: &str) -> Header {
    Header {
        name: name.into(),
        value: value.into(),
    }
}

#[test]
fn each_example_does_its_job() {
    let Some(dir) = example_plugins() else { return };
    let data = tempfile::tempdir().unwrap();
    let host = host();
    let load = |folder| load(&host, dir, folder, data.path());

    let request = AuthRequest {
        method: "GET".into(),
        url: "https://a.test/x".into(),
        headers: vec![header("Accept", "*/*")],
        body: None,
    };
    let context = |config: &str| AuthContext {
        item_id: None,
        path: None,
        config: config.into(),
    };
    let auth = load("auth-demo");
    let sign = |config| host.auth(&auth, request.clone(), context(config));
    let signed = sign(r#"{"key":"k1"}"#).unwrap();
    assert_eq!(signed.url, request.url);
    assert_eq!(signed.headers[0].name, "Accept");
    assert_eq!(signed.headers[1].name, "X-Signature");
    assert_ne!(
        signed.headers[1].value,
        sign(r#"{"key":"k2"}"#).unwrap().headers[1].value
    );
    assert_eq!(sign("{}").unwrap_err().code, "plugin-invalid-input");

    let importer = load("importer-demo");
    let input = |text: &str| ImportInput {
        name: "x".into(),
        text: text.into(),
        files: Vec::new(),
    };
    let text = "UFETCH-DEMO 1\nname: Boutique\nGET https://a.test/items | Articles / Liste\n";
    assert_eq!(host.detect(&importer, input("{}")).unwrap(), 0);
    assert_eq!(host.detect(&importer, input(text)).unwrap(), 100);
    let imported = host.import(&importer, input(text)).unwrap();
    assert_eq!(imported.name, "Boutique");
    assert_eq!(imported.requests[0].name, "Liste");
    assert_eq!(imported.requests[0].folder, ["Articles"]);

    let requests: Vec<ImportedRequest> = imported.requests;
    let exported = host
        .export(&load("exporter-demo"), imported.name, requests)
        .unwrap();
    assert_eq!(exported.text, text);

    let codegen = load("codegen-demo");
    let options = CodegenOptions {
        indent: 2,
        keep_variables: false,
        secret_names: vec!["token".into()],
    };
    let request = CodegenRequest {
        method: "GET".into(),
        url: "https://a.test".into(),
        headers: vec![header("X", "1")],
        body_kind: "none".into(),
        body: None,
    };
    let source = host.generate(&codegen, request, options).unwrap();
    assert!(source.contains("GET https://a.test\n  X: 1"), "{source}");

    let upper = load("template-demo");
    assert_eq!(host.evaluate(&upper, vec!["été".into()]).unwrap(), "ÉTÉ");
}

/// La sonde avec les permissions données.
fn probe(host: &Host, data: &Path, permissions: &[&str]) -> Option<Plugin> {
    let wasm = std::fs::read(example_plugins()?.join("sandbox-probe/plugin.wasm")).unwrap();
    let granted: Vec<Permission> = permissions
        .iter()
        .map(|text| Permission::parse(text).unwrap())
        .collect();
    let mut manifest =
        Manifest::parse("id: p\nname: Sonde\nversion: 0.1.0\nkind: template-fn\n").unwrap();
    manifest.permissions = granted.clone();
    Some(host.load(&manifest, &wasm, &granted, data.into()).unwrap())
}

fn run(host: &Host, plugin: &Plugin, args: &[&str]) -> Result<String, CoreError> {
    host.evaluate(plugin, args.iter().map(|&arg| arg.to_owned()).collect())
}

#[test]
fn only_granted_accesses_work() {
    if example_plugins().is_none() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let outside = root.path().join("secret.txt");
    std::fs::write(&outside, "secret").unwrap();
    let outside = outside.to_str().unwrap().replace('\\', "/");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 1024]).unwrap();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nbonjour")
            .unwrap();
    });
    let url = format!("http://{address}/x");
    let host = host();
    let with = |permissions: &[&str]| probe(&host, &data, permissions).unwrap();
    let call = |plugin: &Plugin, args: &[&str]| run(&host, plugin, args);
    let denied = |plugin: &Plugin, args: &[&str]| {
        let error = call(plugin, args).unwrap_err();
        assert_eq!(error.code, "plugin-access-denied", "{args:?} : {error:?}");
    };

    // Rien n'est accordé : chaque tentative échoue à l'appel.
    let nothing = with(&[]);
    denied(&nothing, &["read", &outside]);
    denied(&nothing, &["write", "x.txt", "a"]);
    denied(&nothing, &["env", "PATH"]);
    denied(&nothing, &["get", &url]);
    denied(&nothing, &["connect", &address]);

    // Une permission n'ouvre que ce qu'elle nomme.
    let files = with(&["files:cache"]);
    assert_eq!(call(&files, &["write", "cache/x.txt", "a"]).unwrap(), "ok");
    assert_eq!(call(&files, &["read", "cache/x.txt"]).unwrap(), "a");
    assert_eq!(
        std::fs::read_to_string(data.join("cache/x.txt")).unwrap(),
        "a"
    );
    denied(&files, &["read", &outside]);
    denied(&files, &["read", "cache/../../secret.txt"]);
    let env = with(&["env:PATH"]);
    assert!(call(&env, &["env", "PATH"]).is_ok());
    denied(&env, &["env", "HOME"]);
    denied(&with(&["network:autre.test"]), &["get", &url]);
    // Le réseau ne passe que par le client de l'application.
    let network = with(&["network:127.0.0.1"]);
    denied(&network, &["connect", &address]);
    assert_eq!(call(&network, &["get", &url]).unwrap(), "200 bonjour");
    served.join().unwrap();
}

#[test]
fn a_call_is_bounded() {
    if example_plugins().is_none() {
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let limits = Limits {
        fuel: 200_000_000,
        timeout: Duration::from_secs(2),
        ..Limits::default()
    };
    let host = Host::new(limits, Arc::new(PlainHttp)).unwrap();
    let plugin = probe(&host, data.path(), &[]).unwrap();
    let started = Instant::now();
    for (action, code) in [
        ("loop", "plugin-fuel-exhausted"),
        ("memory", "plugin-memory-limit"),
        ("sleep", "plugin-timeout"),
        ("panic", "plugin-failed"),
    ] {
        let error = run(&host, &plugin, &[action]).unwrap_err();
        assert_eq!(error.code, code, "{error:?}");
    }
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_plugin_of_another_kind_is_refused() {
    let Some(dir) = example_plugins() else { return };
    let wasm = std::fs::read(dir.join("template-demo/plugin.wasm")).unwrap();
    let host = host();
    let manifest = Manifest::parse("id: p\nname: P\nversion: 0.1.0\nkind: auth\n").unwrap();
    let plugin = host
        .load(&manifest, &wasm, &[], std::env::temp_dir())
        .unwrap();
    assert!(host.probe(&plugin, manifest.kind).is_err());
    assert_eq!(
        host.load(&manifest, WASM_FILE.as_bytes(), &[], std::env::temp_dir())
            .unwrap_err()
            .code,
        "plugin-load-failed"
    );
}

/// Le modèle de `cargo generate`, rendu pour chaque type.
#[test]
fn the_project_template_builds_for_each_kind() {
    if example_plugins().is_none() {
        return;
    }
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../uf-plugin-sdk");
    let template = sdk.join("template");
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugin-template");
    for kind in ["auth", "importer", "exporter", "codegen", "template-fn"] {
        let project = root.join(kind);
        let name = format!("mon-{kind}");
        for file in [
            "Cargo.toml",
            "plugin.yaml",
            "src/lib.rs",
            &format!("src/{kind}.rs"),
        ] {
            let text = std::fs::read_to_string(template.join(file))
                .unwrap()
                .replace("{{project-name}}", &name)
                .replace("{{kind}}", kind);
            let target = project.join(file);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, text).unwrap();
        }
        // Hors du workspace, et avec le SDK de ce dépôt.
        let mut manifest = std::fs::read_to_string(project.join("Cargo.toml")).unwrap();
        manifest.push_str(&format!(
            "\n[workspace]\n[patch.\"https://github.com/AndryaThr/u-fetch\"]\nuf-plugin-sdk = {{ path = {:?} }}\n",
            sdk.canonicalize().unwrap().to_str().unwrap().trim_start_matches(r"\\?\")
        ));
        std::fs::write(project.join("Cargo.toml"), manifest).unwrap();
        let status = std::process::Command::new(env!("CARGO"))
            .args(["build", "--target", "wasm32-wasip2"])
            .current_dir(&project)
            .env("CARGO_TARGET_DIR", root.join("target"))
            .env_remove("RUSTFLAGS")
            .status()
            .unwrap();
        assert!(status.success(), "{kind}");
        let wasm = format!("target/wasm32-wasip2/debug/{}.wasm", name.replace('-', "_"));
        std::fs::copy(root.join(wasm), project.join("plugin.wasm")).unwrap();
        let package = Package::read(&project).unwrap();
        assert_eq!(package.manifest.kind.as_str(), kind);
        let host = host();
        let plugin = host
            .load(&package.manifest, &package.wasm, &[], project.clone())
            .unwrap();
        host.probe(&plugin, package.manifest.kind).unwrap();
    }
}
