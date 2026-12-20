//! Générateurs déterministes de jeux de données de banc (plan 05).

use std::path::{Path, PathBuf};

use uf_store::storage::{FsStorage, Storage};

/// Requête canonique réaliste (paramètres, headers, body, script).
fn request(i: usize) -> String {
    format!(
        "format: 1\n\
         id: 01JBENCH{i:018}\n\
         name: Requête {i}\n\
         order: a{}\n\
         method: {}\n\
         url: \"{{{{baseUrl}}}}/resources/{i}\"\n\
         params:\n  - name: page\n    value: \"{}\"\n  - name: expand\n    value: details\n\
         headers:\n  - name: Accept\n    value: application/json\n  - name: X-Request-Id\n    value: \"{{{{$guid}}}}\"\n\
         body:\n  type: json\n  content: |\n    {{ \"id\": {i}, \"name\": \"item {i}\", \"tags\": [\"a\", \"b\"] }}\n\
         auth:\n  type: inherit\n\
         scripts:\n  postResponse: |\n    pm.test(\"status 200\", () => pm.response.to.have.status(200));\n",
        i % 10,
        ["GET", "POST", "PUT", "DELETE"][i % 4],
        i % 50,
    )
}

/// Collection de `n` requêtes, par dossiers de 100. Réutilisée si elle existe déjà.
pub fn collection(n: usize) -> PathBuf {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../target/bench-data/collection-{n}"));
    if dir.join("ufetch.yaml").exists() {
        return dir;
    }
    let storage = FsStorage::new(&dir);
    storage
        .write(
            "ufetch.yaml",
            b"format: 1\nid: 01JBENCHCOLLECTION00000000\nname: Banc\n",
        )
        .unwrap();
    for i in 0..n {
        let folder = format!("collection/dossier-{:03}", i / 100);
        storage
            .write(
                &format!("{folder}/requete-{i}.req.yaml"),
                request(i).as_bytes(),
            )
            .unwrap();
    }
    dir
}

/// Texte d'une requête type, pour les bancs unitaires du parseur.
pub fn sample_request() -> String {
    request(42)
}
