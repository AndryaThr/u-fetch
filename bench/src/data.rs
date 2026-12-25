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

/// Dossier de données de banc `name`.
pub fn data_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/bench-data")
        .join(name)
}

/// Dépôt git de `commits` commits linéaires (généré une fois, réutilisé).
pub fn git_repo(commits: usize) -> PathBuf {
    let dir = data_dir(&format!("git-{commits}"));
    if !dir.join(".git").join("HEAD").exists()
        || crate::spikes::git::count_commits(&dir).ok() != Some(commits)
    {
        let _ = std::fs::remove_dir_all(&dir);
        crate::spikes::git::generate_repo(&dir, commits).expect("génération du dépôt de banc");
    }
    dir
}

/// JSON reformaté d'environ `megabytes` Mo (un élément ≈ 127 octets sur 7 lignes).
pub fn large_json(megabytes: usize) -> PathBuf {
    use std::io::Write;
    let path = data_dir(&format!("large-{megabytes}mb.json"));
    if path.exists() {
        return path;
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let items = megabytes * 1_000_000 / 127;
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&path).unwrap());
    writeln!(out, "[").unwrap();
    for i in 0..items {
        let comma = if i + 1 < items { "," } else { "" };
        write!(
            out,
            "  {{\n    \"id\": {i},\n    \"name\": \"Item {i}\",\n    \"price\": {}.{:02},\n    \"tags\": [\"alpha\", \"beta\"],\n    \"active\": {}\n  }}{comma}\n",
            i % 997,
            i % 100,
            i % 2 == 0
        )
        .unwrap();
    }
    writeln!(out, "]").unwrap();
    path
}
