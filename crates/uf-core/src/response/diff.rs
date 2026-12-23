//! Comparaison sémantique de deux réponses (plan 39).
//!
//! - JSON : l'ordre des clés est ignoré ; les tableaux se comparent par index
//!   (ou par leur clé `id` avec [`DiffOptions::by_id`]).
//! - XML : l'ordre des attributs, la mise en forme et les préfixes de namespace
//!   sont ignorés ; une DTD est refusée et aucune entité externe n'est développée.
//! - Sinon : diff texte ligne à ligne.
//!
//! Le résultat réutilise les [`Change`] du plan 36 : leur `path` (et `field`, qui
//! porte ici le chemin complet) s'affiche avec le rendu traduit `diff-*`.
//! Les chemins ignorés sont des JSONPath, comme pour les snapshots (plan 27).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::BufRead;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json_path::JsonPath;
use uf_model::CoreError;
pub use uf_store::semantic::Change;
use uf_store::semantic::ChangeKind;

/// Format retenu pour la comparaison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum DiffFormat {
    Json,
    Xml,
    Text,
}

/// Bilan d'une comparaison (les différences arrivent par le canal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiffSummary {
    pub format: DiffFormat,
    pub changes: u32,
}

/// Ce qu'on compare : une réponse encore en mémoire, une entrée d'historique,
/// ou un texte brut (snapshot, réponse collée…).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ResponseRef {
    /// Réponse d'un envoi encore dans le `BodyStore` (identifiant d'exécution).
    Live { exec_id: u32 },
    /// Entrée de l'historique local de la collection.
    History { id: f64 },
    /// Texte brut, sans passer par le disque.
    Text { body: String },
}

/// Réglages d'une comparaison.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiffOptions {
    /// Chemins JSONPath ignorés (`$.timestamp`, `$..id`…).
    pub ignores: Vec<String>,
    /// Comparer les tableaux d'objets par leur champ `id` au lieu de leur position.
    pub by_id: bool,
}

fn error(code: &'static str) -> CoreError {
    CoreError::new(code)
}

fn xml_error(message: impl std::fmt::Display) -> CoreError {
    error("response-diff-xml").arg("message", message.to_string())
}

/// Compare deux réponses et rend le format retenu avec toutes les différences.
pub fn compare(
    a: &[u8],
    b: &[u8],
    options: &DiffOptions,
) -> Result<(DiffSummary, Vec<Change>), CoreError> {
    let mut changes = Vec::new();
    let format = stream(a, b, options, |change| changes.push(change))?;
    Ok((
        DiffSummary {
            format,
            changes: changes.len() as u32,
        },
        changes,
    ))
}

/// Comme [`compare`], mais chaque différence part vers `emit` dès qu'elle est trouvée.
pub fn stream(
    a: &[u8],
    b: &[u8],
    options: &DiffOptions,
    mut emit: impl FnMut(Change),
) -> Result<DiffFormat, CoreError> {
    let left = String::from_utf8_lossy(a);
    let right = String::from_utf8_lossy(b);
    let left = left.trim_start_matches('\u{feff}');
    let right = right.trim_start_matches('\u{feff}');
    let json = (
        serde_json::from_str::<Value>(left),
        serde_json::from_str::<Value>(right),
    );
    if let (Ok(left_json), Ok(right_json)) = json {
        compare_json(&left_json, &right_json, options, &mut emit)?;
        return Ok(DiffFormat::Json);
    }
    match (parse_xml(left), parse_xml(right)) {
        (Ok(left_xml), Ok(right_xml)) => {
            compare_xml(&left_xml, &right_xml, &options.ignores, &mut emit);
            return Ok(DiffFormat::Xml);
        }
        // Une DTD ou une entité inconnue est un refus de sécurité : ne pas retomber
        // silencieusement sur un diff texte.
        (Err(error), _) | (_, Err(error))
            if matches!(
                error.code.as_str(),
                "response-diff-xml-dtd" | "response-diff-xml-entity"
            ) =>
        {
            return Err(error);
        }
        _ => {}
    }
    compare_text(left, right, &mut emit);
    Ok(DiffFormat::Text)
}

// ------------------------------------------------------------------ commun

fn emit_change(
    path: &str,
    before: Option<String>,
    after: Option<String>,
    emit: &mut impl FnMut(Change),
) {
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
    emit(Change {
        path: path.to_owned(),
        field: path.to_owned(),
        name: None,
        rest: String::new(),
        kind,
        before,
        after,
        patch,
        additions,
        deletions,
    });
}

// ------------------------------------------------------------------ JSON

fn json_key(path: &mut String, key: &str) {
    path.push_str("['");
    path.push_str(key);
    path.push_str("']");
}

fn json_index(path: &mut String, index: usize) {
    path.push('[');
    path.push_str(&index.to_string());
    path.push(']');
}

/// Valeur lisible d'un nœud JSON : chaîne nue pour un scalaire texte, JSON
/// compact sinon.
pub fn json_shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn json_same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            if a == b {
                return true;
            }
            matches!((a.as_f64(), b.as_f64()), (Some(a), Some(b)) if a == b)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| json_same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| json_same(value, other)))
        }
        _ => a == b,
    }
}

/// Chemins ignorés, résolus sur les deux arbres : une expression JSONPath
/// désigne des emplacements (comme pour les snapshots).
fn ignored_locations(
    a: &Value,
    b: &Value,
    ignores: &[String],
) -> Result<HashSet<String>, CoreError> {
    let mut ignored = HashSet::new();
    for expression in ignores {
        if expression.trim().is_empty() {
            continue;
        }
        let path = JsonPath::parse(expression).map_err(|problem| {
            error("response-diff-ignore")
                .arg("expression", expression.clone())
                .arg("message", problem.to_string())
        })?;
        for value in [a, b] {
            for node in path.query_located(value).all() {
                ignored.insert(node.location().to_string());
            }
        }
    }
    Ok(ignored)
}

fn compare_json(
    a: &Value,
    b: &Value,
    options: &DiffOptions,
    emit: &mut impl FnMut(Change),
) -> Result<(), CoreError> {
    let ignored = ignored_locations(a, b, &options.ignores)?;
    let mut path = String::from("$");
    walk_json(a, b, &mut path, &ignored, options.by_id, emit);
    Ok(())
}

fn walk_json(
    a: &Value,
    b: &Value,
    path: &mut String,
    ignored: &HashSet<String>,
    by_id: bool,
    emit: &mut impl FnMut(Change),
) {
    if ignored.contains(path.as_str()) || json_same(a, b) {
        return;
    }
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            for key in keys {
                let end = path.len();
                json_key(path, key);
                match (a.get(key), b.get(key)) {
                    (Some(a), Some(b)) => walk_json(a, b, path, ignored, by_id, emit),
                    (Some(a), None) => {
                        emit_change(path, Some(json_shown(a)), None, emit);
                    }
                    (None, Some(b)) => {
                        emit_change(path, None, Some(json_shown(b)), emit);
                    }
                    (None, None) => {}
                }
                path.truncate(end);
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if by_id && walk_json_by_id(a, b, path, ignored, emit) {
                return;
            }
            let common = a.len().min(b.len());
            for index in 0..common {
                let end = path.len();
                json_index(path, index);
                walk_json(&a[index], &b[index], path, ignored, by_id, emit);
                path.truncate(end);
            }
            for (index, value) in a.iter().enumerate().skip(common) {
                let end = path.len();
                json_index(path, index);
                emit_change(path, Some(json_shown(value)), None, emit);
                path.truncate(end);
            }
            for (index, value) in b.iter().enumerate().skip(common) {
                let end = path.len();
                json_index(path, index);
                emit_change(path, None, Some(json_shown(value)), emit);
                path.truncate(end);
            }
        }
        _ => emit_change(path, Some(json_shown(a)), Some(json_shown(b)), emit),
    }
}

/// Tableau comparé par `id` : rend faux si les deux tableaux n'ont pas tous deux
/// des objets à identifiants uniques (on retombe alors sur l'index).
fn walk_json_by_id(
    a: &[Value],
    b: &[Value],
    path: &mut String,
    ignored: &HashSet<String>,
    emit: &mut impl FnMut(Change),
) -> bool {
    let ids = |items: &[Value]| -> Option<Vec<String>> {
        let mut seen = HashSet::new();
        let mut ids = Vec::with_capacity(items.len());
        for item in items {
            let Value::Object(map) = item else {
                return None;
            };
            let key = match map.get("id")? {
                Value::String(text) => format!("s:{text}"),
                Value::Number(number) => format!("n:{number}"),
                Value::Bool(flag) => format!("b:{flag}"),
                _ => return None,
            };
            if !seen.insert(key.clone()) {
                return None;
            }
            ids.push(key);
        }
        Some(ids)
    };
    let (Some(ids_a), Some(ids_b)) = (ids(a), ids(b)) else {
        return false;
    };
    // Les éléments présents des deux côtés sont comparés à leur position dans `b`,
    // ceux qui ont disparu à leur ancienne position : mêmes chemins que par index.
    for (index, id) in ids_b.iter().enumerate() {
        let end = path.len();
        json_index(path, index);
        match ids_a.iter().position(|other| other == id) {
            Some(at) => walk_json(&a[at], &b[index], path, ignored, true, emit),
            None => emit_change(path, None, Some(json_shown(&b[index])), emit),
        }
        path.truncate(end);
    }
    for (index, id) in ids_a.iter().enumerate() {
        if ids_b.contains(id) {
            continue;
        }
        let end = path.len();
        json_index(path, index);
        emit_change(path, Some(json_shown(&a[index])), None, emit);
        path.truncate(end);
    }
    true
}

// ------------------------------------------------------------------ texte

fn compare_text(a: &str, b: &str, emit: &mut impl FnMut(Change)) {
    if a == b {
        return;
    }
    let (before, after) = match (a.is_empty(), b.is_empty()) {
        (true, false) => (None, Some(b.to_owned())),
        (false, true) => (Some(a.to_owned()), None),
        _ => (Some(a.to_owned()), Some(b.to_owned())),
    };
    emit_change("body", before, after, emit);
}

// ------------------------------------------------------------------ XML

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    namespace: String,
    local: String,
}

#[derive(Debug, Clone)]
struct XmlElement {
    name: Name,
    attrs: BTreeMap<Name, String>,
    children: Vec<XmlElement>,
    text: String,
}

fn resolve_namespace(result: ResolveResult<'_>) -> Result<String, CoreError> {
    match result {
        ResolveResult::Unbound => Ok(String::new()),
        ResolveResult::Bound(namespace) => Ok(namespace.into_inner().to_owned()),
        ResolveResult::Unknown(prefix) => Err(xml_error(format!(
            "préfixe de namespace inconnu : {prefix}"
        ))),
    }
}

fn start_element<R: BufRead>(
    reader: &NsReader<R>,
    start: &BytesStart<'_>,
) -> Result<XmlElement, CoreError> {
    let (result, local) = reader.resolver().resolve_element(start.name());
    let name = Name {
        namespace: resolve_namespace(result)?,
        local: local.as_ref().to_owned(),
    };
    let mut attrs = BTreeMap::new();
    for attr in start.attributes() {
        let attr = attr.map_err(xml_error)?;
        let raw: &str = attr.key.as_ref();
        if raw == "xmlns" || raw.starts_with("xmlns:") {
            continue;
        }
        let (result, local) = reader.resolver().resolve_attribute(attr.key);
        let namespace = resolve_namespace(result)?;
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(xml_error)?
            .into_owned();
        attrs.insert(
            Name {
                namespace,
                local: local.as_ref().to_owned(),
            },
            value,
        );
    }
    Ok(XmlElement {
        name,
        attrs,
        children: Vec::new(),
        text: String::new(),
    })
}

fn parse_xml(input: &str) -> Result<XmlElement, CoreError> {
    let mut reader = NsReader::from_str(input);
    let mut buffer = Vec::new();
    let mut stack: Vec<XmlElement> = Vec::new();
    let mut root: Option<XmlElement> = None;
    let mut seen_root = false;
    loop {
        let event = reader.read_event_into(&mut buffer).map_err(xml_error)?;
        match event {
            Event::Start(start) => {
                let element = start_element(&reader, &start)?;
                stack.push(element);
            }
            Event::Empty(start) => {
                let element = start_element(&reader, &start)?;
                attach(&mut stack, &mut root, &mut seen_root, element)?;
            }
            Event::End(_) => {
                let element = stack
                    .pop()
                    .ok_or_else(|| xml_error("balise de fermeture sans ouverture"))?;
                attach(&mut stack, &mut root, &mut seen_root, element)?;
            }
            Event::Text(text) => {
                let text = text.xml10_content();
                if let Some(parent) = stack.last_mut() {
                    parent.text.push_str(&text);
                } else if !text.trim().is_empty() {
                    return Err(xml_error("texte hors de l'élément racine"));
                }
            }
            Event::CData(text) => {
                if let Some(parent) = stack.last_mut() {
                    parent.text.push_str(&text.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                let name = reference.as_ref().to_owned();
                let resolved = if reference.is_char_ref() {
                    reference
                        .resolve_char_ref()
                        .map_err(xml_error)?
                        .map(|character| character.to_string())
                } else {
                    match name.as_str() {
                        "lt" => Some("<".to_owned()),
                        "gt" => Some(">".to_owned()),
                        "amp" => Some("&".to_owned()),
                        "apos" => Some("'".to_owned()),
                        "quot" => Some("\"".to_owned()),
                        _ => None,
                    }
                };
                let resolved = resolved
                    .ok_or_else(|| error("response-diff-xml-entity").arg("name", name.clone()))?;
                let Some(parent) = stack.last_mut() else {
                    return Err(xml_error("entité hors de l'élément racine"));
                };
                parent.text.push_str(&resolved);
            }
            Event::DocType(_) => {
                return Err(error("response-diff-xml-dtd"));
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
            Event::Eof => break,
        }
        buffer.clear();
    }
    if !stack.is_empty() {
        return Err(xml_error("élément non fermé"));
    }
    root.ok_or_else(|| xml_error("aucun élément racine"))
}

fn attach(
    stack: &mut [XmlElement],
    root: &mut Option<XmlElement>,
    seen_root: &mut bool,
    element: XmlElement,
) -> Result<(), CoreError> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(element);
    } else if *seen_root {
        return Err(xml_error("plusieurs éléments racine"));
    } else {
        *seen_root = true;
        *root = Some(element);
    }
    Ok(())
}

// ---- chemins XML et ignorés

#[derive(Debug, Clone, PartialEq, Eq)]
enum XmlSegment {
    Element { local: String, index: Option<usize> },
    Attribute(String),
    Any,
}

fn split_xml_path(path: &str) -> Vec<XmlSegment> {
    path.split('/')
        .filter(|part| !part.is_empty())
        .map(|part| {
            if let Some(attribute) = part.strip_prefix('@') {
                if attribute == "*" {
                    XmlSegment::Attribute("*".to_owned())
                } else {
                    XmlSegment::Attribute(attribute.to_owned())
                }
            } else if part == "*" {
                XmlSegment::Any
            } else if let Some(open) = part.find('[') {
                let local = part[..open].to_owned();
                let index = part[open + 1..]
                    .strip_suffix(']')
                    .and_then(|value| value.parse().ok());
                XmlSegment::Element { local, index }
            } else {
                XmlSegment::Element {
                    local: part.to_owned(),
                    index: None,
                }
            }
        })
        .collect()
}

fn xml_segment_matches(pattern: &XmlSegment, segment: &XmlSegment) -> bool {
    match (pattern, segment) {
        (XmlSegment::Any, _) => true,
        (XmlSegment::Attribute(pattern), XmlSegment::Attribute(segment)) => {
            pattern == "*" || pattern == segment
        }
        (
            XmlSegment::Element {
                local: pattern,
                index,
            },
            XmlSegment::Element {
                local: segment,
                index: actual,
            },
        ) => pattern == "*" || (pattern == segment && index.is_none_or(|i| Some(i) == *actual)),
        _ => false,
    }
}

/// Chemins ignorés d'un arbre XML : `/root/item[1]/@id` exact (avec `*` et
/// index facultatif), `//name` pour un suffixe, `$..name` pour un descendant.
fn xml_ignored(path: &str, ignores: &[String]) -> bool {
    let segments = split_xml_path(path);
    ignores.iter().any(|expression| {
        let expression = expression.trim();
        if expression.is_empty() {
            return false;
        }
        if let Some(name) = expression.strip_prefix("$..") {
            return segments.iter().any(|segment| match segment {
                XmlSegment::Element { local, .. } => local == name,
                XmlSegment::Attribute(local) => local == name,
                XmlSegment::Any => false,
            });
        }
        if let Some(rest) = expression.strip_prefix("//") {
            let pattern = split_xml_path(rest);
            return !pattern.is_empty()
                && segments.len() >= pattern.len()
                && (0..=segments.len() - pattern.len()).any(|start| {
                    pattern
                        .iter()
                        .zip(&segments[start..])
                        .all(|(pattern, segment)| xml_segment_matches(pattern, segment))
                });
        }
        let pattern = split_xml_path(expression);
        !pattern.is_empty()
            && pattern.len() == segments.len()
            && pattern
                .iter()
                .zip(&segments)
                .all(|(pattern, segment)| xml_segment_matches(pattern, segment))
    })
}

fn child_path(parent: &XmlElement, index: usize, parent_path: &str) -> String {
    let child = &parent.children[index];
    let local = &child.name.local;
    let mut ordinal = 0;
    for other in &parent.children[..=index] {
        if other.name.local == *local {
            ordinal += 1;
        }
    }
    format!("{parent_path}/{local}[{ordinal}]")
}

fn escape_attr(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\"', "&quot;")
}

fn write_xml(element: &XmlElement, out: &mut String) {
    out.push('<');
    out.push_str(&element.name.local);
    for (name, value) in &element.attrs {
        out.push(' ');
        out.push_str(&name.local);
        out.push_str("=\"");
        out.push_str(&escape_attr(value));
        out.push('\"');
    }
    let text = element.text.trim();
    if element.children.is_empty() && text.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    out.push_str(text);
    for child in &element.children {
        write_xml(child, out);
    }
    out.push_str("</");
    out.push_str(&element.name.local);
    out.push('>');
}

fn shown_xml(element: &XmlElement) -> String {
    let mut out = String::new();
    write_xml(element, &mut out);
    out
}

fn compare_xml(
    left: &XmlElement,
    right: &XmlElement,
    ignores: &[String],
    emit: &mut impl FnMut(Change),
) {
    let path = format!("/{}", right.name.local);
    walk_xml(left, right, &path, ignores, emit);
}

fn walk_xml(
    a: &XmlElement,
    b: &XmlElement,
    path: &str,
    ignores: &[String],
    emit: &mut impl FnMut(Change),
) {
    if xml_ignored(path, ignores) {
        return;
    }
    if a.name != b.name {
        emit_change(
            path,
            Some(a.name.local.clone()),
            Some(b.name.local.clone()),
            emit,
        );
        return;
    }
    let attributes: BTreeSet<&Name> = a.attrs.keys().chain(b.attrs.keys()).collect();
    for name in attributes {
        let attribute_path = format!("{path}/@{}", name.local);
        if xml_ignored(&attribute_path, ignores) {
            continue;
        }
        match (a.attrs.get(name), b.attrs.get(name)) {
            (Some(left), Some(right)) if left == right => {}
            (Some(left), Some(right)) => emit_change(
                &attribute_path,
                Some(left.clone()),
                Some(right.clone()),
                emit,
            ),
            (Some(left), None) => {
                emit_change(&attribute_path, Some(left.clone()), None, emit);
            }
            (None, Some(right)) => {
                emit_change(&attribute_path, None, Some(right.clone()), emit);
            }
            (None, None) => {}
        }
    }
    let left_text = a.text.trim();
    let right_text = b.text.trim();
    if left_text != right_text {
        emit_change(
            path,
            Some(left_text.to_owned()),
            Some(right_text.to_owned()),
            emit,
        );
    }
    let common = a.children.len().min(b.children.len());
    for index in 0..common {
        let path = child_path(b, index, path);
        walk_xml(&a.children[index], &b.children[index], &path, ignores, emit);
    }
    for index in common..a.children.len() {
        let path = child_path(a, index, path);
        emit_change(&path, Some(shown_xml(&a.children[index])), None, emit);
    }
    for index in common..b.children.len() {
        let path = child_path(b, index, path);
        emit_change(&path, None, Some(shown_xml(&b.children[index])), emit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(a: &str, b: &str, ignores: &[&str], by_id: bool) -> Vec<Change> {
        let options = DiffOptions {
            ignores: ignores.iter().map(|value| (*value).to_owned()).collect(),
            by_id,
        };
        compare(a.as_bytes(), b.as_bytes(), &options).unwrap().1
    }

    fn xml(a: &str, b: &str, ignores: &[&str]) -> Vec<Change> {
        json(a, b, ignores, false)
    }

    fn paths(changes: &[Change]) -> Vec<&str> {
        changes.iter().map(|change| change.path.as_str()).collect()
    }

    #[test]
    fn json_key_order_is_not_a_change() {
        let a = r#"{"a":1,"b":[true,null],"c":{"x":"y","z":2}}"#;
        let b = r#"{"c":{"z":2,"x":"y"},"b":[true,null],"a":1}"#;
        assert!(json(a, b, &[], false).is_empty());
    }

    #[test]
    fn json_reports_the_changed_field() {
        let changes = json(
            r#"{"a":1,"b":"ancien"}"#,
            r#"{"a":2,"b":"nouveau"}"#,
            &[],
            false,
        );
        assert_eq!(paths(&changes), ["$['a']", "$['b']"]);
        assert_eq!(changes[0].kind, ChangeKind::Modified);
        assert_eq!(changes[1].before.as_deref(), Some("ancien"));
        assert_eq!(changes[1].after.as_deref(), Some("nouveau"));
        assert_eq!(changes[1].field, "$['b']");
    }

    #[test]
    fn ignored_paths_are_respected() {
        let a = r#"{"timestamp":1,"items":[{"id":"a","name":"x"}],"top":{"id":"1"}}"#;
        let b = r#"{"timestamp":2,"items":[{"id":"z","name":"y"}],"top":{"id":"2"}}"#;
        let changes = json(a, b, &["$.timestamp", "$..id"], false);
        assert_eq!(paths(&changes), ["$['items'][0]['name']"]);
    }

    #[test]
    fn an_object_subtree_can_be_ignored_as_a_whole() {
        let a = r#"{"meta":{"id":1,"time":2},"ok":true}"#;
        let b = r#"{"meta":{"id":9,"time":8},"ok":true}"#;
        assert!(json(a, b, &["$.meta"], false).is_empty());
    }

    #[test]
    fn invalid_ignore_expression_is_an_error() {
        let error = compare(
            b"{}",
            b"{}",
            &DiffOptions {
                ignores: vec!["$[".into()],
                by_id: false,
            },
        )
        .unwrap_err();
        assert_eq!(error.code, "response-diff-ignore");
    }

    #[test]
    fn arrays_are_compared_by_index_by_default() {
        let changes = json(
            r#"{"items":[{"id":1},{"id":2,"v":1}]}"#,
            r#"{"items":[{"id":2,"v":2}]}"#,
            &[],
            false,
        );
        assert!(
            paths(&changes)
                .iter()
                .any(|path| path.starts_with("$['items'][0]"))
        );
        assert!(
            paths(&changes)
                .iter()
                .any(|path| path.starts_with("$['items'][1]"))
        );
    }

    #[test]
    fn arrays_can_be_matched_by_id() {
        let a = r#"{"items":[{"id":"a","v":1},{"id":"b","v":2}]}"#;
        let b = r#"{"items":[{"id":"b","v":2},{"id":"a","v":9}]}"#;
        let changes = json(a, b, &[], true);
        // Le chemin suit la position dans la version d'après.
        assert_eq!(paths(&changes), ["$['items'][1]['v']"]);
        assert_eq!(changes[0].before.as_deref(), Some("1"));
        assert_eq!(changes[0].after.as_deref(), Some("9"));
        // Réordonner par id n'est pas un changement.
        assert!(
            json(
                r#"{"items":[{"id":"a"},{"id":"b"}]}"#,
                r#"{"items":[{"id":"b"},{"id":"a"}]}"#,
                &[],
                true
            )
            .is_empty()
        );
    }

    #[test]
    fn id_matching_falls_back_to_index_without_unique_ids() {
        let changes = json(
            r#"{"items":[{"id":"a"},{"id":"a"}]}"#,
            r#"{"items":[{"id":"b"},{"id":"a"}]}"#,
            &[],
            true,
        );
        assert!(!changes.is_empty());
    }

    #[test]
    fn xml_ignores_attribute_order_formatting_and_prefixes() {
        let a = r#"<x:root xmlns:x="urn:test" b="2" a="1"><x:item>vu</x:item></x:root>"#;
        let b = "<root xmlns=\"urn:test\" a=\"1\" b=\"2\">\n  <item>vu</item>\n</root>";
        let options = DiffOptions::default();
        let (summary, changes) = compare(a.as_bytes(), b.as_bytes(), &options).unwrap();
        assert_eq!(summary.format, DiffFormat::Xml);
        assert!(changes.is_empty(), "{changes:?}");
    }

    #[test]
    fn xml_reports_attributes_text_and_children() {
        let a = r#"<root a="1"><item>x</item></root>"#;
        let b = r#"<root a="2"><item>y</item><autre/></root>"#;
        let changes = xml(a, b, &[]);
        assert_eq!(
            paths(&changes),
            ["/root/@a", "/root/item[1]", "/root/autre[1]"]
        );
        assert_eq!(changes[2].kind, ChangeKind::Added);
    }

    #[test]
    fn xml_ignores_paths_and_descendant_names() {
        let a = r#"<root><item id="1">x</item><item id="2">y</item></root>"#;
        let b = r#"<root><item id="9">x</item><item id="8">y</item></root>"#;
        assert!(xml(a, b, &["//@id"]).is_empty());
        assert!(xml(a, b, &["$..id"]).is_empty());
        // L'index XPath porte sur les frères du même nom, à partir de 1.
        assert!(xml(a, b, &["/root/item[1]/@id", "/root/item[2]/@id"]).is_empty());
        assert!(!xml(a, b, &["/root/item[1]/@id"]).is_empty());
    }

    #[test]
    fn xml_rejects_dtd_and_unknown_entities() {
        let with_dtd = "<!DOCTYPE r [<!ENTITY x 'y'>]><r/>";
        let error = compare(with_dtd.as_bytes(), b"<r/>", &DiffOptions::default()).unwrap_err();
        assert_eq!(error.code, "response-diff-xml-dtd");
        let with_entity = "<r>&inconnue;</r>";
        let error = compare(with_entity.as_bytes(), b"<r/>", &DiffOptions::default()).unwrap_err();
        assert_eq!(error.code, "response-diff-xml-entity");
    }

    #[test]
    fn predefined_entities_and_cdata_are_read() {
        let options = DiffOptions::default();
        let (_, changes) = compare(
            b"<r>&lt;x&gt;&#65;</r>",
            b"<r><![CDATA[<x>A]]></r>",
            &options,
        )
        .unwrap();
        assert!(changes.is_empty(), "{changes:?}");
    }

    #[test]
    fn non_json_non_xml_falls_back_to_text() {
        let (summary, changes) = compare(
            b"ligne a\nligne b",
            b"ligne a\nligne c",
            &DiffOptions::default(),
        )
        .unwrap();
        assert_eq!(summary.format, DiffFormat::Text);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].path, "body");
        assert!(changes[0].patch.as_deref().unwrap().contains("-ligne b"));
    }
}
