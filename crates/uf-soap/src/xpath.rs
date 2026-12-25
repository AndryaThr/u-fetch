//! XPath 1.0 sur une réponse. Les préfixes déclarés dans le document sont
//! utilisables tels quels.

// Un nœud de `sxd` se compare par son adresse, qui ne change pas.
#![allow(clippy::mutable_key_type)]

use std::collections::HashMap;

use serde_json::Value;
use sxd_xpath::nodeset::Node;
use sxd_xpath::{Context, Factory};
use uf_model::CoreError;

use crate::xml;

/// Analyse l'expression seule.
pub fn check(path: &str) -> Result<(), CoreError> {
    compile(path).map(|_| ())
}

fn compile(path: &str) -> Result<sxd_xpath::XPath, CoreError> {
    let error = || CoreError::new("automation-xpath-invalid").arg("path", path);
    Factory::new()
        .build(path)
        .map_err(|_| error())?
        .ok_or_else(error)
}

/// Texte, nombre ou booléen ; plusieurs nœuds donnent une liste, aucun `None`.
/// `namespaces` : préfixes déclarés par l'appelant, prioritaires.
pub fn evaluate(
    path: &str,
    text: &str,
    namespaces: &[(String, String)],
) -> Result<Option<Value>, CoreError> {
    run(path, text, namespaces, false)
}

/// Comme [`evaluate`], mais un élément qui a des attributs ou des enfants donne un
/// objet JSON plutôt que son texte.
pub fn items(path: &str, text: &str) -> Result<Option<Value>, CoreError> {
    run(path, text, &[], true)
}

fn run(
    path: &str,
    text: &str,
    namespaces: &[(String, String)],
    objects: bool,
) -> Result<Option<Value>, CoreError> {
    let read = |value: sxd_xpath::Value<'_>, own: Pairs<'_, '_>| match value {
        sxd_xpath::Value::Boolean(value) => Some(Value::Bool(value)),
        sxd_xpath::Value::Number(value) => serde_json::Number::from_f64(value).map(Value::Number),
        sxd_xpath::Value::String(value) => (!value.is_empty()).then_some(Value::String(value)),
        sxd_xpath::Value::Nodeset(nodes) => {
            let mut texts: Vec<Value> = nodes
                .document_order()
                .iter()
                .map(|node| match own.get(node).filter(|_| objects) {
                    Some(element) => xml::to_json(element),
                    None => Value::String(node.string_value()),
                })
                .collect();
            match texts.len() {
                0 => None,
                1 => texts.pop(),
                _ => Some(Value::Array(texts)),
            }
        }
    };
    with(path, text, namespaces, read)
}

/// `text` avec un autre contenu pour le premier élément désigné par `path` ;
/// `None` s'il n'y en a pas. `value` est du XML déjà échappé.
pub fn set_text(
    path: &str,
    text: &str,
    namespaces: &[(String, String)],
    value: &str,
) -> Result<Option<String>, CoreError> {
    with(path, text, namespaces, |found, own| {
        let sxd_xpath::Value::Nodeset(nodes) = found else {
            return None;
        };
        let first = nodes.document_order().into_iter().next()?;
        let node = match first {
            Node::Text(_) => first.parent()?,
            node => node,
        };
        own.get(&node)
            .map(|element| xml::set_content(text, element, value))
    })
}

type Pairs<'a, 'd> = HashMap<Node<'d>, &'a xml::Element>;

fn with<T>(
    path: &str,
    text: &str,
    namespaces: &[(String, String)],
    read: impl FnOnce(sxd_xpath::Value<'_>, Pairs<'_, '_>) -> T,
) -> Result<T, CoreError> {
    let compiled = compile(path)?;
    let not_xml = || CoreError::new("automation-response-not-xml");
    let clean = text.trim_start_matches('\u{feff}').trim();
    // Même lecteur que le reste : DTD refusée, profondeur bornée.
    let root = xml::parse(text).map_err(|e| {
        if e.code == "xml-invalid" {
            not_xml()
        } else {
            e
        }
    })?;
    let package = sxd_document::parser::parse(clean).map_err(|_| not_xml())?;
    let document = package.as_document();
    let mut context = Context::new();
    context.set_namespace("xml", "http://www.w3.org/XML/1998/namespace");
    let mut known = vec!["xml"];
    let mut pending = vec![&root];
    while let Some(element) = pending.pop() {
        for (prefix, uri) in element.namespaces() {
            context.set_namespace(prefix, uri);
            known.push(prefix);
        }
        pending.extend(element.elements());
    }
    for (prefix, uri) in namespaces {
        context.set_namespace(prefix, uri);
        known.push(prefix);
    }
    // `sxd-xpath` s'arrête net sur un préfixe qu'il ne connaît pas.
    if prefixes(path).iter().any(|prefix| !known.contains(prefix)) {
        return Err(CoreError::new("automation-xpath-invalid").arg("path", path));
    }
    let value = compiled
        .evaluate(&context, document.root())
        .map_err(|_| CoreError::new("automation-xpath-invalid").arg("path", path))?;
    Ok(read(value, pair(&root, document.root())))
}

/// Préfixes de noms d'une expression (`a:b`, `a:*`), sans les textes entre
/// guillemets ni les axes (`self::b`).
fn prefixes(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut quote = None;
    let mut chars = path.char_indices().peekable();
    // Dernier nom lu ; des espaces peuvent le séparer du `:`.
    let mut name: Option<std::ops::Range<usize>> = None;
    while let Some((at, c)) = chars.next() {
        if let Some(open) = quote {
            quote = (c != open).then_some(open);
            continue;
        }
        if !c.is_ascii() || c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
            let end = at + c.len_utf8();
            match &mut name {
                Some(name) if name.end == at => name.end = end,
                _ => name = Some(at..end),
            }
        } else if c == ':' {
            if chars.next_if(|(_, next)| *next == ':').is_none()
                && let Some(name) = name.take()
            {
                out.push(&path[name]);
            }
            name = None;
        } else if !c.is_whitespace() {
            quote = matches!(c, '\'' | '"').then_some(c);
            name = None;
        }
    }
    out
}

/// Les deux arbres viennent du même texte : leurs éléments se suivent.
fn pair<'a, 'd>(root: &'a xml::Element, document: sxd_document::dom::Root<'d>) -> Pairs<'a, 'd> {
    let first = document.children().into_iter().find_map(|c| c.element());
    let mut pending: Vec<_> = first.map(|theirs| (root, theirs)).into_iter().collect();
    let mut out = HashMap::new();
    while let Some((ours, theirs)) = pending.pop() {
        out.insert(theirs.into(), ours);
        let children = theirs.children().into_iter().filter_map(|c| c.element());
        pending.extend(ours.elements().zip(children));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_prefix_is_an_error_and_not_a_crash() {
        let text = r#"<a:r xmlns:a="u" xml:lang="fr"><a:b>1</a:b></a:r>"#;
        let code = |path| evaluate(path, text, &[]).map_err(|e| e.code);
        for path in [
            "//z:b",
            "//z:*",
            "//a:b[@z:c]",
            "//a:b/child::z :c",
            "//ca\u{fffd}:b",
        ] {
            assert_eq!(code(path), Err("automation-xpath-invalid".into()), "{path}");
        }
        assert_eq!(code("//a:b/self::a:b"), Ok(Some(Value::from("1"))));
        assert_eq!(code("string(/a:r/@xml:lang)"), Ok(Some(Value::from("fr"))));
        assert_eq!(
            code("concat('z:y', \"it's z:x\")"),
            Ok(Some(Value::from("z:yit's z:x")))
        );
    }

    #[test]
    fn items_keep_the_structure_of_elements() {
        let text = "<a:l xmlns:a=\"urn:a\"><a:p id=\"1\"><a:n>x</a:n></a:p><a:p><a:n>y</a:n></a:p><a:t>z</a:t></a:l>";
        assert_eq!(
            items("//a:p", text).unwrap(),
            Some(serde_json::json!([{ "@id": "1", "n": "x" }, { "n": "y" }]))
        );
        assert_eq!(items("//a:t", text).unwrap(), Some("z".into()));
        assert_eq!(items("//a:none", text).unwrap(), None);
        let own = [("b".to_owned(), "urn:a".to_owned())];
        let set = set_text("//b:p[2]/b:n/text()", text, &own, "{{v}}").unwrap();
        assert_eq!(set.unwrap(), text.replace(">y<", ">{{v}}<"));
        assert_eq!(set_text("//b:none", text, &own, "").unwrap(), None);
    }
}
