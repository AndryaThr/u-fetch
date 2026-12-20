//! Aller-retour lecture → écriture à l'octet près sur un corpus de fichiers canoniques.

use std::path::Path;

use uf_store::collection::load;
use uf_store::file::{self, Kind};
use uf_store::storage::{FsStorage, Storage};

fn corpus() -> FsStorage {
    FsStorage::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/canonical"))
}

#[test]
fn canonical_corpus_roundtrips_byte_for_byte() {
    let storage = corpus();
    let paths = storage.list("").unwrap();
    assert!(paths.len() >= 9, "corpus incomplet : {paths:?}");
    for path in paths {
        let kind = Kind::of(&path).unwrap_or_else(|| panic!("type inconnu : {path}"));
        let text = String::from_utf8(storage.read(&path).unwrap()).unwrap();
        let read = file::read(kind, &text).unwrap_or_else(|e| panic!("{path} : {e}"));
        assert_eq!(file::write(&read).unwrap(), text, "{path}");
        assert!(file::is_formatted(&path, &text).unwrap(), "{path}");
    }
}

#[test]
fn corpus_loads_without_issue_and_keeps_unknown_keys() {
    let collection = load(&corpus()).unwrap();
    assert!(collection.issues.is_empty(), "{:?}", collection.issues);
    let entry = collection
        .get("collection/users/future-fields.req.yaml")
        .unwrap();
    let uf_store::file::Item::Request(request) = &entry.file.item else {
        panic!("requête attendue")
    };
    assert_eq!(request.extra.0[0].0, "retry");
    assert_eq!(request.headers[0].extra.0[0].0, "futureFlag");
}

#[test]
fn writes_atomically_on_disk() {
    let dir = std::env::temp_dir().join(format!("uf-store-atomic-{}", std::process::id()));
    let storage = FsStorage::new(&dir);
    storage.write("collection/a.req.yaml", b"old").unwrap();
    storage.write("collection/a.req.yaml", b"new").unwrap();
    assert_eq!(storage.read("collection/a.req.yaml").unwrap(), b"new");
    // Aucun fichier temporaire ne reste.
    assert_eq!(storage.list("").unwrap(), ["collection/a.req.yaml"]);
    std::fs::remove_dir_all(dir).unwrap();
}
