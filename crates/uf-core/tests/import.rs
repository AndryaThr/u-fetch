//! Import de bout en bout (plan 22) : spécification du backend de test et grande
//! collection Postman, écrites en collection puis exécutées par le vrai moteur.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use uf_core::convert::ir::{Format, ImportItem, Input};
use uf_core::exec::{ExecEvent, HttpEngine};
use uf_core::import;
use uf_core::request::{effective, render_variables, resolve};
use uf_core::secrets::MemSecretStore;
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_core::variables::load_variables;
use uf_core::{EntryKind, Item};
use uf_store::collection::read_file;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-core-import-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn run(engine: &HttpEngine, request: uf_core::exec::ResolvedRequest) -> (u16, Vec<u8>) {
    let (tx, rx) = mpsc::channel();
    let id = engine.send(request, move |e| {
        let _ = tx.send(e);
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(20)).unwrap() {
            ExecEvent::Done { meta } => {
                let body = engine
                    .store()
                    .read(id, 0, u64::MAX)
                    .unwrap()
                    .unwrap_or_default();
                return (meta.status, body);
            }
            ExecEvent::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
}

/// Envoie la requête `path` de la collection `root`, variables résolues.
fn send(engine: &HttpEngine, root: &Path, collection_id: &str, path: &str) -> (u16, Vec<u8>) {
    let storage = FsStorage::new(root);
    let settings = SettingsStore::new(SettingsFiles {
        install: None,
        user: root.join("absent.yaml"),
    });
    let item = read_file(&storage, path).unwrap().item;
    let request = effective(&storage, root, path, &item, &settings).unwrap();
    let secrets = MemSecretStore::new();
    let loaded = load_variables(&storage, path, &[], &secrets, collection_id, Vec::new()).unwrap();
    let request = render_variables(&request, &loaded).unwrap();
    run(engine, resolve(&request, root).unwrap())
}

fn manifest_id(root: &Path) -> String {
    match read_file(&FsStorage::new(root), "ufetch.yaml")
        .unwrap()
        .item
    {
        Item::Manifest(m) => m.id,
        _ => panic!(),
    }
}

fn request_paths(tree: &Tree) -> Vec<String> {
    tree.reconcile().unwrap();
    tree.snapshot()
        .entries
        .into_iter()
        .filter(|e| e.kind == EntryKind::Request)
        .map(|e| e.path)
        .collect()
}

fn log(server: &TestServer, expected: usize) -> Vec<Value> {
    for _ in 0..100 {
        let res = server.admin("GET", "/log?path=/anything/*", None).unwrap();
        let value: Value = serde_json::from_str(&res.body).unwrap();
        let entries = value["entries"].as_array().unwrap().clone();
        if entries.len() >= expected {
            return entries;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("journal incomplet");
}

#[test]
fn backend_openapi_spec_imports_and_every_request_passes() {
    let server = TestServer::start().unwrap();
    let engine = HttpEngine::start();
    // Téléchargement de la spec par le moteur, comme l'import depuis une URL.
    let fetch = temp("fetch");
    FsStorage::new(&fetch)
        .write(
            "collection/spec.req.yaml",
            format!(
                "format: 1\nid: F\nname: Spec\nmethod: GET\nurl: {}/openapi.json\n",
                server.url()
            )
            .as_bytes(),
        )
        .unwrap();
    let (status, spec) = send(&engine, &fetch, "F", "collection/spec.req.yaml");
    assert_eq!(status, 200);

    let preview = import::preview_one(&Input::new("openapi.json", spec)).unwrap();
    assert!(preview.requests() >= 18, "{}", preview.requests());
    assert!(
        preview.report.ignored.is_empty(),
        "{:?}",
        preview.report.ignored
    );
    let root = temp("openapi");
    import::apply_new(&preview, &root).unwrap();
    let tree = Tree::open(&root);
    let id = manifest_id(&root);
    let paths = request_paths(&tree);
    assert_eq!(paths.len(), preview.requests());
    for path in &paths {
        let (status, body) = send(&engine, &root, &id, path);
        assert!(
            (200..300).contains(&status),
            "{path} → {status} {}",
            String::from_utf8_lossy(&body)
        );
    }
    tree.close();
    drop(engine);
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&fetch);
}

/// Requête Postman n°`i` et ce que le backend doit recevoir.
fn postman_request(i: usize) -> (Value, Value) {
    let path = format!("/anything/r{i}");
    let mut header = vec![
        json!({"key": "X-Index", "value": i.to_string()}),
        json!({"key": "X-Off", "value": "1", "disabled": true}),
    ];
    let (method, body, expected_body, auth, expected_auth) = match i % 6 {
        0 => ("GET", None, "", None, None),
        1 => {
            let raw = format!("{{\"n\":{i},\"s\":\"é\"}}");
            header.push(json!({"key": "Content-Type", "value": "application/json"}));
            (
                "POST",
                Some(json!({"mode": "raw", "raw": raw, "options": {"raw": {"language": "json"}}})),
                "json",
                None,
                None,
            )
        }
        2 => (
            "PUT",
            Some(json!({"mode": "urlencoded", "urlencoded": [
                {"key": "a", "value": i.to_string()}, {"key": "b", "value": "x y"},
                {"key": "c", "value": "off", "disabled": true}]})),
            "a=",
            Some(json!({"type": "basic", "basic": [
                {"key": "username", "value": "ada"}, {"key": "password", "value": "{{password}}"}]})),
            Some("Basic YWRhOmxvdmVsYWNl"),
        ),
        3 => (
            "PATCH",
            Some(json!({"mode": "formdata", "formdata": [
                {"key": "field", "value": format!("v{i}"), "type": "text"}]})),
            "form",
            Some(json!({"type": "bearer", "bearer": [{"key": "token", "value": "tok{{suffix}}"}]})),
            Some("Bearer tok-1"),
        ),
        4 => (
            "DELETE",
            None,
            "",
            Some(json!({"type": "apikey", "apikey": [
                {"key": "key", "value": "api_key"}, {"key": "value", "value": "k1"}, {"key": "in", "value": "query"}]})),
            None,
        ),
        _ => ("GET", None, "", Some(json!({"type": "noauth"})), None),
    };
    let mut request = json!({
        "method": method,
        "header": header,
        "url": {
            "raw": format!("{{{{baseUrl}}}}{path}?page={i}&q=a%20b"),
            "host": ["{{baseUrl}}"],
            "path": ["anything", format!("r{i}")],
            "query": [
                {"key": "page", "value": i.to_string()},
                {"key": "q", "value": "a%20b"},
                {"key": "off", "value": "1", "disabled": true}
            ]
        }
    });
    if let Some(body) = body {
        request["body"] = body;
    }
    if let Some(auth) = auth {
        request["auth"] = auth;
    }
    let mut query = json!({"page": i.to_string(), "q": "a b"});
    if i % 6 == 4 {
        query["api_key"] = json!("k1");
    }
    let item = json!({"name": format!("Request {i}"), "request": request});
    let expected = json!({
        "method": method,
        "path": path,
        "query": query,
        "index": i.to_string(),
        "body": expected_body,
        "auth": expected_auth,
    });
    (item, expected)
}

#[test]
fn large_postman_collection_sends_what_postman_describes() {
    const COUNT: usize = 520;
    let server = TestServer::start().unwrap();
    let mut expected = Vec::new();
    // 10 niveaux de dossiers, des requêtes à chaque niveau.
    let mut levels: Vec<Vec<Value>> = vec![Vec::new(); 10];
    for i in 0..COUNT {
        let (item, exp) = postman_request(i);
        levels[i % 10].push(item);
        expected.push(exp);
    }
    let mut tree_json = Value::Array(levels.pop().unwrap());
    while let Some(mut level) = levels.pop() {
        let depth = levels.len();
        level.push(json!({"name": format!("Level {}", depth + 1), "item": tree_json}));
        tree_json = Value::Array(level);
    }
    let collection = json!({
        "info": {"name": "Big", "_postman_id": "big",
                 "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
        "item": tree_json,
        "variable": [
            {"key": "baseUrl", "value": server.url()},
            {"key": "password", "value": "lovelace"},
            {"key": "suffix", "value": "-1"}
        ]
    });
    let preview = import::preview_one(&Input::new("big.json", collection.to_string())).unwrap();
    assert_eq!(preview.requests(), COUNT);
    assert_eq!(preview.report.imported as usize, COUNT);
    assert!(preview.report.ignored.is_empty());
    let ImportItem::Folder { .. } = preview.items.last().unwrap() else {
        panic!("dossiers imbriqués attendus en dernier")
    };

    let root = temp("postman");
    import::apply_new(&preview, &root).unwrap();
    let tree = Tree::open(&root);
    let id = manifest_id(&root);
    let paths = request_paths(&tree);
    assert_eq!(paths.len(), COUNT);
    assert!(
        paths.iter().any(|p| p.matches('/').count() >= 10),
        "profondeur"
    );
    server.admin("DELETE", "/log", None).unwrap();
    let engine = HttpEngine::start();
    for path in &paths {
        let (status, _) = send(&engine, &root, &id, path);
        assert_eq!(status, 200, "{path}");
    }
    let entries = log(&server, COUNT);
    assert_eq!(entries.len(), COUNT);
    for entry in &entries {
        let headers = &entry["headers"];
        let index: usize = headers["x-index"].as_str().unwrap().parse().unwrap();
        let exp = &expected[index];
        assert_eq!(entry["method"], exp["method"], "{index}");
        assert_eq!(entry["path"], exp["path"], "{index}");
        assert_eq!(entry["query"], exp["query"], "{index}");
        assert!(headers.get("x-off").is_none(), "{index}");
        assert_eq!(
            headers.get("authorization").and_then(Value::as_str),
            exp["auth"].as_str(),
            "{index}"
        );
        let body = entry["body"].as_str().unwrap();
        match exp["body"].as_str().unwrap() {
            "json" => assert_eq!(body, format!("{{\"n\":{index},\"s\":\"é\"}}")),
            "a=" => assert_eq!(body, format!("a={index}&b=x+y")),
            "form" => assert!(body.contains(&format!("v{index}")), "{body}"),
            _ => assert_eq!(body, ""),
        }
    }
    tree.close();
    drop(engine);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn export_reads_back_what_was_imported() {
    let (item, _) = postman_request(3);
    let collection = json!({
        "info": {"name": "Small", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
        "item": [{"name": "Folder", "item": [item]}],
        "variable": [{"key": "baseUrl", "value": "http://h.test"}]
    });
    let preview = import::preview_one(&Input::new("s.json", collection.to_string())).unwrap();
    let root = temp("export");
    import::apply_new(&preview, &root).unwrap();
    let tree = Tree::open(&root);
    let exported = import::export(&tree, None, Format::Postman).unwrap();
    let again = import::preview_one(&Input::new("s.json", exported.files[0].1.clone())).unwrap();
    // Mêmes éléments, aux identifiants près.
    let strip = |items: &[ImportItem]| -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                ImportItem::Folder { folder, children } => {
                    format!("{:?}/{:?}", folder.name, strip_children(children))
                }
                other => format!("{other:?}"),
            })
            .collect()
    };
    fn strip_children(items: &[ImportItem]) -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                ImportItem::Request { request, .. } => format!(
                    "{} {} {:?} {:?} {:?}",
                    request.method, request.url, request.headers, request.body, request.auth
                ),
                other => other.name().to_owned(),
            })
            .collect()
    }
    assert_eq!(strip(&preview.items), strip(&again.items));
    assert_eq!(preview.root.variables, again.root.variables);
    tree.close();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn import_into_an_open_collection_adds_a_folder_environments_and_secrets() {
    let root = temp("into");
    uf_core::collections::create(&root, "Existing").unwrap();
    let tree = Tree::open(&root);
    let env = r#"{"name":"Prod","values":[{"key":"token","value":"s3cr3t","enabled":true}],"_postman_variable_scope":"environment"}"#;
    let preview = import::preview_one(&Input::new("prod.json", env)).unwrap();
    assert_eq!(import::apply_into(&tree, &preview, None).unwrap(), None);
    let secrets = MemSecretStore::new();
    import::store_secrets(&secrets, "C", &preview).unwrap();
    let text = std::fs::read_to_string(root.join("environments/prod.yaml")).unwrap();
    assert!(!text.contains("s3cr3t"), "{text}");
    let key = uf_core::secrets::secret_key("C", &preview.environments[0].id, "token");
    assert!(secrets.contains(&key));

    let curl = import::preview_one(&Input::new(
        "paste",
        "curl -X POST https://h.test/users -d '{\"a\":1}'",
    ))
    .unwrap();
    let folder = import::apply_into(&tree, &curl, None).unwrap().unwrap();
    assert!(folder.ends_with("_folder.yaml"));
    assert_eq!(request_paths(&tree).len(), 1);
    tree.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// Archive d'un compte Postman : lue en mémoire, une collection chacune.
#[test]
fn a_postman_account_archive_gives_every_collection() {
    use std::io::Write as _;
    let collection = |name: &str| {
        json!({
            "info": {"name": name, "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
            "item": [{"name": "Get", "request": {"method": "GET", "url": "http://h.test"}}]
        })
        .to_string()
    };
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (path, text) in [
        (
            "archive.json",
            json!({"collection": {"a": true, "b": true}}).to_string(),
        ),
        ("collection/a.json", collection("First")),
        ("collection/b.json", collection("Second")),
    ] {
        zip.start_file(path, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    let input = Input::new("account.zip", zip.finish().unwrap().into_inner());
    let found = import::preview(&input).unwrap();
    let names: Vec<&str> = found.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["First", "Second"]);
    let summary = import::summary_all(&found);
    assert_eq!((summary.collections, summary.requests), (2, 2));
    assert_eq!(
        import::preview_one(&input).unwrap_err().code,
        "import-several"
    );
}

/// Un dossier Bruno se lit depuis son dossier, sous-dossiers compris.
#[test]
fn a_bruno_folder_is_read_with_its_files() {
    let root = temp("bruno");
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "opencollection.yml",
        "opencollection: 1.0.0\ninfo:\n  name: Shop\n",
    );
    write("users/folder.yml", "info:\n  name: Users\n  type: folder\n");
    write(
        "users/list.yml",
        "info:\n  name: List\n  type: http\nhttp:\n  method: GET\n  url: http://h.test/users\n",
    );
    let found = import::preview_one(&import::read_input(&root).unwrap()).unwrap();
    assert_eq!((found.name.as_str(), found.requests()), ("Shop", 1));
    let ImportItem::Folder { folder, children } = &found.items[0] else {
        panic!("{:?}", found.items);
    };
    assert_eq!(folder.name.as_deref(), Some("Users"));
    assert_eq!(children[0].name(), "List");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_proto_is_read_with_its_imports_and_keeps_them_apart() {
    let protos = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/server/protos");
    let input = import::read_input(&protos.join("orders.proto")).unwrap();
    let preview = import::preview_one(&input).unwrap();
    assert_eq!((preview.format, preview.requests()), (Format::Proto, 5));
    let root = temp("proto");
    uf_core::collections::create(&root, "Existing").unwrap();
    let tree = Tree::open(&root);
    // Deux fois : le second jeu de fichiers ne remplace pas le premier.
    import::apply_into(&tree, &preview, None).unwrap();
    import::apply_into(&tree, &preview, None).unwrap();
    let mut protos = Vec::new();
    tree.reconcile().unwrap();
    let entries = tree.snapshot().entries.into_iter();
    for path in entries
        .filter(|e| e.kind == EntryKind::Grpc)
        .map(|e| e.path)
    {
        let Item::Grpc(request) = read_file(tree.storage(), &path).unwrap().item else {
            panic!("{path}");
        };
        let proto = request.proto.unwrap();
        let schema = uf_core::grpc::schema(tree.storage(), &proto).unwrap();
        schema.method(&request.service, &request.method).unwrap();
        protos.push(proto);
    }
    protos.sort_unstable();
    protos.dedup();
    assert_eq!(
        protos,
        ["protos/orders-2/orders.proto", "protos/orders/orders.proto"]
    );
    tree.close();
    let _ = std::fs::remove_dir_all(&root);
}
