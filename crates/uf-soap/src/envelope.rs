//! Enveloppes : génération depuis une opération, validation, Fault, headers.

use uf_model::CoreError;

use crate::sample::{Sampler, attribute};
use crate::validate::Validator;
use crate::wsdl::{Content, Operation, Part, Version, Wsdl};
use crate::xml::{self, Child, Element, QName};
use crate::xsd::{ElementDecl, SOAP_ENC, TypeRef, XSI};
use crate::{Issue, Problem};

pub const ENV11: &str = "http://schemas.xmlsoap.org/soap/envelope/";
pub const ENV12: &str = "http://www.w3.org/2003/05/soap-envelope";

fn namespace(version: Version) -> &'static str {
    match version {
        Version::V11 => ENV11,
        Version::V12 => ENV12,
    }
}

/// Enveloppe d'exemple d'une opération ; `optional` : avec les facultatifs.
pub fn generate(wsdl: &Wsdl, version: Version, operation: &Operation, optional: bool) -> String {
    message(
        wsdl,
        version,
        operation,
        &operation.headers,
        &operation.input,
        optional,
        "",
    )
}

/// Réponse d'exemple d'une opération.
pub fn generate_response(wsdl: &Wsdl, version: Version, operation: &Operation) -> String {
    message(
        wsdl,
        version,
        operation,
        &[],
        &operation.output,
        true,
        "Response",
    )
}

fn message(
    wsdl: &Wsdl,
    version: Version,
    operation: &Operation,
    headers: &[Part],
    parts: &[Part],
    optional: bool,
    suffix: &str,
) -> String {
    let ns = namespace(version);
    let root = tree(ns, wsdl, operation, headers, parts, optional, suffix);
    write(ns, wsdl, &root)
}

/// Enveloppe d'une opération avec les valeurs de `values` : le contenu de l'élément de
/// l'opération, sous la forme de [`xml::to_json`]. Un élément absent de `values` n'est
/// pas écrit, un élément inconnu du schéma l'est : la validation dira ce qu'il en est.
pub fn fill(
    wsdl: &Wsdl,
    version: Version,
    operation: &Operation,
    values: &serde_json::Value,
) -> String {
    let ns = namespace(version);
    let mut root = tree(ns, wsdl, operation, &[], &operation.input, true, "");
    if let Some(Child::Element(body)) = root.children.last_mut() {
        // RPC : l'élément de l'opération. Document : celui de sa seule partie.
        match body.children.as_mut_slice() {
            [Child::Element(content)] => fill_element(content, values),
            _ => fill_element(body, values),
        }
    }
    write(ns, wsdl, &root)
}

fn fill_element(element: &mut Element, value: &serde_json::Value) {
    use serde_json::Value;
    let text = |value: &Value| match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    // `xsi:type` et l'encodage viennent du schéma, pas les attributs d'exemple.
    element.attributes.retain(|a| !a.name.ns.is_empty());
    let samples = std::mem::take(&mut element.children);
    let Value::Object(map) = value else {
        if value.is_null() {
            attribute(element, QName::new(XSI, "nil"), "true".to_owned());
        } else {
            element.children.push(Child::Text(text(value)));
        }
        return;
    };
    let mut samples: Vec<Element> = samples
        .into_iter()
        .filter_map(|child| match child {
            Child::Element(child) => Some(child),
            Child::Text(_) => None,
        })
        .collect();
    let ns = samples
        .first()
        .map_or_else(|| element.name.ns.clone(), |first| first.name.ns.clone());
    for name in map.keys().filter(|name| !name.starts_with(['@', '#'])) {
        if !samples.iter().any(|sample| sample.name.local == *name) {
            samples.push(Element::new(QName::new(ns.as_str(), name.as_str())));
        }
    }
    for (name, value) in map {
        match name.strip_prefix('@') {
            Some(name) => attribute(element, QName::new("", name), text(value)),
            None if name == "#text" => element.children.push(Child::Text(text(value))),
            None => {}
        }
    }
    let mut written = std::collections::BTreeSet::new();
    for sample in samples {
        let Some(value) = map.get(&sample.name.local) else {
            continue;
        };
        if !written.insert(sample.name.local.clone()) {
            continue;
        }
        let several = value
            .as_array()
            .map_or(std::slice::from_ref(value), Vec::as_slice);
        for value in several {
            let mut child = sample.clone();
            fill_element(&mut child, value);
            element.children.push(Child::Element(child));
        }
    }
}

fn tree(
    ns: &str,
    wsdl: &Wsdl,
    operation: &Operation,
    headers: &[Part],
    parts: &[Part],
    optional: bool,
    suffix: &str,
) -> Element {
    let mut root = Element::new(QName::new(ns, "Envelope"));
    let mut header = Element::new(QName::new(ns, "Header"));
    header.children = headers
        .iter()
        .map(|part| Child::Element(self::part(wsdl, operation, part, optional)))
        .collect();
    let mut body = Element::new(QName::new(ns, "Body"));
    let content = parts
        .iter()
        .map(|part| Child::Element(self::part(wsdl, operation, part, optional)));
    if operation.rpc {
        let name = format!("{}{suffix}", operation.name);
        let mut wrapper = Element::new(QName::new(operation.namespace.as_str(), name));
        if operation.encoded {
            attribute(
                &mut wrapper,
                QName::new(ns, "encodingStyle"),
                SOAP_ENC.to_owned(),
            );
        }
        wrapper.children = content.collect();
        body.children.push(Child::Element(wrapper));
    } else {
        body.children = content.collect();
    }
    root.children = vec![Child::Element(header), Child::Element(body)];
    root
}

fn write(ns: &str, wsdl: &Wsdl, root: &Element) -> String {
    let mut prefixes = vec![
        ("soapenv".to_owned(), ns.to_owned()),
        ("xsi".to_owned(), XSI.to_owned()),
        ("xsd".to_owned(), crate::xsd::XSD.to_owned()),
        ("soapenc".to_owned(), SOAP_ENC.to_owned()),
    ];
    prefixes.extend(
        wsdl.prefixes
            .iter()
            .filter(|(p, _)| !prefixes.iter().any(|(known, _)| known == p))
            .cloned()
            .collect::<Vec<_>>(),
    );
    xml::write(root, &prefixes)
}

fn part(wsdl: &Wsdl, operation: &Operation, part: &Part, optional: bool) -> Element {
    let mut sampler = Sampler::new(&wsdl.schemas, optional);
    match &part.content {
        Content::Element(name) => match wsdl.schemas.elements.get(name).cloned() {
            Some(decl) => sampler.element(&decl),
            None => Element::new(name.clone()),
        },
        Content::Type(name) => {
            let mut out = Element::new(QName::new("", part.name.as_str()));
            if operation.encoded {
                attribute(&mut out, QName::new(XSI, "type"), name.to_string());
            }
            sampler.typed(&mut out, &TypeRef::Named(name.clone()), false);
            out
        }
    }
}

/// Écarts d'une enveloppe avec son opération. `Err` : le XML ne se lit pas.
pub fn validate(
    wsdl: &Wsdl,
    version: Version,
    operation: &Operation,
    text: &str,
) -> Result<Vec<Issue>, CoreError> {
    let wrapper = operation.rpc.then_some((operation, ""));
    let root = xml::parse(text)?;
    Ok(check(wsdl, version, &root, &operation.input, wrapper))
}

/// Écarts d'une réponse avec son opération. Une Fault n'en a pas.
pub fn validate_response(
    wsdl: &Wsdl,
    version: Version,
    operation: &Operation,
    text: &str,
) -> Result<Vec<Issue>, CoreError> {
    let root = xml::parse(text)?;
    if body(&root).is_some_and(|b| b.elements().any(|e| e.name.local == "Fault")) {
        return Ok(Vec::new());
    }
    let wrapper = operation.rpc.then_some((operation, "Response"));
    Ok(check(wsdl, version, &root, &operation.output, wrapper))
}

/// `rpc` : opération et suffixe de l'élément qui enveloppe les parties.
fn check(
    wsdl: &Wsdl,
    version: Version,
    root: &Element,
    parts: &[Part],
    rpc: Option<(&Operation, &str)>,
) -> Vec<Issue> {
    let ns = namespace(version);
    let mut validator = Validator::new(&wsdl.schemas);
    if !root.is(ns, "Envelope") {
        validator.report(root, Problem::new("soap-not-envelope"));
        return validator.issues;
    }
    for header in root
        .child(ns, "Header")
        .into_iter()
        .flat_map(Element::elements)
    {
        if wsdl.schemas.elements.contains_key(&header.name) {
            validator.global(header);
        }
    }
    let Some(body) = root.child(ns, "Body") else {
        validator.report(root, Problem::new("soap-body-missing"));
        return validator.issues;
    };
    let children: Vec<&Element> = if let Some((operation, suffix)) = rpc {
        let expected = format!("{}{suffix}", operation.name);
        let wrapper = body
            .elements()
            .find(|e| e.is(&operation.namespace, &expected));
        let Some(wrapper) = wrapper else {
            validator.report(
                body,
                Problem::new("soap-element-missing").arg("expected", expected),
            );
            return validator.issues;
        };
        wrapper.elements().collect()
    } else {
        body.elements().collect()
    };
    let name = |part: &Part| match &part.content {
        Content::Element(name) => name.clone(),
        Content::Type(_) => QName::new("", part.name.as_str()),
    };
    for part in parts {
        let wanted = name(part);
        let Some(found) = children.iter().find(|e| e.name == wanted) else {
            validator.report(
                body,
                Problem::new("soap-element-missing").arg("expected", &*wanted.local),
            );
            continue;
        };
        match &part.content {
            Content::Element(_) => validator.global(found),
            Content::Type(ty) => {
                let decl = ElementDecl {
                    name: wanted,
                    ty: TypeRef::Named(ty.clone()),
                    nillable: true,
                    is_abstract: false,
                    value: None,
                    substitutes: None,
                    doc: None,
                };
                validator.element(found, &decl);
            }
        }
    }
    for child in children {
        if !parts.iter().any(|part| name(part) == child.name) {
            validator.report(child, Problem::new("soap-element-unexpected"));
        }
    }
    validator.issues
}

/// Fault d'une réponse, versions 1.1 et 1.2 ramenées à la même forme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub code: String,
    pub subcode: Option<String>,
    pub reason: String,
    pub actor: Option<String>,
    /// XML du détail, tel que reçu.
    pub detail: Option<String>,
}

fn body(root: &Element) -> Option<&Element> {
    (root.name.local == "Envelope" && matches!(root.name.ns.as_str(), ENV11 | ENV12))
        .then(|| root.child(&root.name.ns, "Body"))
        .flatten()
}

/// Lit la Fault de `text` ; `None` si ce n'est pas une enveloppe en erreur.
pub fn fault(text: &str) -> Option<Fault> {
    // Presque aucune réponse n'en contient : ne pas la lire pour rien.
    if !text.contains("Fault") {
        return None;
    }
    let root = xml::parse(text).ok()?;
    let fault = body(&root)?.elements().find(|e| e.name.local == "Fault")?;
    let find =
        |parent: &Element, name: &str| parent.elements().find(|e| e.name.local == name).cloned();
    let words = |element: Option<Element>| element.map(|e| e.text().trim().to_owned());
    let detail = |element: Option<Element>| {
        element.and_then(|e| {
            let inner = text.get(e.start.1..e.end)?;
            let inner = inner
                .rsplit_once("</")
                .map_or(inner, |(inner, _)| inner)
                .trim();
            (!inner.is_empty()).then(|| inner.to_owned())
        })
    };
    Some(if root.name.ns == ENV11 {
        Fault {
            code: words(find(fault, "faultcode")).unwrap_or_default(),
            subcode: None,
            reason: words(find(fault, "faultstring")).unwrap_or_default(),
            actor: words(find(fault, "faultactor")),
            detail: detail(find(fault, "detail")),
        }
    } else {
        let code = find(fault, "Code");
        Fault {
            code: words(code.as_ref().and_then(|c| find(c, "Value"))).unwrap_or_default(),
            subcode: words(
                code.as_ref()
                    .and_then(|c| find(c, "Subcode"))
                    .and_then(|c| find(&c, "Value")),
            ),
            reason: words(find(fault, "Reason").and_then(|r| find(&r, "Text"))).unwrap_or_default(),
            actor: words(find(fault, "Role")),
            detail: detail(find(fault, "Detail")),
        }
    })
}

/// Contenu du corps, en JSON.
pub fn body_json(text: &str) -> Result<serde_json::Value, CoreError> {
    let root = xml::parse(text)?;
    Ok(xml::to_json(body(&root).unwrap_or(&root)))
}

/// Ajoute des blocs XML au début du Header, créé s'il manque. Le reste du texte
/// n'est pas réécrit.
pub fn add_headers(text: &str, blocks: &str) -> Result<String, CoreError> {
    if blocks.is_empty() {
        return Ok(text.to_owned());
    }
    let root = xml::parse(text)?;
    if body(&root).is_none() {
        return Err(CoreError::new("soap-envelope-invalid"));
    }
    let tag = &text[root.start.0 + 1..root.start.1];
    let name = tag
        .split([' ', '\t', '\r', '\n', '>', '/'])
        .next()
        .unwrap_or_default();
    let prefix = name.strip_suffix("Envelope").unwrap_or_default();
    let mut out = text.to_owned();
    match root.child(&root.name.ns, "Header") {
        Some(header) if text[header.start.0..header.start.1].ends_with("/>") => {
            let slash = header.start.1 - 2;
            out.replace_range(
                slash..header.start.1,
                &format!(
                    ">{blocks}</{}>",
                    text[header.start.0 + 1..]
                        .split([' ', '/', '>', '\n'])
                        .next()
                        .unwrap_or_default()
                ),
            );
        }
        Some(header) => out.insert_str(header.start.1, blocks),
        None => out.insert_str(
            root.start.1,
            &format!("<{prefix}Header>{blocks}</{prefix}Header>"),
        ),
    }
    Ok(out)
}

/// Remplace le texte du premier élément nommé `name` (préfixe ignoré) : page
/// demandée par une pagination. `value` est du XML déjà échappé.
pub fn set_text(text: &str, name: &str, value: &str) -> Result<Option<String>, CoreError> {
    fn find<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
        if element.name.local == name {
            return Some(element);
        }
        element.elements().find_map(|child| find(child, name))
    }
    let root = xml::parse(text)?;
    let local = name.rsplit(':').next().unwrap_or(name);
    let Some(found) = find(&root, local) else {
        return Ok(None);
    };
    Ok(Some(xml::set_content(text, found, value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_fault_shapes() {
        let old = format!(
            "<s:Envelope xmlns:s=\"{ENV11}\"><s:Body><s:Fault><faultcode>s:Client</faultcode><faultstring>Non</faultstring><detail><e xmlns=\"urn:e\">7</e></detail></s:Fault></s:Body></s:Envelope>"
        );
        let found = fault(&old).unwrap();
        assert_eq!(
            (found.code.as_str(), found.reason.as_str()),
            ("s:Client", "Non")
        );
        assert_eq!(found.detail.as_deref(), Some("<e xmlns=\"urn:e\">7</e>"));
        let new = format!(
            "<s:Envelope xmlns:s=\"{ENV12}\"><s:Body><s:Fault><s:Code><s:Value>s:Sender</s:Value><s:Subcode><s:Value>x:Bad</s:Value></s:Subcode></s:Code><s:Reason><s:Text xml:lang=\"en\">No</s:Text></s:Reason></s:Fault></s:Body></s:Envelope>"
        );
        let found = fault(&new).unwrap();
        assert_eq!(found.code, "s:Sender");
        assert_eq!(found.subcode.as_deref(), Some("x:Bad"));
        assert_eq!(found.reason, "No");
        assert_eq!(fault("<Fault/>"), None);
    }

    #[test]
    fn edits_the_text_in_place() {
        let with = |header: &str| {
            format!(
                "<s:Envelope xmlns:s=\"{ENV11}\">{header}<s:Body><page  a='1'/></s:Body></s:Envelope>"
            )
        };
        for header in ["", "<s:Header/>", "<s:Header />", "<s:Header></s:Header>"] {
            let out = add_headers(&with(header), "<x/>").unwrap();
            let root = xml::parse(&out).unwrap();
            assert!(
                root.child(ENV11, "Header")
                    .unwrap()
                    .child("", "x")
                    .is_some(),
                "{out}"
            );
        }
        assert!(add_headers("<a/>", "<x/>").is_err());
        let out = set_text(&with(""), "c:page", "{{n}}").unwrap().unwrap();
        assert!(out.contains("<page  a='1'>{{n}}</page>"), "{out}");
        assert_eq!(
            set_text(&out, "page", "2")
                .unwrap()
                .unwrap()
                .matches("<page")
                .count(),
            1
        );
        assert_eq!(set_text(&out, "absent", "2").unwrap(), None);
    }
}
