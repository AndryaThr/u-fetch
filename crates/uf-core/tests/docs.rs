//! Documentation d'API générée (plan 56) : toutes les requêtes présentes,
//! aucun fichier distant, secrets masqués.

use std::path::PathBuf;
use std::process::Command;

use uf_convert::Input;
use uf_core::tree::Tree;
use uf_core::{docs, import};
use uf_testkit::TestServer;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uf-core-docs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn the_site_contains_every_request_and_no_remote_asset() {
    let server = TestServer::start().unwrap();
    let output = Command::new("curl")
        .args(["-s", &format!("{}/openapi.json", server.url())])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let root = temp("site");
    let import = import::preview_one(&Input::new("openapi.json", text)).unwrap();
    import::apply_new(&import, &root).unwrap();
    // Une requête avec un en-tête secret littéral et une documentation.
    std::fs::write(
        root.join("collection/secret.req.yaml"),
        "format: 1\nid: SEC1\nname: Secret request\nmethod: GET\nurl: https://api.example.test/secret\nheaders:\n  - name: Authorization\n    value: Bearer super-secret-token\ndocs: |\n  Note de l'équipe.\n",
    )
    .unwrap();
    let tree = Tree::open(&root);
    tree.reconcile().unwrap();
    let site = root.join("site");
    let summary = docs::export(&tree, &site).unwrap();
    let html = std::fs::read_to_string(site.join("index.html")).unwrap();
    let names: Vec<String> = tree
        .snapshot()
        .entries
        .iter()
        .filter(|entry| entry.kind.request_kind().is_some())
        .map(|entry| entry.name.clone())
        .collect();
    assert_eq!(summary.requests as usize, names.len());
    for name in &names {
        assert!(
            html.contains(name.trim()),
            "requête absente du site : {name}"
        );
    }
    assert!(html.contains("curl"), "extraits de code attendus");
    assert!(
        html.contains("Note de l'équipe."),
        "docs de requête attendues"
    );
    assert!(html.contains("masqué"), "en-tête sensible masqué");
    assert!(
        !html.contains("super-secret-token"),
        "secret littéral dans le site"
    );
    assert!(
        uf_convert::docs::remote_references(&html).is_empty(),
        "{:?}",
        uf_convert::docs::remote_references(&html)
    );
    assert!(html.contains("default-src 'none'"));
    assert!(site.join("search-index.json").exists());
    let index: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(site.join("search-index.json")).unwrap())
            .unwrap();
    assert_eq!(index.as_array().unwrap().len(), summary.pages as usize);
    let _ = std::fs::remove_dir_all(&root);
}
