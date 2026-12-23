//! Différences entre deux versions d'un élément.

use serde::Serialize;
use uf_model::node::{Map, Node};

use super::{Segment, discriminant, natural_keys, place, same, shown};
use crate::file::{self, Kind};
use crate::yaml;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Removed,
    Modified,
}

/// Un champ qui change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// `headers[X-Trace].value`
    pub path: String,
    /// `headers`
    pub field: String,
    /// `X-Trace` : élément nommé d'une liste.
    pub name: Option<String>,
    /// `value` : la suite du chemin.
    pub rest: String,
    pub kind: ChangeKind,
    pub before: Option<String>,
    pub after: Option<String>,
    /// Texte de plusieurs lignes : patch unifié, lignes ajoutées et retirées.
    pub patch: Option<String>,
    pub additions: u32,
    pub deletions: u32,
}

/// Différences de `before` à `after`. Réordonner des headers n'en est pas une.
pub fn diff(before: &Node, after: &Node) -> Vec<Change> {
    let mut out = Vec::new();
    walk(&mut Vec::new(), Some(before), Some(after), &mut out);
    out
}

/// Comme [`diff`], depuis le texte de deux fichiers ; `None` si l'un est illisible.
pub fn diff_texts(kind: Kind, before: &str, after: &str) -> Option<Vec<Change>> {
    let node = |text: &str| match file::read(kind, text) {
        Ok(file) => Some(file.item.to_node()),
        Err(_) => yaml::parse(text).ok().map(|doc| doc.root),
    };
    Some(diff(&node(before)?, &node(after)?))
}

fn walk(
    path: &mut Vec<Segment>,
    before: Option<&Node>,
    after: Option<&Node>,
    out: &mut Vec<Change>,
) {
    if let (Some(before), Some(after)) = (before, after)
        && same(before, after)
    {
        return;
    }
    let empty = Map::new();
    // Une auth, un body ou un header entier s'ajoute d'un bloc ; des réglages, un par un.
    let splits =
        |map: &Map| !matches!(path.last(), Some(Segment::Item(_))) && discriminant(map).is_none();
    let maps = match (before, after) {
        (Some(Node::Map(a)), Some(Node::Map(b))) => Some((a, b)),
        (Some(Node::Map(a)), None) if splits(a) => Some((a, &empty)),
        (None, Some(Node::Map(b))) if splits(b) => Some((&empty, b)),
        _ => None,
    };
    if let Some((a, b)) = maps {
        let added = b.0.iter().filter(|(key, _)| a.get(key).is_none());
        for (key, _) in a.0.iter().chain(added) {
            path.push(Segment::Key(key.clone()));
            walk(path, a.get(key), b.get(key), out);
            path.pop();
        }
        return;
    }
    let lists: Option<(&[Node], &[Node])> = match (before, after) {
        (Some(Node::Seq(a)), Some(Node::Seq(b))) => Some((a, b)),
        (Some(Node::Seq(a)), None) => Some((a, &[])),
        (None, Some(Node::Seq(b))) => Some((&[], b)),
        _ => None,
    };
    if let Some((a, b)) = lists
        && let Some(keys) = natural_keys(&[a, b])
    {
        let (ka, kb) = (&keys.lists[0], &keys.lists[1]);
        let find = |keys: &[String], items: &'_ [Node], key: &String| {
            keys.iter()
                .position(|k| k == key)
                .map(|at| items[at].clone())
        };
        let added = kb.iter().filter(|key| !ka.contains(key));
        for key in ka.iter().chain(added) {
            path.push(Segment::Item(key.clone()));
            walk(
                path,
                find(ka, a, key).as_ref(),
                find(kb, b, key).as_ref(),
                out,
            );
            path.pop();
        }
        let common = |keys: &[String], other: &[String]| -> Vec<String> {
            keys.iter().filter(|k| other.contains(k)).cloned().collect()
        };
        let (order_a, order_b) = (common(ka, kb), common(kb, ka));
        if keys.ordered && order_a != order_b {
            push(
                path,
                Some(order_a.join(", ")),
                Some(order_b.join(", ")),
                out,
            );
        }
        return;
    }
    push(path, before.map(shown), after.map(shown), out);
}

fn push(path: &[Segment], before: Option<String>, after: Option<String>, out: &mut Vec<Change>) {
    let place = place(path);
    let kind = match (&before, &after) {
        (None, _) => ChangeKind::Added,
        (_, None) => ChangeKind::Removed,
        _ => ChangeKind::Modified,
    };
    let (a, b) = (
        before.as_deref().unwrap_or(""),
        after.as_deref().unwrap_or(""),
    );
    let (mut patch, mut additions, mut deletions) = (None, 0, 0);
    if a.contains('\n') || b.contains('\n') {
        let text = diffy::create_patch(a, b).to_string();
        for line in text.lines().skip(2) {
            additions += u32::from(line.starts_with('+'));
            deletions += u32::from(line.starts_with('-'));
        }
        patch = Some(text);
    }
    out.push(Change {
        path: place.path,
        field: place.field,
        name: place.name,
        rest: place.rest,
        kind,
        before,
        after,
        patch,
        additions,
        deletions,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "format: 1\nid: R\nname: Get\nmethod: GET\n";

    fn changes(before: &str, after: &str) -> Vec<Change> {
        let text = |rest: &str| format!("{HEAD}{rest}");
        diff_texts(Kind::Request, &text(before), &text(after)).unwrap()
    }

    #[test]
    fn reordering_headers_is_not_a_change() {
        let a = "url: /\nheaders:\n  - name: A\n    value: 1\n  - name: B\n    value: 2\n";
        let b = "url: /\nheaders:\n  - name: B\n    value: \"2\"\n  - name: A\n    value: 1\n";
        assert_eq!(changes(a, b), []);
    }

    #[test]
    fn each_field_is_reported_alone() {
        let a = "url: /v1\nheaders:\n  - name: A\n    value: one\n  - name: B\n    value: two\n";
        let b = concat!(
            "url: /v2\nheaders:\n  - name: A\n    value: three\n  - name: C\n    value: four\n",
            "auth:\n  type: bearer\n  token: t\nsettings:\n  timeoutMs: 5\n",
        );
        let found: Vec<_> = changes(a, b)
            .into_iter()
            .map(|c| (c.path, c.kind, c.before, c.after))
            .collect();
        let row = |path: &str, kind, before: Option<&str>, after: Option<&str>| {
            (
                path.to_owned(),
                kind,
                before.map(str::to_owned),
                after.map(str::to_owned),
            )
        };
        use ChangeKind::{Added, Modified, Removed};
        assert_eq!(
            found,
            [
                row("url", Modified, Some("/v1"), Some("/v2")),
                row("headers[A].value", Modified, Some("one"), Some("three")),
                row("headers[B]", Removed, Some("name: B\nvalue: two"), None),
                row("headers[C]", Added, None, Some("name: C\nvalue: four")),
                row("auth", Added, None, Some("type: bearer\ntoken: t")),
                row("settings.timeoutMs", Added, None, Some("5")),
            ]
        );
    }

    #[test]
    fn long_texts_count_their_lines() {
        let a = "url: /\nscripts:\n  postResponse: |\n    a\n    b\n";
        let b = "url: /\nscripts:\n  postResponse: |\n    a\n    c\n    d\n";
        let found = changes(a, b);
        assert_eq!(found.len(), 1);
        let change = &found[0];
        assert_eq!(change.path, "scripts.postResponse");
        assert_eq!(
            (change.field.as_str(), change.rest.as_str()),
            ("scripts", "postResponse")
        );
        assert_eq!((change.additions, change.deletions), (2, 1));
        assert!(change.patch.as_ref().unwrap().contains("+d"));
    }

    #[test]
    fn moving_an_automation_step_is_a_change() {
        let text = |ids: [&str; 2]| {
            let steps: String = ids
                .iter()
                .map(|id| format!("  - id: {id}\n    request: R{id}\n"))
                .collect();
            format!("format: 1\nid: A\nname: Auto\nsteps:\n{steps}")
        };
        let found = diff_texts(Kind::Automation, &text(["a", "b"]), &text(["b", "a"])).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, "steps");
        assert_eq!(found[0].after.as_deref(), Some("b, a"));
    }
}
