//! GraphQL de bout en bout : `.gql.yaml` → requête effective → backend de test (plan 20).

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use uf_core::exec::{ExecEvent, HttpEngine};
use uf_core::graphql;
use uf_core::request::{effective, resolve};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_store::collection::read_file;
use uf_store::file::Item;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

fn send(engine: &HttpEngine, root: &Path, path: &str, item: Option<Item>) -> (u16, String) {
    let storage = FsStorage::new(root);
    let settings = SettingsStore::new(SettingsFiles {
        install: None,
        user: root.join("absent.yaml"),
    });
    let item = item.unwrap_or_else(|| read_file(&storage, path).unwrap().item);
    let request = effective(&storage, root, path, &item, &settings).unwrap();
    let loaded = uf_core::variables::LoadedVariables {
        resolver: uf_vars::Resolver::new(Vec::new()),
        active_environment: None,
        active_environment_id: None,
        missing_secrets: Vec::new(),
    };
    let request = uf_core::request::render_variables(&request, &loaded).unwrap();
    let resolved = resolve(&request, root).unwrap();
    let (tx, rx) = mpsc::channel();
    let id = engine.send(resolved, move |e| {
        let _ = tx.send(e);
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            ExecEvent::Done { meta } => {
                let body = engine.store().read(id, 0, u64::MAX).unwrap().unwrap();
                return (meta.status, String::from_utf8(body).unwrap());
            }
            ExecEvent::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
}

#[test]
fn gql_files_send_by_post_and_get_and_introspect() {
    let server = TestServer::start().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-gql-{}", std::process::id()));
    let storage = FsStorage::new(&root);
    let url = server.url();
    let write = |p: &str, t: String| storage.write(p, t.as_bytes()).unwrap();
    write(
        "collection/products.gql.yaml",
        format!(
            "format: 1\nid: G1\nname: Produits\nurl: {url}/graphql\noperationName: P\ngraphql:\n  query: |\n    query P($first: Int!) {{\n      products(first: $first) {{ edges {{ node {{ id name }} }} }}\n    }}\n  variables: |\n    {{ \"first\": 2 }}\nauth:\n  type: bearer\n  token: test-graphql-admin\n"
        ),
    );
    write(
        "collection/categories.gql.yaml",
        format!(
            "format: 1\nid: G2\nname: Catégories\nurl: {url}/graphql\ntransport: get\ngraphql:\n  query: \"{{ categories }}\"\n"
        ),
    );
    let engine = HttpEngine::start();

    let (status, body) = send(&engine, &root, "collection/products.gql.yaml", None);
    assert_eq!(status, 200, "{body}");
    let value: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        value["data"]["products"]["edges"].as_array().unwrap().len(),
        2
    );

    let (status, body) = send(&engine, &root, "collection/categories.gql.yaml", None);
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("BOOKS"), "{body}");

    // Introspection avec l'URL et l'auth de la requête, puis validation contre le SDL.
    let item = read_file(&storage, "collection/products.gql.yaml")
        .unwrap()
        .item;
    let introspect = graphql::introspection_item(&item).unwrap();
    let (status, body) = send(
        &engine,
        &root,
        "collection/products.gql.yaml",
        Some(introspect),
    );
    assert_eq!(status, 200, "{body}");
    let sdl = graphql::schema_from_introspection(body.as_bytes()).unwrap();
    assert!(sdl.contains("enum Category"), "{sdl}");
    assert!(
        sdl.contains("products(first: Int = 3, after: String): ProductConnection!"),
        "{sdl}"
    );
    assert!(
        sdl.contains("oldPrice: Float @deprecated(reason: \"Utiliser price\")"),
        "{sdl}"
    );
    let ok = graphql::validate(
        Some(&sdl),
        "query P($first: Int!) { products(first: $first) { edges { node { id category } } } }",
        None,
        r#"{"first": 2}"#,
    );
    assert!(ok.is_empty(), "{ok:?}");
    let bad = graphql::validate(
        Some(&sdl),
        "{ products { edges { node { color } } } }",
        None,
        "",
    );
    let color = bad.iter().find(|d| d.message.contains("color")).unwrap();
    assert_eq!((color.line, color.column), (1, 29));

    // Sans le Bearer, l'introspection est refusée : erreur explicite.
    let mut anonymous = graphql::introspection_item(&item).unwrap();
    if let Item::Graphql(request) = &mut anonymous {
        request.auth = None;
    }
    let (status, body) = send(
        &engine,
        &root,
        "collection/products.gql.yaml",
        Some(anonymous),
    );
    assert_eq!(status, 401);
    let error = graphql::schema_from_introspection(body.as_bytes()).unwrap_err();
    assert_eq!(error.code, "graphql-introspection-failed");
    std::fs::remove_dir_all(&root).unwrap();
}
