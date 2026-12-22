//! Une collection sur disque : chargement parallèle, enregistrement, déplacement.

use rayon::prelude::*;
use uf_model::CoreError;
use uf_model::collection::{Body, BodyType, Request};
use uf_model::order;

use crate::file::{self, Item, ItemFile, Kind};
use crate::storage::Storage;

/// Contenu du `.gitignore` généré à la création d'une collection (plan 03, §6).
pub const GITIGNORE: &str = "\
# u-fetch : état local
.ufetch/
*.ufetch-local.*
# sorties des automatisations
exports/
";

/// Au-delà de cette taille, le body est externalisé dans un fichier voisin.
pub const EXTERNAL_BODY_BYTES: usize = 64 * 1024;

/// Fichier chargé.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: String,
    pub file: ItemFile,
}

/// Collection chargée. Un fichier illisible n'empêche pas d'ouvrir les autres.
#[derive(Debug, Default)]
pub struct Collection {
    pub entries: Vec<Entry>,
    /// Fichiers en erreur, avec l'erreur (code stable).
    pub issues: Vec<(String, CoreError)>,
    /// Fichiers YAML d'un type non géré par cette version, laissés intacts.
    pub unsupported: Vec<String>,
}

impl Collection {
    pub fn get(&self, path: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.path == path)
    }
}

pub(crate) fn read_text(storage: &dyn Storage, path: &str) -> Result<String, CoreError> {
    let bytes = storage.read(path).map_err(|e| {
        CoreError::new("io")
            .arg("path", path)
            .arg("message", e.to_string())
    })?;
    String::from_utf8(bytes).map_err(|_| CoreError::new("file-not-utf8").arg("path", path))
}

/// Charge tous les fichiers de la collection, en parallèle.
pub fn load(storage: &dyn Storage) -> Result<Collection, CoreError> {
    let paths = storage.list("").map_err(|e| {
        CoreError::new("io")
            .arg("path", "")
            .arg("message", e.to_string())
    })?;
    let mut collection = Collection::default();
    let mut known = Vec::new();
    for path in paths {
        match Kind::of(&path) {
            Some(kind) => known.push((path, kind)),
            None if path.ends_with(".yaml") && !path.starts_with("specs/") => {
                collection.unsupported.push(path)
            }
            None => {}
        }
    }
    let results: Vec<_> = known
        .into_par_iter()
        .map(|(path, kind)| {
            let result = read_text(storage, &path).and_then(|text| file::read(kind, &text));
            (path, result)
        })
        .collect();
    for (path, result) in results {
        match result {
            Ok(file) => collection.entries.push(Entry { path, file }),
            Err(err) => collection.issues.push((path, err)),
        }
    }
    Ok(collection)
}

fn write_text(storage: &dyn Storage, path: &str, text: &str) -> Result<(), CoreError> {
    storage.write(path, text.as_bytes()).map_err(|e| {
        CoreError::new("io")
            .arg("path", path)
            .arg("message", e.to_string())
    })
}

fn body_extension(kind: BodyType) -> &'static str {
    match kind {
        BodyType::Json => "json",
        BodyType::Xml => "xml",
        BodyType::Html => "html",
        BodyType::Javascript => "js",
        _ => "txt",
    }
}

/// Externalise un body volumineux dans `<nom>.body.<ext>`, référencé par `src`.
fn externalize_body(
    storage: &dyn Storage,
    path: &str,
    request: &mut Request,
) -> Result<(), CoreError> {
    let Some(body) = request.body.as_mut() else {
        return Ok(());
    };
    let Some(content) = body
        .content
        .as_ref()
        .filter(|c| c.len() > EXTERNAL_BODY_BYTES)
    else {
        return Ok(());
    };
    let stem = path.strip_suffix(".req.yaml").unwrap_or(path);
    let target = format!("{stem}.body.{}", body_extension(body.kind));
    write_text(storage, &target, content)?;
    *body = Body {
        content: None,
        src: Some(format!("./{target}")),
        ..body.clone()
    };
    Ok(())
}

/// Lit et type un fichier de la collection.
pub fn read_file(storage: &dyn Storage, path: &str) -> Result<ItemFile, CoreError> {
    let kind =
        Kind::of(path).ok_or_else(|| CoreError::new("file-unsupported").arg("path", path))?;
    file::read(kind, &read_text(storage, path)?)
}

/// Enregistre un fichier en forme canonique (écriture atomique).
pub fn save(storage: &dyn Storage, path: &str, file: &ItemFile) -> Result<(), CoreError> {
    let mut file = file.clone();
    if let Item::Request(request) = &mut file.item {
        externalize_body(storage, path, request)?;
    }
    write_text(storage, path, &file::write(&file)?)
}

fn order_mut(item: &mut Item) -> Option<&mut Option<String>> {
    match item {
        Item::Request(i) => Some(&mut i.order),
        Item::Soap(i) => Some(&mut i.order),
        Item::Graphql(i) => Some(&mut i.order),
        Item::Folder(i) => Some(&mut i.order),
        Item::Example(i) => Some(&mut i.order),
        Item::Manifest(_) | Item::Environment(_) | Item::Snapshot(_) | Item::Automation(_) => None,
    }
}

/// Place l'élément `path` entre les clés d'ordre `before` et `after` (`None` = bord).
/// Seul le fichier déplacé est réécrit.
pub fn move_item(
    storage: &dyn Storage,
    path: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<String, CoreError> {
    let kind =
        Kind::of(path).ok_or_else(|| CoreError::new("file-unsupported").arg("path", path))?;
    let mut file = file::read(kind, &read_text(storage, path)?)?;
    let key = order::between(before, after).map_err(|_| CoreError::new("order-invalid"))?;
    let slot = order_mut(&mut file.item)
        .ok_or_else(|| CoreError::new("file-unsupported").arg("path", path))?;
    *slot = Some(key.clone());
    save(storage, path, &file)?;
    Ok(key)
}

/// Vrai si `.gitignore` exclut bien l'état local `.ufetch/`.
pub fn ignores_local_state(gitignore: &str) -> bool {
    gitignore
        .lines()
        .map(str::trim)
        .any(|line| matches!(line, ".ufetch" | ".ufetch/" | "/.ufetch" | "/.ufetch/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemStorage;

    fn request(id: &str, name: &str, order: &str) -> String {
        format!(
            "format: 1\nid: {id}\nname: {name}\norder: {order}\nmethod: GET\nurl: \"{{{{baseUrl}}}}/{name}\"\n"
        )
    }

    fn sample() -> MemStorage {
        let s = MemStorage::new();
        s.write("ufetch.yaml", b"format: 1\nid: C\nname: Demo\n")
            .unwrap();
        s.write(".gitignore", GITIGNORE.as_bytes()).unwrap();
        for (i, (name, order)) in [("a", "a0"), ("b", "a1"), ("c", "a2")].iter().enumerate() {
            s.write(
                &format!("collection/{name}.req.yaml"),
                request(&format!("R{i}"), name, order).as_bytes(),
            )
            .unwrap();
        }
        s.write("collection/chat.ws.yaml", b"format: 1\n").unwrap();
        s.write("collection/bad.req.yaml", b"format: 1\nid: [\n")
            .unwrap();
        s.write(".ufetch/overrides.yaml", b"x: 1\n").unwrap();
        s
    }

    #[test]
    fn loads_every_file_and_reports_issues() {
        let c = load(&sample()).unwrap();
        assert_eq!(c.entries.len(), 4);
        assert_eq!(c.issues.len(), 1);
        assert_eq!(c.issues[0].0, "collection/bad.req.yaml");
        assert_eq!(c.issues[0].1.code, "yaml-syntax");
        assert_eq!(c.unsupported, ["collection/chat.ws.yaml"]);
    }

    #[test]
    fn moving_an_item_rewrites_only_its_file() {
        let s = sample();
        let before = s.snapshot();
        let key = move_item(&s, "collection/c.req.yaml", Some("a0"), Some("a1")).unwrap();
        assert_eq!(key, "a0V");
        let after = s.snapshot();
        let changed: Vec<_> = after
            .keys()
            .filter(|k| before.get(*k) != after.get(*k))
            .collect();
        assert_eq!(changed, ["collection/c.req.yaml"]);
        let text = String::from_utf8(after["collection/c.req.yaml"].clone()).unwrap();
        assert!(text.contains("\norder: a0V\n"), "{text}");
    }

    #[test]
    fn externalizes_large_bodies() {
        let s = MemStorage::new();
        let mut file = file::read(Kind::Request, &request("R", "big", "a0")).unwrap();
        let Item::Request(r) = &mut file.item else {
            panic!()
        };
        r.body = Some(Body {
            kind: BodyType::Json,
            content: Some("x".repeat(EXTERNAL_BODY_BYTES + 1)),
            src: None,
            fields: vec![],
            extra: Default::default(),
        });
        save(&s, "collection/big.req.yaml", &file).unwrap();
        let text = String::from_utf8(s.read("collection/big.req.yaml").unwrap()).unwrap();
        assert!(
            text.ends_with("body:\n  type: json\n  src: ./collection/big.body.json\n"),
            "{text}"
        );
        assert_eq!(
            s.read("collection/big.body.json").unwrap().len(),
            EXTERNAL_BODY_BYTES + 1
        );
    }

    #[test]
    fn checks_that_local_state_is_ignored() {
        assert!(ignores_local_state(GITIGNORE));
        assert!(!ignores_local_state("target/\n"));
    }
}
