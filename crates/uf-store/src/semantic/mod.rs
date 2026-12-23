//! Diff et merge au niveau du modèle (plan 36) : les champs se comparent un par
//! un, les listes d'éléments nommés par leur nom et non par leur position.

pub mod diff;
pub mod merge;

use uf_model::node::{Map, Node, Scalar};

use crate::yaml;

pub use diff::{Change, ChangeKind, diff, diff_texts};
pub use merge::{Conflict, Merged, edited, merge_file, merge_nodes, merge_texts};

/// Position dans le document : champ d'une table, ou élément nommé d'une liste.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Key(String),
    Item(String),
}

/// Chemin découpé pour l'affichage : `headers[X-Trace].value` donne le champ
/// `headers`, l'élément `X-Trace` et le reste `value`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub field: String,
    pub name: Option<String>,
    pub rest: String,
}

fn place(path: &[Segment]) -> Place {
    let text = |segments: &[Segment]| {
        let mut out = String::new();
        for segment in segments {
            match segment {
                Segment::Key(key) if out.is_empty() => out.push_str(key),
                Segment::Key(key) => {
                    out.push('.');
                    out.push_str(key);
                }
                Segment::Item(name) => out.push_str(&format!("[{name}]")),
            }
        }
        out
    };
    let field = match path.first() {
        Some(Segment::Key(key)) => key.clone(),
        _ => String::new(),
    };
    let (name, rest) = match path.get(1) {
        Some(Segment::Item(name)) => (Some(name.clone()), &path[2..]),
        _ => (None, path.get(1..).unwrap_or(&[])),
    };
    Place {
        path: text(path),
        field,
        name,
        rest: text(rest),
    }
}

/// Clés naturelles des éléments de plusieurs versions d'une même liste.
struct Keys {
    /// L'ordre compte : étapes d'une automatisation (`id`), pas les headers (`name`).
    ordered: bool,
    lists: Vec<Vec<String>>,
}

/// `None` : liste sans clé naturelle (codes de statut…), comparée d'un bloc.
fn natural_keys(lists: &[&[Node]]) -> Option<Keys> {
    let all = |field: &str| {
        lists.iter().all(|list| {
            list.iter().all(|item| {
                matches!(item, Node::Map(map) if matches!(map.get(field), Some(Node::Scalar(_))))
            })
        })
    };
    if lists.iter().all(|list| list.is_empty()) {
        return None;
    }
    let field = ["id", "name"].into_iter().find(|field| all(field))?;
    let lists = lists.iter().map(|list| {
        let mut out: Vec<String> = Vec::new();
        for item in *list {
            let Node::Map(map) = item else { continue };
            let Some(Node::Scalar(key)) = map.get(field) else {
                continue;
            };
            // Plusieurs champs du même nom : `file`, `file#2`…
            let mut name = key.text.clone();
            let mut count = 1;
            while out.contains(&name) {
                count += 1;
                name = format!("{}#{count}", key.text);
            }
            out.push(name);
        }
        out
    });
    Some(Keys {
        ordered: field == "id",
        lists: lists.collect(),
    })
}

/// Égalité de contenu : `a` et `"a"` sont la même chaîne, `1` et `"1"` non.
fn same(a: &Node, b: &Node) -> bool {
    match (a, b) {
        (Node::Scalar(a), Node::Scalar(b)) => {
            a.text == b.text && (a.plain == b.plain || !yaml::needs_quotes(&a.text))
        }
        (Node::Seq(a), Node::Seq(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Node::Map(a), Node::Map(b)) => {
            a.len() == b.len()
                && a.0
                    .iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| same(value, other)))
        }
        _ => false,
    }
}

fn same_option(a: Option<&Node>, b: Option<&Node>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// Champ qui dit le sens des autres : une auth `basic` et une auth `bearer` ne se
/// comparent pas champ par champ.
fn discriminant(map: &Map) -> Option<&str> {
    ["type", "from"]
        .into_iter()
        .find_map(|key| match map.get(key) {
            Some(Node::Scalar(Scalar { text, .. })) => Some(text.as_str()),
            _ => None,
        })
}

/// Valeur lisible : le texte d'un scalaire, sinon son YAML.
pub fn shown(node: &Node) -> String {
    match node {
        Node::Scalar(scalar) => scalar.text.clone(),
        node => yaml::emit(&yaml::Document {
            header: String::new(),
            root: node.clone(),
        })
        .trim_end()
        .to_owned(),
    }
}
