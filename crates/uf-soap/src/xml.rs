//! XML sans DTD ni entité externe : arbre, écriture, retouches du texte d'origine.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use uf_model::CoreError;

/// Profondeur maximale : chaque niveau est un appel récursif des parcours.
pub const MAX_DEPTH: usize = 256;
/// Taille maximale d'un document.
pub const MAX_SIZE: usize = 64 * 1024 * 1024;

pub const XMLNS: &str = "http://www.w3.org/2000/xmlns/";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// Nom qualifié : namespace (vide : aucun) et nom local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct QName {
    pub ns: String,
    pub local: String,
}

impl QName {
    pub fn new(ns: impl Into<String>, local: impl Into<String>) -> Self {
        Self {
            ns: ns.into(),
            local: local.into(),
        }
    }
}

impl std::fmt::Display for QName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.ns.is_empty() {
            f.write_str(&self.local)
        } else {
            write!(f, "{{{}}}{}", self.ns, self.local)
        }
    }
}

type Scope = Arc<BTreeMap<String, String>>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attribute {
    pub name: QName,
    /// Préfixe écrit dans le texte ; la canonisation doit le conserver.
    pub prefix: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Child {
    Element(Element),
    Text(String),
}

/// Élément, avec les préfixes visibles à cet endroit et sa place dans le texte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    pub name: QName,
    /// Préfixe écrit dans le texte ; la canonisation doit le conserver.
    pub prefix: String,
    pub attributes: Vec<Attribute>,
    pub children: Vec<Child>,
    scope: Scope,
    /// Octets de la balise d'ouverture, puis de tout l'élément.
    pub start: (usize, usize),
    pub end: usize,
}

impl Element {
    pub fn new(name: QName) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    pub fn is(&self, ns: &str, local: &str) -> bool {
        self.name.ns == ns && self.name.local == local
    }

    /// Attribut sans namespace.
    pub fn attr(&self, local: &str) -> Option<&str> {
        self.attr_ns("", local)
    }

    pub fn attr_ns(&self, ns: &str, local: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|a| a.name.ns == ns && a.name.local == local)
            .map(|a| a.value.as_str())
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            Child::Element(element) => Some(element),
            Child::Text(_) => None,
        })
    }

    pub fn child(&self, ns: &str, local: &str) -> Option<&Element> {
        self.elements().find(|e| e.is(ns, local))
    }

    /// Texte de l'élément et de ses descendants.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for child in &self.children {
            match child {
                Child::Text(text) => out.push_str(text),
                Child::Element(element) => out.push_str(&element.text()),
            }
        }
        out
    }

    /// Nom `préfixe:nom` écrit dans une valeur ; sans préfixe, le namespace par
    /// défaut. `None` si le préfixe n'est pas déclaré.
    pub fn qname(&self, value: &str) -> Option<QName> {
        let value = value.trim();
        let (prefix, local) = value.split_once(':').unwrap_or(("", value));
        let ns = match (prefix, self.scope.get(prefix)) {
            ("xml", _) => XML,
            (_, Some(ns)) => ns,
            ("", None) => "",
            _ => return None,
        };
        Some(QName::new(ns, local))
    }

    /// Préfixes visibles depuis cet élément.
    pub fn namespaces(&self) -> impl Iterator<Item = (&str, &str)> {
        self.scope.iter().map(|(p, ns)| (p.as_str(), ns.as_str()))
    }
}

fn invalid(message: impl Into<String>, text: &str, offset: usize) -> CoreError {
    let (line, column) = position(text, offset);
    CoreError::new("xml-invalid")
        .arg("message", message.into())
        .arg("line", line)
        .arg("column", column)
}

/// Ligne et colonne (à partir de 1) d'un décalage en octets.
pub fn position(text: &str, offset: usize) -> (u32, u32) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or_default();
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(column.chars().count() + 1).unwrap_or(u32::MAX),
    )
}

/// Texte d'un document : BOM UTF-8 ou UTF-16, sinon UTF-8.
pub fn decode(bytes: &[u8]) -> String {
    let wide = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks().0.iter().map(|b| read(*b)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Lit un document. Une DTD est refusée, ce qui exclut les entités externes et
/// les « billion laughs » ; taille et profondeur sont bornées.
pub fn parse(text: &str) -> Result<Element, CoreError> {
    if text.len() > MAX_SIZE {
        return Err(CoreError::new("xml-too-large").arg("max", MAX_SIZE as u64));
    }
    let mut reader = Reader::from_str(text);
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    loop {
        let before = offset(&reader);
        let event = reader
            .read_event()
            .map_err(|e| invalid(e.to_string(), text, before))?;
        let after = offset(&reader);
        let outside = |what: &str| invalid(what, text, before);
        match event {
            Event::Start(tag) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(CoreError::new("xml-too-deep").arg("max", MAX_DEPTH as u64));
                }
                if root.is_some() {
                    return Err(outside("second root element"));
                }
                let parent = stack.last();
                let element = open(&tag, parent, text, (before, after))?;
                stack.push(element);
            }
            Event::Empty(tag) => {
                let mut element = open(&tag, stack.last(), text, (before, after))?;
                element.end = after;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(Child::Element(element)),
                    None if root.is_none() => root = Some(element),
                    None => return Err(outside("second root element")),
                }
            }
            Event::End(_) => {
                let mut element = stack.pop().ok_or_else(|| outside("unexpected end tag"))?;
                element.end = after;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(Child::Element(element)),
                    None => root = Some(element),
                }
            }
            Event::Text(content) => {
                let content = content.xml10_content();
                match stack.last_mut() {
                    Some(parent) => push_text(parent, &content),
                    None if content.trim().is_empty() => {}
                    None => return Err(outside("text outside of the root element")),
                }
            }
            Event::CData(content) => match stack.last_mut() {
                Some(parent) => push_text(parent, &content.xml10_content()),
                None => return Err(outside("text outside of the root element")),
            },
            Event::GeneralRef(reference) => {
                let resolved = if reference.is_char_ref() {
                    reference
                        .resolve_char_ref()
                        .map_err(|e| outside(&e.to_string()))?
                        .map(String::from)
                } else {
                    entity(reference.as_ref()).map(str::to_owned)
                };
                let resolved = resolved.ok_or_else(|| {
                    CoreError::new("xml-entity-unknown").arg("name", reference.as_ref())
                })?;
                match stack.last_mut() {
                    Some(parent) => push_text(parent, &resolved),
                    None => return Err(outside("text outside of the root element")),
                }
            }
            Event::DocType(_) => return Err(CoreError::new("xml-dtd-forbidden")),
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(invalid("unclosed element", text, text.len()));
    }
    root.ok_or_else(|| invalid("no root element", text, text.len()))
}

fn offset(reader: &Reader<&[u8]>) -> usize {
    usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX)
}

fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "lt" => "<",
        "gt" => ">",
        "amp" => "&",
        "apos" => "'",
        "quot" => "\"",
        _ => return None,
    })
}

fn push_text(parent: &mut Element, text: &str) {
    if let Some(Child::Text(last)) = parent.children.last_mut() {
        last.push_str(text);
    } else if !text.is_empty() {
        parent.children.push(Child::Text(text.to_owned()));
    }
}

fn prefix_of(name: &str) -> String {
    name.split_once(':')
        .map_or_else(String::new, |(prefix, _)| prefix.to_owned())
}

fn open(
    tag: &BytesStart<'_>,
    parent: Option<&Element>,
    text: &str,
    start: (usize, usize),
) -> Result<Element, CoreError> {
    let failed = |message: String| invalid(message, text, start.0);
    let mut raw: Vec<(String, String)> = Vec::new();
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|e| failed(e.to_string()))?;
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|e| failed(e.to_string()))?
            .into_owned();
        raw.push((attribute.key.as_ref().to_owned(), value));
    }
    let mut scope = parent.map(|p| p.scope.clone()).unwrap_or_default();
    for (name, value) in &raw {
        let prefix = match name.strip_prefix("xmlns") {
            Some("") => "",
            Some(rest) if rest.starts_with(':') => &rest[1..],
            _ => continue,
        };
        Arc::make_mut(&mut scope).insert(prefix.to_owned(), value.clone());
    }
    let resolve = |name: &str, attribute: bool| -> Result<QName, CoreError> {
        let (prefix, local) = name.split_once(':').unwrap_or(("", name));
        let ns = match prefix {
            "" if attribute => "",
            "xml" => XML,
            "xmlns" => XMLNS,
            _ => match scope.get(prefix) {
                Some(ns) => ns,
                None if prefix.is_empty() => "",
                None => return Err(failed(format!("undeclared prefix {prefix}"))),
            },
        };
        Ok(QName::new(ns, local))
    };
    let name = resolve(tag.name().as_ref(), false)?;
    let mut attributes = Vec::with_capacity(raw.len());
    for (name, value) in &raw {
        if name == "xmlns" || name.starts_with("xmlns:") {
            continue;
        }
        attributes.push(Attribute {
            name: resolve(name, true)?,
            prefix: prefix_of(name),
            value: value.clone(),
        });
    }
    Ok(Element {
        name,
        prefix: prefix_of(tag.name().as_ref()),
        attributes,
        children: Vec::new(),
        scope,
        start,
        end: start.1,
    })
}

/// Texte échappé pour un nœud ou un attribut.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Écrit un arbre indenté ; tous les namespaces sont déclarés sur la racine.
/// `prefixes` : préfixe voulu par namespace.
pub fn write(root: &Element, prefixes: &[(String, String)]) -> String {
    let mut writer = Writer {
        prefixes: prefixes
            .iter()
            .filter(|(prefix, _)| !prefix.is_empty())
            .cloned()
            .collect(),
        used: Vec::new(),
    };
    let mut body = String::new();
    writer.element(root, 0, &mut body);
    // Les déclarations suivent le nom de la racine, connues une fois l'arbre écrit.
    let at = 1 + writer.name(&root.name).len();
    let declarations: String = writer
        .used
        .iter()
        .map(|(prefix, ns)| format!(" xmlns:{prefix}=\"{}\"", escape(ns)))
        .collect();
    body.insert_str(at, &declarations);
    body
}

struct Writer {
    prefixes: Vec<(String, String)>,
    used: Vec<(String, String)>,
}

impl Writer {
    fn prefix(&mut self, ns: &str) -> String {
        if let Some((prefix, _)) = self.used.iter().find(|(_, known)| known == ns) {
            return prefix.clone();
        }
        let taken = |prefix: &str, used: &[(String, String)]| used.iter().any(|(p, _)| p == prefix);
        let prefix = self
            .prefixes
            .iter()
            .find(|(prefix, known)| known == ns && !taken(prefix, &self.used))
            .map(|(prefix, _)| prefix.clone())
            .unwrap_or_else(|| {
                (1..)
                    .map(|n| format!("ns{n}"))
                    .find(|prefix| !taken(prefix, &self.used))
                    .unwrap_or_default()
            });
        self.used.push((prefix.clone(), ns.to_owned()));
        prefix
    }

    fn name(&mut self, name: &QName) -> String {
        match name.ns.as_str() {
            "" => name.local.clone(),
            XML => format!("xml:{}", name.local),
            ns => format!("{}:{}", self.prefix(ns), name.local),
        }
    }

    fn element(&mut self, element: &Element, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        let name = self.name(&element.name);
        out.push_str(&format!("<{name}"));
        for attribute in &element.attributes {
            let attribute_name = self.name(&attribute.name);
            // `{namespace}nom` : une valeur qui est elle-même un nom qualifié.
            let value = match attribute
                .value
                .strip_prefix('{')
                .and_then(|v| v.split_once('}'))
            {
                Some((ns, local)) if !ns.starts_with('{') => self.name(&QName::new(ns, local)),
                _ => attribute.value.clone(),
            };
            out.push_str(&format!(" {attribute_name}=\"{}\"", escape(&value)));
        }
        if element.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        let text = element.elements().next().is_none();
        for child in &element.children {
            match child {
                Child::Text(value) => out.push_str(&escape(value)),
                Child::Element(child) => {
                    out.push_str(&format!("\n{indent}  "));
                    self.element(child, depth + 1, out);
                }
            }
        }
        if !text {
            out.push_str(&format!("\n{indent}"));
        }
        out.push_str(&format!("</{name}>"));
    }
}

/// Réindente un document sans changer ses balises, ses préfixes ni ses commentaires.
/// Un élément qui contient du texte garde son contenu tel quel.
pub fn format(text: &str) -> Result<String, CoreError> {
    format_with(text, "  ")
}

/// [`format`], avec l'indentation `unit`.
pub fn format_with(text: &str, unit: &str) -> Result<String, CoreError> {
    #[derive(PartialEq)]
    enum Kind {
        Open,
        Close,
        Text,
        Other,
    }
    parse(text)?;
    let mut reader = Reader::from_str(text);
    let mut pieces: Vec<(Kind, &str)> = Vec::new();
    // Éléments dont le contenu ne se touche pas : du texte, ou `xml:space`.
    let mut kept: Vec<bool> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    loop {
        let before = offset(&reader);
        let event = reader
            .read_event()
            .map_err(|e| invalid(e.to_string(), text, before))?;
        let piece = text.get(before..offset(&reader)).unwrap_or_default();
        let kind = match event {
            Event::Eof => break,
            Event::Start(tag) => {
                open.push(pieces.len());
                pieces.push((Kind::Open, piece));
                kept.push(
                    tag.attributes()
                        .flatten()
                        .any(|a| a.key.as_ref() == "xml:space" && a.value.as_ref() == "preserve"),
                );
                continue;
            }
            Event::End(_) => {
                open.pop();
                Kind::Close
            }
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {
                if !piece.trim().is_empty()
                    && let Some(parent) = open.last()
                {
                    kept[*parent] = true;
                }
                Kind::Text
            }
            _ => Kind::Other,
        };
        pieces.push((kind, piece));
        kept.push(false);
    }
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    // Profondeur de l'élément dont le contenu est recopié.
    let mut copying: Option<usize> = None;
    let mut last_open = false;
    for ((kind, piece), kept) in pieces.iter().zip(kept) {
        if *kind == Kind::Close {
            depth = depth.saturating_sub(1);
        }
        let blank = *kind == Kind::Text && piece.trim().is_empty();
        if copying.is_none() && !blank {
            if !out.is_empty() && !(*kind == Kind::Close && last_open) {
                out.push('\n');
                out.push_str(&unit.repeat(depth));
            }
            out.push_str(piece.trim());
            last_open = *kind == Kind::Open;
        } else if copying.is_some() {
            out.push_str(piece);
        }
        if *kind == Kind::Close && copying == Some(depth) {
            copying = None;
            last_open = false;
        }
        if *kind == Kind::Open {
            if kept && copying.is_none() {
                copying = Some(depth);
            }
            depth += 1;
        }
    }
    out.push('\n');
    Ok(out)
}

/// Élément ou attribut (`@nom`) d'un document, avec l'XPath qui le désigne seul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub depth: u32,
    /// Nom tel qu'il est écrit.
    pub name: String,
    pub path: String,
    /// Texte d'un élément sans enfant, ou valeur d'un attribut.
    pub text: Option<String>,
}

/// Éléments et attributs dans l'ordre du document, au plus `max`.
pub fn nodes(text: &str, max: usize) -> Result<Vec<Node>, CoreError> {
    let root = parse(text)?;
    let mut scopes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut pending = vec![&root];
    while let Some(element) = pending.pop() {
        for (prefix, ns) in element.namespaces() {
            scopes.entry(prefix).or_default().insert(ns);
        }
        pending.extend(element.elements());
    }
    // XPath 1.0 n'a pas de namespace par défaut, et un préfixe ne vaut que s'il
    // désigne partout le même.
    let step = |written: &str, attribute: bool| {
        let (prefix, local) = written.split_once(':').unwrap_or(("", written));
        let sure = match prefix {
            "" => attribute || !scopes.contains_key(""),
            _ => scopes.get(prefix).is_some_and(|all| all.len() == 1),
        };
        match sure {
            true => written.to_owned(),
            false => format!("*[local-name()='{local}']"),
        }
    };
    let written = |element: &Element| {
        text[element.start.0 + 1..element.start.1]
            .split(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let mut out = Vec::new();
    let mut pending = vec![(&root, 0u32, String::new(), String::new())];
    while let Some((element, depth, parent, rank)) = pending.pop() {
        if out.len() >= max {
            break;
        }
        let name = written(element);
        let path = format!("{parent}/{}{rank}", step(&name, false));
        let leaf = element.elements().next().is_none();
        out.push(Node {
            depth,
            name,
            path: path.clone(),
            text: leaf.then(|| element.text().trim().to_owned()),
        });
        for attribute in &element.attributes {
            let prefix = element
                .namespaces()
                .find(|(prefix, ns)| !prefix.is_empty() && *ns == attribute.name.ns);
            let local = &attribute.name.local;
            let (name, selector) = match (attribute.name.ns.as_str(), prefix) {
                ("", _) => (local.clone(), local.clone()),
                (_, Some((prefix, _))) => {
                    let name = format!("{prefix}:{local}");
                    let selector = step(&name, true);
                    (name, selector)
                }
                _ => (local.clone(), format!("*[local-name()='{local}']")),
            };
            out.push(Node {
                depth: depth + 1,
                name: format!("@{name}"),
                path: format!("{path}/@{selector}"),
                text: Some(attribute.value.clone()),
            });
        }
        let children: Vec<(&Element, String)> = element
            .elements()
            .map(|child| (child, step(&written(child), false)))
            .collect();
        let mut total: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, selector) in &children {
            *total.entry(selector).or_default() += 1;
        }
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        let ranked: Vec<_> = children
            .iter()
            .map(|(child, selector)| {
                let rank = seen.entry(selector).or_default();
                *rank += 1;
                let rank = match total.get(selector.as_str()) {
                    Some(1) => String::new(),
                    _ => format!("[{rank}]"),
                };
                (*child, depth + 1, path.clone(), rank)
            })
            .collect();
        pending.extend(ranked.into_iter().rev());
    }
    out.truncate(max);
    Ok(out)
}

/// `text` avec un autre contenu pour `element`, qui en vient. `value` est du XML
/// déjà échappé.
pub fn set_content(text: &str, element: &Element, value: &str) -> String {
    let tag = &text[element.start.0 + 1..element.start.1];
    let name = tag
        .split([' ', '\t', '\r', '\n', '>', '/'])
        .next()
        .unwrap_or_default();
    let open = tag.trim_end_matches(['/', '>']).trim_end();
    format!(
        "{}<{open}>{value}</{name}>{}",
        &text[..element.start.0],
        &text[element.end..]
    )
}

/// Conversion en JSON : attributs en `@nom`, texte en `#text`, éléments de même
/// nom en liste ; les préfixes sont retirés.
pub fn to_json(element: &Element) -> serde_json::Value {
    use serde_json::{Map, Value};
    let mut out = Map::new();
    for attribute in &element.attributes {
        out.insert(
            format!("@{}", attribute.name.local),
            Value::String(attribute.value.clone()),
        );
    }
    let mut text = String::new();
    for child in &element.children {
        match child {
            Child::Text(value) => text.push_str(value),
            Child::Element(child) => {
                let value = to_json(child);
                match out.get_mut(&child.name.local) {
                    Some(Value::Array(items)) => items.push(value),
                    Some(first) => *first = Value::Array(vec![first.take(), value]),
                    None => {
                        out.insert(child.name.local.clone(), value);
                    }
                }
            }
        }
    }
    if out.is_empty() {
        return Value::String(text);
    }
    if !text.trim().is_empty() {
        out.insert("#text".to_owned(), Value::String(text.trim().to_owned()));
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_dtd_bombs_and_excessive_depth() {
        let code = |text: &str| parse(text).unwrap_err().code;
        assert_eq!(
            code("<!DOCTYPE a [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><a>&x;</a>"),
            "xml-dtd-forbidden"
        );
        assert_eq!(
            code("<!DOCTYPE l [<!ENTITY a \"ha\"><!ENTITY b \"&a;&a;\">]><l>&b;</l>"),
            "xml-dtd-forbidden"
        );
        assert_eq!(code("<a>&b;</a>"), "xml-entity-unknown");
        assert_eq!(code(&"<a>".repeat(MAX_DEPTH + 1)), "xml-too-deep");
        for broken in ["", "<a>", "<a></b>", "<a/><b/>", "<x:a/>", "<a/>x"] {
            assert_eq!(code(broken), "xml-invalid", "{broken}");
        }
    }

    #[test]
    fn keeps_names_text_and_places() {
        let text = "<p:a xmlns:p=\"urn:p\" p:k=\"1\" z='&lt;2'>\n  <b xmlns=\"urn:d\">x&amp;<![CDATA[<y>]]></b>\n</p:a>";
        let root = parse(text).unwrap();
        assert!(root.is("urn:p", "a"));
        assert_eq!(
            (root.attr("z"), root.attr_ns("urn:p", "k")),
            (Some("<2"), Some("1"))
        );
        let b = root.child("urn:d", "b").unwrap();
        assert_eq!(b.text(), "x&<y>");
        assert_eq!(b.qname("p:t"), Some(QName::new("urn:p", "t")));
        assert_eq!(b.qname("t"), Some(QName::new("urn:d", "t")));
        assert_eq!(
            &text[b.start.0..b.end],
            "<b xmlns=\"urn:d\">x&amp;<![CDATA[<y>]]></b>"
        );
        assert_eq!(position(text, b.start.0), (2, 3));
    }

    #[test]
    fn formats_without_touching_tags_or_texts() {
        let text = "<?xml version=\"1.0\"?><!-- c --><p:a xmlns:p=\"urn:p\"  k='1'><b/><c>\n x </c><d><e></e><!-- n --></d>\n\n<m>t<i>u</i> </m></p:a>";
        let want = "<?xml version=\"1.0\"?>\n<!-- c -->\n<p:a xmlns:p=\"urn:p\"  k='1'>\n  <b/>\n  <c>\n x </c>\n  <d>\n    <e></e>\n    <!-- n -->\n  </d>\n  <m>t<i>u</i> </m>\n</p:a>\n";
        assert_eq!(format(text).unwrap(), want);
        assert_eq!(format(want).unwrap(), want);
        assert_eq!(format("<a>{{v}}</a>").unwrap(), "<a>{{v}}</a>\n");
        assert_eq!(format("<a>").unwrap_err().code, "xml-invalid");
    }

    #[test]
    fn every_node_path_designates_its_node() {
        let text = "<s:E xmlns:s=\"urn:s\"><r xmlns=\"urn:d\"><i k=\"1\">a</i><i k=\"2\" s:z=\"q\">b</i><s:i>c</s:i></r><x:n xmlns:x=\"urn:1\">d</x:n><x:n xmlns:x=\"urn:2\">e</x:n></s:E>";
        let nodes = nodes(text, 100).unwrap();
        for node in &nodes {
            let Some(want) = &node.text else { continue };
            let found = crate::xpath::evaluate(&node.path, text, &[]).unwrap();
            assert_eq!(found, Some(want.as_str().into()), "{}", node.path);
        }
        let names: Vec<_> = nodes.iter().map(|n| (n.depth, n.name.as_str())).collect();
        assert_eq!(names[..4], [(0, "s:E"), (1, "r"), (2, "i"), (3, "@k")]);
        assert_eq!(nodes.len(), 10);
        assert_eq!(super::nodes(text, 3).unwrap().len(), 3);
    }

    #[test]
    fn converts_to_json() {
        let root = parse("<r k=\"1\"><i>a</i><i>b</i><n/></r>").unwrap();
        assert_eq!(
            to_json(&root),
            serde_json::json!({ "@k": "1", "i": ["a", "b"], "n": "" })
        );
    }
}
