//! Synchronisation entre une collection et sa spécification (plan 53), avec la
//! spec du backend de test, retouchée par son API d'administration.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use uf_convert::{Format, Input};
use uf_core::tree::Tree;
use uf_core::{Item, import, specs};
use uf_model::collection::Scripts;
use uf_model::node::Map;
use uf_store::semantic::ChangeKind;
use uf_store::storage::Storage;
use uf_testkit::TestServer;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-specs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn spec(server: &TestServer) -> String {
    let url = format!("{}/openapi.json", server.url());
    let output = std::process::Command::new("curl")
        .args(["-s", &url])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn open(text: &str, root: &Path) -> Tree {
    let import = import::preview_one(&Input::new("openapi.json", text)).unwrap();
    import::apply_new(&import, root).unwrap();
    let tree = Tree::open(root);
    tree.reconcile().unwrap();
    tree
}

fn path_of(tree: &Tree, name: &str) -> String {
    let entries = tree.snapshot().entries;
    let found = entries.iter().find(|e| e.name == name);
    found.unwrap_or_else(|| panic!("{name}")).path.clone()
}

fn files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let storage = uf_store::storage::FsStorage::new(root);
    let mut all = storage.list("collection").unwrap();
    all.sort();
    all.into_iter()
        .map(|path| {
            let bytes = storage.read(&path).unwrap();
            (path, bytes)
        })
        .collect()
}

#[test]
fn a_spec_change_only_touches_its_operations() {
    let server = TestServer::start().unwrap();
    let root = temp("sync");
    let tree = open(&spec(&server), &root);
    let link = specs::list(&tree).unwrap().links.remove(0);
    assert_eq!(link.folder, None);
    assert!(specs::preview(&tree, None).unwrap().is_empty());

    // Travail fait ici : script, exemple, valeur, documentation.
    let edited = path_of(&tree, "Echo sub-path");
    let Item::Request(mut request) = tree.read_request(&edited).unwrap() else {
        panic!("requête attendue");
    };
    let scripts = Scripts {
        pre_request: None,
        post_response: Some("pm.test('ok', () => {});\n".into()),
        dialect: None,
        extra: Map::new(),
    };
    request.scripts = Some(scripts.clone());
    request.docs = Some("Notes de l'équipe".into());
    request.params[0].value = Some("ici".into());
    tree.save_item(&edited, Item::Request(request)).unwrap();
    let example = edited.replace(".req.yaml", ".examples/mien.yaml");
    let text = "format: 1\nid: EX\nname: Mien\nresponse:\n  status: 200\n  body: \"{}\"\n";
    tree.storage().write(&example, text.as_bytes()).unwrap();
    tree.reconcile().unwrap();
    let before = files(&root);

    let operation = |summary: &str, extra: Value| {
        json!({ "tags": ["basics"], "summary": summary, "description": "De la spec",
            "parameters": [
                { "name": "rest", "in": "path", "required": true, "schema": { "type": "string", "example": "a-b" } },
                { "name": "q", "in": "query", "required": true, "schema": { "type": "string", "example": "é x" } },
                { "name": "X-Trace", "in": "header", "schema": { "type": "string", "example": "t1" } },
                extra ],
            "responses": { "200": { "description": "OK", "content": { "application/json": { "example": { "a": 1 } } } } } })
    };
    let limit = json!({ "name": "limit", "in": "query", "required": true, "schema": { "type": "integer", "example": 5 } });
    let patch = json!({
        "set": {
            "/anything/{rest}": { "get": operation("Echo sub-path", limit.clone()) },
            "/anything/{rest}/more": { "get": operation("More", limit) } },
        "remove": ["DELETE /delete"] });
    server
        .admin("PATCH", "/openapi", Some(&patch.to_string()))
        .unwrap();
    specs::save(&tree, &link.path, &spec(&server)).unwrap();

    let changes = specs::preview(&tree, None).unwrap();
    let shown: Vec<_> = changes.iter().map(|c| (c.kind, &*c.name)).collect();
    assert_eq!(
        shown,
        [
            (ChangeKind::Modified, "Echo sub-path"),
            (ChangeKind::Added, "More"),
            (ChangeKind::Removed, "DELETE only")
        ]
    );
    // La documentation a changé des deux côtés : celle d'ici reste, et c'est dit.
    assert_eq!(changes[0].fields[0].path, "params[limit]");
    assert_eq!(changes[0].fields.len(), 1);
    assert_eq!(changes[0].kept[0].path, "docs");

    // Un changement refusé ne se perd pas.
    let removed = changes[2].path.clone().unwrap();
    let keys: Vec<String> = changes[..2].iter().map(|c| c.key.clone()).collect();
    let done = specs::apply(&tree, None, &keys).unwrap();
    assert_eq!((done.added, done.modified, done.removed), (1, 1, 0));
    let left = specs::preview(&tree, None).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].kind, ChangeKind::Removed);

    let Item::Request(merged) = tree.read_request(&edited).unwrap() else {
        panic!("requête attendue");
    };
    assert_eq!(merged.scripts, Some(scripts));
    assert_eq!(merged.docs.as_deref(), Some("Notes de l'équipe"));
    assert_eq!(merged.params[0].value.as_deref(), Some("ici"));
    let added = path_of(&tree, "More");
    let after = files(&root);
    let untouched = |path: &str| {
        let find = |list: &[(String, Vec<u8>)]| list.iter().find(|f| f.0 == path).cloned();
        assert_eq!(find(&before), find(&after), "{path}");
    };
    for (path, _) in before.iter().filter(|(path, _)| *path != edited) {
        untouched(path);
    }
    // Rien d'autre que la requête neuve et son exemple.
    assert_eq!(after.len(), before.len() + 2);
    assert!(added.starts_with("collection/basics/"), "{added}");

    specs::apply(&tree, None, &[left[0].key.clone()]).unwrap();
    assert!(!root.join(removed).exists());
    assert!(specs::preview(&tree, None).unwrap().is_empty());
    tree.close();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_backend_collection_exports_to_a_valid_spec_and_back() {
    let server = TestServer::start().unwrap();
    let root = temp("export");
    let tree = open(&spec(&server), &root);
    let export = import::export(&tree, None, Format::Openapi).unwrap();
    assert!(export.report.ignored.is_empty(), "{:?}", export.report);
    let text = &export.files[0].1;
    if let Ok(dir) = std::env::var("UF_EXPORT_DIR") {
        std::fs::write(Path::new(&dir).join("backend.openapi.json"), text).unwrap();
    }
    specs::save(&tree, "specs/export.json", text).unwrap();
    let report = specs::check(&tree, "specs/export.json", None).unwrap();
    let faults: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.level == "error")
        .collect();
    assert!(faults.is_empty(), "{faults:?}");

    // Réimport : mêmes requêtes, à l'identité près.
    let again = temp("again");
    let copy = open(text, &again);
    let read = |tree: &Tree| {
        let mut import = import::read_collection(tree, None).unwrap();
        import.root.id.clear();
        let mut all = Vec::new();
        for op in uf_convert::openapi::sync::operations(&import.items) {
            let mut request = op.request;
            request.id.clear();
            request.order = None;
            request.extra = Map::new();
            let examples: Vec<_> = op
                .examples
                .into_iter()
                .map(|e| (e.name, e.response))
                .collect();
            all.push((op.tag, request, examples));
        }
        (
            import.root.variables,
            import.root.auth,
            import.root.docs,
            all,
        )
    };
    assert_eq!(read(&tree), read(&copy));
    tree.close();
    copy.close();
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&again);
}

#[test]
fn a_linked_folder_and_a_new_spec_from_the_collection() {
    let root = temp("folder");
    uf_core::collections::create(&root, "Vide").unwrap();
    let tree = Tree::open(&root);
    tree.reconcile().unwrap();
    let text = "openapi: 3.1.0\ninfo:\n  title: Boutique\n  version: 1.0.0\npaths:\n  /a:\n    get:\n      operationId: getA\n      responses: {}\n";
    let import = import::preview_one(&Input::new("b.yaml", text)).unwrap();
    let folder = import::apply_into(&tree, &import, None).unwrap().unwrap();
    let found = specs::list(&tree).unwrap();
    assert_eq!(found.links[0].folder.as_deref(), Some(&*folder));
    assert_eq!(found.links[0].path, "specs/boutique.yaml");
    assert_eq!(found.files[0].format, "openapi");

    // Collection → spec : seule l'opération changée bouge.
    let path = path_of(&tree, "getA");
    let Item::Request(mut request) = tree.read_request(&path).unwrap() else {
        panic!("requête attendue");
    };
    request.docs = Some("Première lettre".into());
    tree.save_item(&path, Item::Request(request)).unwrap();
    let update = specs::update(&tree, Some(&folder)).unwrap();
    assert!(update.exists);
    let changed: Vec<&str> = update.changes.iter().map(|c| c.path.as_str()).collect();
    assert!(
        changed.iter().all(|p| p.starts_with("paths")),
        "{changed:?}"
    );
    specs::save(&tree, &update.path, &update.text).unwrap();
    assert!(
        specs::update(&tree, Some(&folder))
            .unwrap()
            .changes
            .is_empty()
    );

    // La collection n'a pas de spec : elle s'écrit, puis se lie.
    let error = specs::preview(&tree, None).unwrap_err();
    assert_eq!(error.code, "spec-not-linked");
    let fresh = specs::update(&tree, None).unwrap();
    assert!(!fresh.exists);
    assert_eq!(fresh.path, "specs/vide.yaml");
    specs::save(&tree, &fresh.path, &fresh.text).unwrap();
    specs::link(&tree, None, Some(&fresh.path)).unwrap();
    // Le dossier lié à sa propre spec ne compte pas pour celle de la collection.
    let changes = specs::preview(&tree, None).unwrap();
    assert!(
        changes.iter().all(|c| c.kind == ChangeKind::Added),
        "{changes:?}"
    );
    specs::link(&tree, None, None).unwrap();
    assert_eq!(specs::list(&tree).unwrap().links.len(), 1);

    for bad in ["../x.yaml", ".ufetch/x.yaml", "ufetch.yaml", "specs/x.txt"] {
        assert!(specs::save(&tree, bad, "").is_err(), "{bad}");
    }
    tree.close();
    let _ = std::fs::remove_dir_all(&root);
}
