//! Un fichier de collection : type selon le chemin, version de format, lecture
//! typée et réécriture canonique.

use uf_model::CoreError;
use uf_model::automation::Automation;
use uf_model::collection::{
    Environment, Example, FORMAT, Folder, GraphqlRequest, Manifest, Request, SoapRequest,
};
use uf_model::node::Node;
use uf_model::record::{FromNode, ToNode, invalid, missing};
use uf_model::snapshot::Snapshot;

use crate::yaml::{self, Document};

/// Types de fichiers connus en P0. Les autres extensions (`.gql.yaml`…) arrivent avec leur plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Manifest,
    Folder,
    Request,
    Soap,
    Graphql,
    Environment,
    Example,
    Snapshot,
    Automation,
}

impl Kind {
    /// Type d'après un chemin relatif au dépôt : la collection peut être dans un
    /// sous-dossier.
    pub fn within(path: &str) -> Option<Kind> {
        let mut rest = path;
        loop {
            if let Some(kind) = Kind::of(rest) {
                return Some(kind);
            }
            rest = rest.split_once('/')?.1;
        }
    }

    /// Type d'après le chemin relatif à la collection, ou `None` si non géré.
    pub fn of(path: &str) -> Option<Kind> {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        if path == "ufetch.yaml" {
            Some(Kind::Manifest)
        } else if name == "_folder.yaml" && (dir == "collection" || dir.starts_with("collection/"))
        {
            Some(Kind::Folder)
        } else if name.ends_with(".req.yaml") && dir.starts_with("collection") {
            Some(Kind::Request)
        } else if name.ends_with(".soap.yaml") && dir.starts_with("collection") {
            Some(Kind::Soap)
        } else if name.ends_with(".gql.yaml") && dir.starts_with("collection") {
            Some(Kind::Graphql)
        } else if dir == "environments" && name.ends_with(".yaml") {
            Some(Kind::Environment)
        } else if name.ends_with(".auto.yaml") && dir == "automations" {
            Some(Kind::Automation)
        } else if dir.ends_with(".examples") && name.ends_with(".yaml") {
            Some(Kind::Example)
        } else if dir.starts_with("collection")
            && dir.ends_with(".snapshots")
            && name.ends_with(".yaml")
        {
            Some(Kind::Snapshot)
        } else {
            None
        }
    }
}

/// Contenu typé d'un fichier.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Manifest(Manifest),
    Folder(Folder),
    Request(Request),
    Soap(SoapRequest),
    Graphql(GraphqlRequest),
    Environment(Environment),
    Example(Example),
    Snapshot(Snapshot),
    Automation(Automation),
}

impl Item {
    /// Contenu typé d'après un arbre (fichier lu, ou brouillon venu de l'UI).
    pub fn from_node(kind: Kind, node: Node) -> Result<Item, CoreError> {
        Ok(match kind {
            Kind::Manifest => Item::Manifest(Manifest::from_node(node, "")?),
            Kind::Folder => Item::Folder(Folder::from_node(node, "")?),
            Kind::Request => Item::Request(Request::from_node(node, "")?),
            Kind::Soap => Item::Soap(SoapRequest::from_node(node, "")?),
            Kind::Graphql => Item::Graphql(GraphqlRequest::from_node(node, "")?),
            Kind::Environment => Item::Environment(Environment::from_node(node, "")?),
            Kind::Example => Item::Example(Example::from_node(node, "")?),
            Kind::Snapshot => Item::Snapshot(Snapshot::from_node(node, "")?),
            Kind::Automation => Item::Automation(Automation::from_node(node, "")?),
        })
    }

    pub fn to_node(&self) -> Node {
        match self {
            Item::Manifest(i) => i.to_node(),
            Item::Folder(i) => i.to_node(),
            Item::Request(i) => i.to_node(),
            Item::Soap(i) => i.to_node(),
            Item::Graphql(i) => i.to_node(),
            Item::Environment(i) => i.to_node(),
            Item::Example(i) => i.to_node(),
            Item::Snapshot(i) => i.to_node(),
            Item::Automation(i) => i.to_node(),
        }
    }
}

/// Fichier lu.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemFile {
    /// Commentaires de tête conservés (`# yaml-language-server: …`).
    pub header: String,
    pub item: Item,
    /// `Some(format-too-new)` : fichier d'une version plus récente, en lecture seule.
    pub read_only: Option<CoreError>,
}

/// Lit `format:` avant le reste, pour décider de la lecture seule.
fn format_version(node: &Node) -> Result<u32, CoreError> {
    let Node::Map(map) = node else {
        return Err(invalid(".", "mapping"));
    };
    let value = map.get("format").ok_or_else(|| missing("format"))?;
    let version = u32::from_node(value.clone(), "format")?;
    if version == 0 {
        return Err(invalid("format", "integer ≥ 1"));
    }
    Ok(version)
}

/// Lit un fichier de type `kind`.
pub fn read(kind: Kind, text: &str) -> Result<ItemFile, CoreError> {
    let doc = yaml::parse(text)?;
    let version = format_version(&doc.root)?;
    // Aucune migration n'existe encore : le format 1 est le premier. Une version
    // N < FORMAT serait migrée ici, en mémoire, sans réécrire le fichier.
    let read_only = (version > FORMAT).then(|| {
        CoreError::new("format-too-new")
            .arg("found", version)
            .arg("supported", FORMAT)
    });
    let item = Item::from_node(kind, doc.root).map_err(|err| read_only.clone().unwrap_or(err))?;
    Ok(ItemFile {
        header: doc.header,
        item,
        read_only,
    })
}

/// Texte canonique ; refuse d'écrire un fichier en lecture seule.
pub fn write(file: &ItemFile) -> Result<String, CoreError> {
    if let Some(err) = &file.read_only {
        return Err(err.clone());
    }
    Ok(yaml::emit(&Document {
        header: file.header.clone(),
        root: file.item.to_node(),
    }))
}

/// `ufetch fmt` : réécrit le texte en forme canonique.
pub fn format(path: &str, text: &str) -> Result<String, CoreError> {
    let kind =
        Kind::of(path).ok_or_else(|| CoreError::new("file-unsupported").arg("path", path))?;
    write(&read(kind, text)?)
}

/// `ufetch fmt --check` : vrai si le fichier est déjà canonique.
pub fn is_formatted(path: &str, text: &str) -> Result<bool, CoreError> {
    Ok(format(path, text)? == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_paths() {
        assert_eq!(Kind::of("ufetch.yaml"), Some(Kind::Manifest));
        assert_eq!(Kind::of("collection/_folder.yaml"), Some(Kind::Folder));
        assert_eq!(
            Kind::of("collection/users/_folder.yaml"),
            Some(Kind::Folder)
        );
        assert_eq!(
            Kind::of("collection/users/get.req.yaml"),
            Some(Kind::Request)
        );
        assert_eq!(Kind::of("collection/a.soap.yaml"), Some(Kind::Soap));
        assert_eq!(Kind::of("environments/dev.yaml"), Some(Kind::Environment));
        assert_eq!(
            Kind::of("collection/u/get.examples/200.yaml"),
            Some(Kind::Example)
        );
        assert_eq!(
            Kind::of("automations/export.auto.yaml"),
            Some(Kind::Automation)
        );
        assert_eq!(Kind::of("collection/chat.ws.yaml"), None);
        assert_eq!(Kind::of("specs/openapi.yaml"), None);
    }

    #[test]
    fn future_versions_are_read_only() {
        let text = "format: 2\nid: x\nname: Futur\nnewField: 1\n";
        let file = read(Kind::Manifest, text).unwrap();
        assert_eq!(file.read_only.as_ref().unwrap().code, "format-too-new");
        assert_eq!(write(&file).unwrap_err().code, "format-too-new");
        // Une version future illisible : erreur explicite, rien n'est perdu.
        let err = read(Kind::Request, "format: 9\nid: x\n").unwrap_err();
        assert_eq!(err.code, "format-too-new");
    }

    #[test]
    fn requires_a_format_version() {
        assert_eq!(
            read(Kind::Manifest, "id: x\nname: y\n").unwrap_err().code,
            "format-missing-field"
        );
        assert_eq!(
            read(Kind::Manifest, "format: 0\nid: x\nname: y\n")
                .unwrap_err()
                .code,
            "format-invalid"
        );
    }

    #[test]
    fn formats_non_canonical_files() {
        let messy = "name: Mon API\nid: '01J'\nformat: 1\nsettings: {requestDefaults: {timeoutMs: 30000}}\n";
        let path = "ufetch.yaml";
        assert!(!is_formatted(path, messy).unwrap());
        let clean = format(path, messy).unwrap();
        assert_eq!(
            clean,
            "format: 1\nid: 01J\nname: Mon API\nsettings:\n  requestDefaults:\n    timeoutMs: 30000\n"
        );
        assert!(is_formatted(path, &clean).unwrap());
    }
}
