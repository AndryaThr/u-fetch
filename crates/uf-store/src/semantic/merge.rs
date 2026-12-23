//! Merge à trois voies, champ par champ.

use uf_model::CoreError;
use uf_model::node::{Map, Node};

use super::{Place, Segment, discriminant, natural_keys, place, same_option, shown};
use crate::file::{self, Item, ItemFile, Kind};
use crate::yaml::{self, Document};

/// Champ modifié des deux côtés, avec des valeurs différentes. `None` : absent.
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub place: Place,
    pub base: Option<Node>,
    pub ours: Option<Node>,
    pub theirs: Option<Node>,
    /// Texte de plusieurs lignes fusionné, marqueurs sur les seules lignes en conflit.
    text: Option<String>,
}

impl Conflict {
    /// Point de départ d'une saisie : le texte fusionné, sinon une des deux versions.
    pub fn draft(&self) -> String {
        match (&self.text, self.ours.as_ref().or(self.theirs.as_ref())) {
            (Some(text), _) => text.clone(),
            (None, node) => node.map(shown).unwrap_or_default(),
        }
    }

    /// Les deux versions entre des marqueurs, comme git les écrit.
    pub fn marked(&self) -> String {
        if let Some(text) = &self.text {
            return text.clone();
        }
        let side = |node: &Option<Node>| {
            node.as_ref()
                .map(|node| format!("{}\n", shown(node).trim_end_matches('\n')))
                .unwrap_or_default()
        };
        format!(
            "<<<<<<< ours\n{}||||||| original\n{}=======\n{}>>>>>>> theirs\n",
            side(&self.ours),
            side(&self.base),
            side(&self.theirs)
        )
    }
}

/// Fichier fusionné ; avec des conflits, `text` porte les valeurs du résolveur.
#[derive(Debug, Clone, PartialEq)]
pub struct Merged {
    pub text: String,
    pub conflicts: Vec<Conflict>,
}

/// Valeur à écrire pour un conflit ; `None` retire le champ.
pub type Resolve<'a> = &'a mut dyn FnMut(&Conflict) -> Option<Node>;

/// Fusionne `ours` et `theirs`, issus de `base` (absente : ajout des deux côtés).
pub fn merge_nodes(
    base: Option<&Node>,
    ours: &Node,
    theirs: &Node,
    resolve: Resolve<'_>,
) -> (Node, Vec<Conflict>) {
    let mut merge = Merge {
        path: Vec::new(),
        conflicts: Vec::new(),
        resolve,
    };
    let node = merge.node(base, Some(ours), Some(theirs));
    (
        node.unwrap_or_else(|| Node::Map(Map::new())),
        merge.conflicts,
    )
}

/// Fusionne trois versions d'un fichier. Erreur si l'une est illisible, ou écrite
/// par une version plus récente d'u-fetch : ses champs n'ont pas de sens ici.
pub fn merge_texts(
    kind: Kind,
    base: &str,
    ours: &str,
    theirs: &str,
    resolve: Resolve<'_>,
) -> Result<Merged, CoreError> {
    let read = |text: &str| -> Result<ItemFile, CoreError> {
        let file = file::read(kind, text)?;
        match file.read_only {
            Some(error) => Err(error),
            None => Ok(file),
        }
    };
    let base = if base.trim().is_empty() {
        None
    } else {
        Some(read(base)?)
    };
    let (ours, theirs) = (read(ours)?, read(theirs)?);
    let header = if base.as_ref().is_some_and(|base| base.header == ours.header) {
        theirs.header
    } else {
        ours.header
    };
    let base = base.map(|file| file.item.to_node());
    let (root, conflicts) = merge_nodes(
        base.as_ref(),
        &ours.item.to_node(),
        &theirs.item.to_node(),
        resolve,
    );
    let text = match Item::from_node(kind, root.clone()) {
        Ok(item) => file::write(&ItemFile {
            header,
            item,
            read_only: None,
        })?,
        // Des marqueurs à la place d'un booléen ou d'une table : le fichier reste du
        // YAML, et se relira une fois le conflit résolu.
        Err(_) if !conflicts.is_empty() => yaml::emit(&Document { header, root }),
        Err(error) => return Err(error),
    };
    Ok(Merged { text, conflicts })
}

struct Merge<'a> {
    path: Vec<Segment>,
    conflicts: Vec<Conflict>,
    resolve: Resolve<'a>,
}

impl Merge<'_> {
    fn node(
        &mut self,
        base: Option<&Node>,
        ours: Option<&Node>,
        theirs: Option<&Node>,
    ) -> Option<Node> {
        if same_option(ours, theirs) || same_option(base, theirs) {
            return ours.cloned();
        }
        if same_option(base, ours) {
            return theirs.cloned();
        }
        // Un champ vide n'est pas écrit : absent d'un côté, il vaut une table ou une
        // liste vide, sauf pour un élément de liste ou une auth, supprimés en entier.
        let sides = [base, ours, theirs];
        let whole = matches!(self.path.last(), Some(Segment::Item(_)))
            || sides
                .iter()
                .flatten()
                .any(|side| matches!(side, Node::Map(map) if discriminant(map).is_some()));
        if !whole || ours.is_some() && theirs.is_some() {
            let none = Map::new();
            if let [Some(base), Some(ours), Some(theirs)] = sides.map(|side| match side {
                Some(Node::Map(map)) => Some(map),
                None => Some(&none),
                _ => None,
            }) {
                let kind = discriminant(ours);
                let alike = kind == discriminant(theirs)
                    && (kind.is_none() || base.is_empty() || kind == discriminant(base));
                if alike {
                    let merged = self.map(base, ours, theirs);
                    return (!merged.is_empty()).then_some(Node::Map(merged));
                }
            }
        }
        if let [Some(base), Some(ours), Some(theirs)] = sides.map(|side| match side {
            Some(Node::Seq(items)) => Some(&items[..]),
            None => Some(&[][..]),
            _ => None,
        }) && let Some(merged) = self.list(base, ours, theirs)
        {
            return (!merged.is_empty()).then_some(Node::Seq(merged));
        }
        match (ours, theirs) {
            (Some(Node::Scalar(a)), Some(Node::Scalar(b)))
                if a.text.contains('\n') || b.text.contains('\n') =>
            {
                let original = match base {
                    Some(Node::Scalar(base)) => base.text.as_str(),
                    _ => "",
                };
                return match diffy::merge(original, &a.text, &b.text) {
                    Ok(text) => Some(Node::string(text)),
                    Err(text) => self.conflict(base, ours, theirs, Some(text)),
                };
            }
            _ => {}
        }
        self.conflict(base, ours, theirs, None)
    }

    fn conflict(
        &mut self,
        base: Option<&Node>,
        ours: Option<&Node>,
        theirs: Option<&Node>,
        text: Option<String>,
    ) -> Option<Node> {
        let conflict = Conflict {
            place: place(&self.path),
            base: base.cloned(),
            ours: ours.cloned(),
            theirs: theirs.cloned(),
            text,
        };
        let value = (self.resolve)(&conflict);
        self.conflicts.push(conflict);
        value
    }

    fn map(&mut self, base: &Map, ours: &Map, theirs: &Map) -> Map {
        let keys = |map: &Map| map.0.iter().map(|(key, _)| key.clone()).collect::<Vec<_>>();
        let mut out = Map::new();
        for key in order(&keys(base), &keys(ours), &keys(theirs)) {
            self.path.push(Segment::Key(key.clone()));
            let value = self.node(base.get(&key), ours.get(&key), theirs.get(&key));
            self.path.pop();
            if let Some(value) = value {
                out.push(key, value);
            }
        }
        out
    }

    /// `None` : pas de clé naturelle, ou étapes déplacées différemment des deux côtés.
    fn list(&mut self, base: &[Node], ours: &[Node], theirs: &[Node]) -> Option<Vec<Node>> {
        let keys = natural_keys(&[base, ours, theirs])?;
        let [kb, ko, kt] = &keys.lists[..] else {
            return None;
        };
        if keys.ordered {
            let common = |list: &[String]| -> Vec<String> {
                list.iter()
                    .filter(|key| kb.contains(key) && ko.contains(key) && kt.contains(key))
                    .cloned()
                    .collect()
            };
            let (b, o, t) = (common(kb), common(ko), common(kt));
            if o != b && t != b && o != t {
                return None;
            }
        }
        let find = |keys: &[String], items: &[Node], key: &String| {
            keys.iter()
                .position(|k| k == key)
                .map(|at| items[at].clone())
        };
        let mut out = Vec::new();
        for key in order(kb, ko, kt) {
            self.path.push(Segment::Item(key.clone()));
            let value = self.node(
                find(kb, base, &key).as_ref(),
                find(ko, ours, &key).as_ref(),
                find(kt, theirs, &key).as_ref(),
            );
            self.path.pop();
            out.extend(value);
        }
        Some(out)
    }
}

/// Clés des deux côtés : l'ordre de celui qui l'a changé, l'autre inséré après son
/// voisin.
fn order(base: &[String], ours: &[String], theirs: &[String]) -> Vec<String> {
    let common = |list: &[String]| -> Vec<String> {
        list.iter()
            .filter(|key| base.contains(key) && ours.contains(key) && theirs.contains(key))
            .cloned()
            .collect()
    };
    let (first, second) = if common(ours) == common(base) {
        (theirs, ours)
    } else {
        (ours, theirs)
    };
    let mut out = first.to_vec();
    for (at, key) in second.iter().enumerate() {
        if out.contains(key) {
            continue;
        }
        let after = second[..at]
            .last()
            .and_then(|previous| out.iter().position(|k| k == previous));
        out.insert(after.map_or(0, |at| at + 1), key.clone());
    }
    out
}

/// Fusion d'un fichier du dépôt, comme `git merge-file` : le texte, et vrai s'il reste
/// des conflits. Champ par champ si `path` est un fichier de collection lisible des
/// trois côtés, ligne par ligne sinon.
pub fn merge_file(path: &str, base: &str, ours: &str, theirs: &str) -> (String, bool) {
    let mark = &mut |conflict: &Conflict| Some(Node::string(conflict.marked()));
    if let Some(kind) = Kind::within(path)
        && let Ok(merged) = merge_texts(kind, base, ours, theirs, mark)
    {
        return (merged.text, !merged.conflicts.is_empty());
    }
    match diffy::merge(base, ours, theirs) {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    }
}

/// Valeur saisie à la main pour un conflit, du même genre que ses deux versions.
pub fn edited(conflict: &Conflict, text: &str) -> Result<Node, CoreError> {
    let sides: Vec<&Node> = [&conflict.ours, &conflict.theirs, &conflict.base]
        .into_iter()
        .flatten()
        .collect();
    if sides.iter().all(|side| matches!(side, Node::Scalar(_))) {
        let plain = sides
            .iter()
            .any(|side| matches!(side, Node::Scalar(scalar) if scalar.plain));
        return Ok(if plain && yaml::plain_safe(text) {
            Node::plain(text)
        } else {
            Node::string(text)
        });
    }
    Ok(yaml::parse(text)?.root)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::super::diff;
    use super::*;

    const HEAD: &str = "format: 1\nid: R\nname: Get\nmethod: GET\n";

    fn merged(base: &str, ours: &str, theirs: &str) -> Merged {
        let text = |rest: &str| format!("{HEAD}{rest}");
        merge_texts(
            Kind::Request,
            &text(base),
            &text(ours),
            &text(theirs),
            &mut |conflict| Some(Node::string(conflict.marked())),
        )
        .unwrap()
    }

    #[test]
    fn different_fields_merge() {
        let base = "url: /v1\nheaders:\n  - name: A\n    value: one\n  - name: B\n    value: two\n";
        let ours =
            "url: /v2\nheaders:\n  - name: A\n    value: one\n  - name: B\n    value: three\n";
        let theirs = "url: /v1\nheaders:\n  - name: C\n    value: nine\n  - name: A\n    value: one\n    enabled: false\n  - name: B\n    value: two\ndocs: hi\n";
        let out = merged(base, ours, theirs);
        assert_eq!(out.conflicts, []);
        assert_eq!(
            out.text,
            format!(
                "{HEAD}url: /v2\nheaders:\n  - name: C\n    value: nine\n  - name: A\n    value: one\n    enabled: false\n  - name: B\n    value: three\ndocs: hi\n"
            )
        );
    }

    #[test]
    fn the_same_field_conflicts_alone() {
        let out = merged("url: /a\n", "url: /b\ndocs: x\n", "url: /c\n");
        assert_eq!(out.conflicts.len(), 1);
        assert_eq!(out.conflicts[0].place.path, "url");
        // Le fichier se relit : seule l'URL porte des marqueurs.
        let file = file::read(Kind::Request, &out.text).unwrap();
        let Item::Request(request) = file.item else {
            panic!()
        };
        assert!(request.url.contains("<<<<<<< ours\n/b\n"));
        assert_eq!(request.docs.as_deref(), Some("x"));
        // Supprimer d'un côté, modifier de l'autre : conflit aussi.
        let one = "url: /\nheaders:\n  - name: A\n    value: 1\n";
        let two = "url: /\nheaders:\n  - name: A\n    value: 2\n";
        let out = merged(one, "url: /\n", two);
        assert_eq!(out.conflicts[0].place.path, "headers[A]");
        assert_eq!(out.conflicts[0].ours, None);
        // Vider une liste ou des réglages n'empêche pas d'en ajouter en face.
        let both = "url: /\nheaders:\n  - name: A\n    value: 1\n  - name: B\n    value: 2\n";
        let out = merged(one, "url: /\n", both);
        assert_eq!(out.conflicts, []);
        assert!(out.text.contains("- name: B") && !out.text.contains("- name: A"));
    }

    #[test]
    fn scripts_merge_line_by_line() {
        let script = |lines: &str| format!("url: /\nscripts:\n  preRequest: |\n{lines}");
        let base = script("    a\n    b\n    c\n    d\n    e\n");
        let ours = script("    A\n    b\n    c\n    d\n    e\n");
        let theirs = script("    a\n    b\n    c\n    d\n    E\n");
        let out = merged(&base, &ours, &theirs);
        assert_eq!(out.conflicts, []);
        assert!(out.text.contains("    A\n    b\n    c\n    d\n    E\n"));
        let other = script("    X\n    b\n    c\n    d\n    e\n");
        let out = merged(&base, &ours, &other);
        assert_eq!(out.conflicts.len(), 1);
        assert!(out.conflicts[0].marked().contains(">>>>>>> theirs\nb\n"));
    }

    #[test]
    fn an_auth_changed_to_another_type_is_not_mixed() {
        let base = "url: /\nauth:\n  type: bearer\n  token: a\n";
        let ours = "url: /\nauth:\n  type: basic\n  username: u\n  password: p\n";
        let theirs = "url: /\nauth:\n  type: bearer\n  token: b\n";
        let out = merged(base, ours, theirs);
        assert_eq!(out.conflicts.len(), 1);
        assert_eq!(out.conflicts[0].place.path, "auth");
    }

    #[test]
    fn a_newer_format_is_refused() {
        let new = "format: 2\nid: R\nname: a\nmethod: GET\nurl: /\n";
        let error = merge_texts(Kind::Request, new, new, new, &mut |c| c.ours.clone());
        assert_eq!(error.unwrap_err().code, "format-too-new");
    }

    /// Petits documents : peu de noms et de valeurs, pour que les côtés se croisent.
    fn document() -> impl Strategy<Value = Node> {
        let text = prop_oneof!["[ab]", "[ab]\n[ab]\n", "[ab]\n[ab]\n[ab]"];
        let entry = ("[A-C]", "[12]").prop_map(|(name, value)| {
            let mut map = Map::new();
            map.push("name", Node::string(name));
            map.push("value", Node::string(value));
            Node::Map(map)
        });
        let list = prop::collection::vec(entry, 0..4).prop_map(Node::Seq);
        let value = prop_oneof![3 => text.prop_map(Node::string), 2 => list];
        prop::collection::btree_map("[u-z]", value, 0..5)
            .prop_map(|fields| Node::Map(Map(fields.into_iter().collect())))
    }

    /// `base` avec d'autres valeurs pour les champs de `keys` seulement.
    fn altered(base: &Node, other: &Node, keys: &[&str]) -> Node {
        let (Node::Map(base), Node::Map(other)) = (base, other) else {
            panic!()
        };
        let mut out = base.clone();
        for key in keys {
            out.take(key);
            if let Some(value) = other.get(key) {
                out.push(*key, value.clone());
            }
        }
        Node::Map(out)
    }

    proptest! {
        #[test]
        fn merging_twice_the_same_side_gives_it_back(base in document(), side in document()) {
            let (merged, conflicts) = merge_nodes(Some(&base), &side, &side, &mut |_| None);
            prop_assert_eq!(merged, side.clone());
            prop_assert!(conflicts.is_empty());
            // Un seul côté a changé : il l'emporte, dans les deux sens.
            for (a, b) in [(&side, &base), (&base, &side)] {
                let (merged, conflicts) = merge_nodes(Some(&base), a, b, &mut |_| None);
                prop_assert_eq!(&merged, &side);
                prop_assert!(conflicts.is_empty());
            }
        }

        #[test]
        fn disjoint_fields_merge_in_any_order(
            base in document(), one in document(), two in document(),
        ) {
            let ours = altered(&base, &one, &["u", "v", "w"]);
            let theirs = altered(&base, &two, &["x", "y", "z"]);
            let (a, first) = merge_nodes(Some(&base), &ours, &theirs, &mut |_| None);
            let (b, second) = merge_nodes(Some(&base), &theirs, &ours, &mut |_| None);
            prop_assert!(first.is_empty() && second.is_empty());
            prop_assert_eq!(diff(&a, &b), vec![]);
            // Tout ce que chaque côté a changé est là.
            let expected = altered(&ours, &two, &["x", "y", "z"]);
            prop_assert_eq!(diff(&expected, &a), vec![]);
        }

        #[test]
        fn conflicts_are_the_same_from_both_sides(
            base in document(), ours in document(), theirs in document(),
        ) {
            let paths = |a: &Node, b: &Node| {
                let (_, conflicts) = merge_nodes(Some(&base), a, b, &mut |c| c.ours.clone());
                let mut out: Vec<String> =
                    conflicts.into_iter().map(|c| c.place.path).collect();
                out.sort();
                out
            };
            prop_assert_eq!(paths(&ours, &theirs), paths(&theirs, &ours));
        }
    }
}
