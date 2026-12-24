//! Plugins installés pour de vrai, à travers les chemins ordinaires du cœur :
//! auth, variables, import, export et génération de code (plan 64).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use uf_convert::codegen::{CodegenBody, CodegenHeader, CodegenOptions, CodegenRequest};
use uf_convert::ir::Input;
use uf_core::plugins::{self, PluginChoice};
use uf_core::request::{render_variables, resolve};
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_core::variables::load_variables;
use uf_core::{exec::ResolvedRequest, import};
use uf_model::CoreError;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::{TestServer, example_plugins};

/// Le registre est celui du processus : un test à la fois.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Fixture {
    dir: tempfile::TempDir,
    packages: &'static Path,
    _lock: std::sync::MutexGuard<'static, ()>,
}

fn fixture(manifest: &str) -> Option<Fixture> {
    let packages = example_plugins()?;
    let lock = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let store = Path::new(env!("CARGO_TARGET_TMPDIR")).join("core-plugins");
    std::fs::create_dir_all(&store).unwrap();
    plugins::use_dir(store.clone());
    for entry in std::fs::read_dir(&store).unwrap().flatten() {
        std::fs::remove_dir_all(entry.path()).unwrap();
    }
    plugins::reload();
    let dir = tempfile::tempdir().unwrap();
    let storage = FsStorage::new(dir.path());
    let write = |path: &str, text: &str| storage.write(path, text.as_bytes()).unwrap();
    write(
        "ufetch.yaml",
        &format!("format: 1\nid: C1\nname: Boutique\n{manifest}"),
    );
    write(
        "collection/_folder.yaml",
        "format: 1\nid: ROOT\nvariables:\n  - name: nom\n    value: été\n",
    );
    write(
        "collection/achats/_folder.yaml",
        "format: 1\nid: F1\nname: Achats\n",
    );
    write(
        "collection/achats/liste.req.yaml",
        "format: 1\nid: R1\nname: Liste\nmethod: GET\nurl: https://a.test/{{fn:upper $nom}}\nauth:\n  type: plugin\n  plugin: example-auth\n  config:\n    key: \"{{nom}}\"\n",
    );
    Some(Fixture {
        dir,
        packages,
        _lock: lock,
    })
}

impl Fixture {
    fn package(&self, folder: &str) -> PathBuf {
        self.packages.join(folder)
    }

    /// Installe en accordant tout, puis active partout si demandé.
    fn install(&self, folder: &str, enabled: bool) -> String {
        let plugins = plugins::current();
        let offer = plugins.inspect(&self.package(folder)).unwrap();
        let info = plugins
            .install(&self.package(folder), &offer.permissions)
            .unwrap();
        assert!(!info.enabled, "une installation n'active rien");
        if enabled {
            plugins.set_enabled(&info.id, true).unwrap();
        }
        plugins::reload();
        info.id
    }

    fn resolve(&self, path: &str) -> Result<ResolvedRequest, CoreError> {
        let storage = FsStorage::new(self.dir.path());
        let settings = SettingsStore::new(SettingsFiles {
            install: None,
            user: self.dir.path().join("absent.yaml"),
        });
        let secrets = MemSecretStore::new();
        let loaded = load_variables(&storage, path, &[], &secrets, "C1", Vec::new())?;
        let tree = Tree::open(self.dir.path());
        let item = tree.read_request(path)?;
        let effective = tree.effective(path, &item, &settings)?;
        tree.close();
        resolve(&render_variables(&effective, &loaded)?, self.dir.path())
    }
}

const REQUEST: &str = "collection/achats/liste.req.yaml";

#[test]
fn a_permission_that_is_not_granted_refuses_the_installation() {
    let Some(fixture) = fixture("") else { return };
    let plugins = plugins::current();
    let offer = plugins.inspect(&fixture.package("auth-demo")).unwrap();
    assert_eq!(offer.permissions, ["env:UFETCH_EXAMPLE_KEY"]);
    assert_eq!((offer.kind.as_str(), &offer.replaces), ("auth", &None));
    for granted in [vec![], vec!["env:AUTRE".to_owned()]] {
        let error = plugins
            .install(&fixture.package("auth-demo"), &granted)
            .unwrap_err();
        assert_eq!(error.code, "plugin-permission-denied");
    }
    assert!(plugins::reload().list(&[]).is_empty());
}

#[test]
fn auth_and_functions_apply_to_an_ordinary_request() {
    let Some(fixture) = fixture("") else { return };
    // Rien d'installé : la fonction reste telle quelle, l'auth est une erreur.
    assert_eq!(
        fixture.resolve(REQUEST).unwrap_err().code,
        "plugin-not-found"
    );

    fixture.install("auth-demo", false);
    fixture.install("template-demo", false);
    assert_eq!(
        fixture.resolve(REQUEST).unwrap_err().code,
        "plugin-disabled"
    );

    // Activés pour cette collection seulement.
    let tree = Tree::open(fixture.dir.path());
    for id in ["example-auth", "example-template"] {
        plugins::set_in_collection(&tree, id, true).unwrap();
    }
    assert_eq!(
        plugins::set_in_collection(&tree, "absent", true)
            .unwrap_err()
            .code,
        "plugin-not-found"
    );
    let resolved = fixture.resolve(REQUEST).unwrap();
    assert_eq!(resolved.url, "https://a.test/%C3%89T%C3%89");
    assert!(resolved.headers.iter().any(|h| h.name == "X-Signature"));

    plugins::set_in_collection(&tree, "example-auth", false).unwrap();
    assert_eq!(
        fixture.resolve(REQUEST).unwrap_err().code,
        "plugin-disabled"
    );
    let listed = plugins::of_collection(tree.storage());
    assert_eq!(listed, ["example-template"]);
    let infos = plugins::current().list(&listed);
    let upper = infos.iter().find(|p| p.id == "example-template").unwrap();
    assert!(upper.in_collection && !upper.enabled);
    assert_eq!(upper.provides.as_ref().unwrap().name, "upper");
    tree.close();
}

#[test]
fn unknown_formats_go_to_the_plugins() {
    let Some(fixture) = fixture("") else { return };
    let text = "UFETCH-DEMO 1\nname: Reçue\nGET https://a.test/items | Articles / Liste\n";
    let input = Input::new("x.ufp", text);
    let unknown = import::preview_one(&input).unwrap_err();
    assert_eq!(unknown.code, "import-unknown-format");
    fixture.install("importer-demo", true);
    let import = import::preview_one(&input).unwrap();
    let summary = import::summary(&import);
    assert_eq!((summary.format.as_str(), summary.requests), ("plugin", 1));
    assert_eq!(summary.nodes[0].name, "Articles");
    let other = import::preview_one(&Input::new("y.bin", "autre chose")).unwrap_err();
    assert_eq!(other.code, "import-unknown-format");

    // Une collection part dans le format du plugin, ses pertes signalées.
    let id = fixture.install("exporter-demo", true);
    let exporters = plugins::current().exporters(&[]);
    let code = format!("plugin:{id}");
    assert_eq!(exporters[0].code, code);
    let target = import::export_format(&code).unwrap();
    let tree = Tree::open(fixture.dir.path());
    let export = import::export(&tree, None, target).unwrap();
    tree.close();
    assert_eq!(export.files[0].0, "demo.ufp");
    assert!(
        export.files[0]
            .1
            .contains("GET https://a.test/{{fn:upper $nom}} | Achats / Liste"),
        "{}",
        export.files[0].1
    );
    let lost: Vec<&str> = export
        .report
        .ignored
        .iter()
        .map(|n| n.code.as_str())
        .collect();
    assert!(lost.contains(&"lost-auth"), "{lost:?}");
}

#[test]
fn a_generator_never_sees_a_secret() {
    let Some(fixture) = fixture("") else { return };
    let id = fixture.install("codegen-demo", true);
    let request = CodegenRequest {
        method: "POST".into(),
        url: "https://a.test".into(),
        headers: vec![CodegenHeader {
            name: "Authorization".into(),
            value: "Bearer s3cret-token".into(),
        }],
        body: CodegenBody::Text("{}".into()),
    };
    let options = CodegenOptions {
        secrets: vec![("token".into(), "s3cret-token".into())],
        indent: 2,
        keep_variables: false,
    };
    let code = format!("plugin:{id}");
    assert_eq!(
        plugins::current().generators(&[]),
        [PluginChoice {
            code: code.clone(),
            label: "Exemple HTTP (plugin)".into()
        }]
    );
    let source = plugins::generate(&code, &request, &options, &[]).unwrap();
    assert!(source.contains("Bearer <SECRET:token>"), "{source}");
    assert!(!source.contains("s3cret"));
    assert_eq!(
        plugins::generate("inconnu", &request, &options, &[])
            .unwrap_err()
            .code,
        "codegen-unknown"
    );
}

/// `network:` passe par le vrai moteur HTTP, sans suivre de redirection.
#[test]
fn network_requests_use_the_http_engine() {
    let Some(fixture) = fixture("") else { return };
    let server = TestServer::start().unwrap();
    let package = tempfile::tempdir().unwrap();
    std::fs::copy(
        fixture.package("sandbox-probe").join("plugin.wasm"),
        package.path().join("plugin.wasm"),
    )
    .unwrap();
    std::fs::write(
        package.path().join("plugin.yaml"),
        "id: sonde\nname: Sonde\nversion: 0.1.0\nkind: template-fn\npermissions:\n  - network:127.0.0.1\n",
    )
    .unwrap();
    let plugins = plugins::current();
    let info = plugins
        .install(package.path(), &["network:127.0.0.1".to_owned()])
        .unwrap();
    plugins.set_enabled(&info.id, true).unwrap();
    let functions = plugins::reload().functions(&[]).unwrap();
    let name = info.provides.unwrap().name;
    let get = |path: &str| {
        let url = format!("{}{path}", server.url());
        functions
            .evaluate(&name, &["get".to_owned(), url])
            .unwrap()
            .unwrap()
    };
    assert!(get("/status/200").starts_with("200"));
    assert!(get("/redirect/1").starts_with("302"));
}
