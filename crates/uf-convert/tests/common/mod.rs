//! Corpus partagé par les tests d'intégration.

use std::collections::BTreeMap;
use std::path::Path;

/// Fichiers du corpus : chemin relatif → contenu.
pub fn corpus() -> BTreeMap<String, Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut out = BTreeMap::new();
    for dir in std::fs::read_dir(&root).unwrap() {
        let dir = dir.unwrap().path();
        for file in std::fs::read_dir(&dir).unwrap() {
            let file = file.unwrap().path();
            let name = file
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(name, std::fs::read(&file).unwrap());
        }
    }
    out
}

/// Relit un export : le premier fichier, les autres comme voisins. Les
/// environnements écrits à part (Postman, Hoppscotch) sont relus aussi.
#[allow(dead_code)]
pub fn reimport(export: &uf_convert::Export) -> Result<uf_convert::Import, uf_model::CoreError> {
    let mut n = 0;
    let mut ids = || {
        n += 1;
        format!("id{n}")
    };
    let (name, text) = &export.files[0];
    let mut input = uf_convert::Input::new(name.clone(), text.as_str());
    for (name, text) in &export.files[1..] {
        input.files.insert(name.clone(), text.clone().into_bytes());
    }
    let mut out = uf_convert::import(&input, &mut ids)?;
    for (name, text) in &export.files[1..] {
        if name.contains("environment") {
            let input = uf_convert::Input::new(name.clone(), text.as_str());
            out.environments
                .extend(uf_convert::import(&input, &mut ids)?.environments);
        }
    }
    Ok(out)
}
