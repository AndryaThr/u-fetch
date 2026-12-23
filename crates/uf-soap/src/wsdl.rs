//! WSDL 1.1 et 2.0 : services, ports et opérations SOAP, avec leurs schémas.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use uf_model::CoreError;

use crate::xml::{self, Element, QName};
use crate::xsd::{self, Schemas, XSD};

pub const WSDL: &str = "http://schemas.xmlsoap.org/wsdl/";
pub const WSDL2: &str = "http://www.w3.org/ns/wsdl";
const SOAP11: &str = "http://schemas.xmlsoap.org/wsdl/soap/";
const SOAP12: &str = "http://schemas.xmlsoap.org/wsdl/soap12/";
const SOAP2: &str = "http://www.w3.org/ns/wsdl/soap";
/// Documents lus pour un même service, imports compris.
const MAX_DOCUMENTS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    V11,
    V12,
}

#[derive(Debug, Clone, Default)]
pub struct Wsdl {
    pub name: String,
    pub doc: Option<String>,
    pub services: Vec<Service>,
    pub schemas: Schemas,
    /// Imports introuvables parmi les fichiers fournis, résolus par rapport au
    /// document qui les cite.
    pub missing: BTreeSet<String>,
    /// Préfixes du document, repris dans les enveloppes.
    pub prefixes: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub doc: Option<String>,
    pub ports: Vec<Port>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    pub address: String,
    pub version: Version,
    pub operations: Vec<Operation>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Operation {
    pub name: String,
    pub doc: Option<String>,
    pub action: String,
    pub rpc: bool,
    pub encoded: bool,
    /// Namespace de l'élément qui enveloppe les parties (`rpc`).
    pub namespace: String,
    pub input: Vec<Part>,
    pub headers: Vec<Part>,
    pub output: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Element(QName),
    Type(QName),
}

impl Wsdl {
    pub fn operation(&self, service: &str, port: &str, name: &str) -> Option<(&Port, &Operation)> {
        let wanted = |given: &str, known: &str| given.is_empty() || given == known;
        self.services
            .iter()
            .filter(|s| wanted(service, &s.name))
            .flat_map(|s| s.ports.iter().filter(|p| wanted(port, &p.name)))
            .find_map(|p| Some((p, p.operations.iter().find(|o| o.name == name)?)))
    }
}

/// Vrai si `text` ressemble à un WSDL.
pub fn detect(text: &str) -> bool {
    text.trim_start().starts_with('<')
        && (text.contains(WSDL) || text.contains(WSDL2))
        && ["definitions", "description"]
            .iter()
            .any(|root| text.contains(&format!("<{root}")) || text.contains(&format!(":{root}")))
}

/// `location` écrite dans le document `base` : URL ou chemin, sans `.` ni `..`.
pub fn resolve(base: &str, location: &str) -> String {
    let location = location.trim();
    if location.contains("://") {
        return location.to_owned();
    }
    let base = base.split(['?', '#']).next().unwrap_or_default();
    let (origin, path) = match base.find("://") {
        Some(at) => {
            let end = base[at + 3..]
                .find('/')
                .map_or(base.len(), |slash| at + 3 + slash);
            base.split_at(end)
        }
        None => ("", base),
    };
    if let Some(query) = location.strip_prefix('?') {
        return format!("{origin}{path}?{query}");
    }
    let joined = if location.starts_with('/') {
        location.to_owned()
    } else {
        let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
        format!("{dir}/{location}")
    };
    let mut parts: Vec<&str> = Vec::new();
    let joined = joined.replace('\\', "/");
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let path = parts.join("/");
    if origin.is_empty() {
        path
    } else {
        format!("{origin}/{path}")
    }
}

#[derive(Default)]
struct Loader {
    wsdl: Wsdl,
    documents: Vec<(Element, String)>,
    seen: BTreeSet<String>,
}

/// Emplacement cité par `element`, si c'est un import.
fn import_of(element: &Element) -> Option<&str> {
    let is_import = matches!(
        element.name.local.as_str(),
        "import" | "include" | "redefine" | "override"
    );
    if !is_import || !matches!(element.name.ns.as_str(), XSD | WSDL | WSDL2) {
        return None;
    }
    element
        .attr("schemaLocation")
        .or_else(|| element.attr("location"))
}

/// Imports cités par un document (WSDL ou XSD), tels qu'ils y sont écrits.
pub fn imports(document: &Element) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending = vec![document];
    while let Some(element) = pending.pop() {
        if let Some(location) = import_of(element) {
            out.push(location.to_owned());
        } else if matches!(
            element.name.local.as_str(),
            "definitions" | "description" | "types" | "schema"
        ) {
            pending.extend(element.elements());
        }
    }
    out.reverse();
    out
}

/// `text` dont chaque import est récrit par `rename` (`None` : laissé tel quel).
pub fn relocate(text: &str, rename: &dyn Fn(&str) -> Option<String>) -> Result<String, CoreError> {
    fn walk(element: &Element, out: &mut Vec<(usize, usize)>) {
        if import_of(element).is_some() {
            out.push(element.start);
        }
        element.elements().for_each(|child| walk(child, out));
    }
    let mut tags = Vec::new();
    walk(&xml::parse(text)?, &mut tags);
    tags.sort_unstable();
    let mut out = text.to_owned();
    for (start, end) in tags.into_iter().rev() {
        let tag = &text[start..end];
        let Some((from, to)) = ["schemaLocation", "location"]
            .iter()
            .find_map(|name| attribute(tag, name))
        else {
            continue;
        };
        let written = tag[from..to].replace("&amp;", "&");
        if let Some(new) = rename(&written) {
            out.replace_range(start + from..start + to, &xml::escape(&new));
        }
    }
    Ok(out)
}

/// Étendue de la valeur de l'attribut `name` dans la balise `tag`.
fn attribute(tag: &str, name: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    while let Some(found) = tag[at..].find(['"', '\'']) {
        let open = at + found;
        let quote = &tag[open..=open];
        let close = open + 1 + tag[open + 1..].find(quote)?;
        let before = tag[at..open].trim_end().trim_end_matches('=').trim_end();
        if before
            .rsplit(|c: char| c.is_whitespace())
            .next()
            .is_some_and(|written| written == name)
        {
            return Some((open + 1, close));
        }
        at = close + 1;
    }
    None
}

impl Loader {
    /// Lit `location` une seule fois.
    fn read(
        &mut self,
        location: &str,
        read: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Option<Element>, CoreError> {
        if !self.seen.insert(location.to_owned()) || self.seen.len() > MAX_DOCUMENTS {
            return Ok(None);
        }
        match read(location) {
            Some(text) => {
                let place = |error: CoreError| error.arg("path", location);
                Ok(Some(xml::parse(&text).map_err(place)?))
            }
            None => {
                self.wsdl.missing.insert(location.to_owned());
                Ok(None)
            }
        }
    }

    fn schema(
        &mut self,
        schema: &Element,
        base: &str,
        including: Option<&str>,
        read: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(), CoreError> {
        let target = schema
            .attr("targetNamespace")
            .or(including)
            .unwrap_or_default();
        for item in schema.elements().filter(|e| e.name.ns == XSD) {
            let include = match item.name.local.as_str() {
                "import" => false,
                "include" | "redefine" | "override" => true,
                _ => continue,
            };
            let Some(location) = item.attr("schemaLocation") else {
                continue;
            };
            let location = resolve(base, location);
            if let Some(root) = self.read(&location, read)? {
                self.schema(&root, &location, include.then_some(target), read)?;
            }
        }
        self.wsdl.schemas.add(schema, including);
        Ok(())
    }

    fn document(
        &mut self,
        root: Element,
        base: &str,
        read: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(), CoreError> {
        if root.is(XSD, "schema") {
            return self.schema(&root, base, None, read);
        }
        for types in root.elements().filter(|e| e.name.local == "types") {
            for schema in types.elements().filter(|e| e.is(XSD, "schema")) {
                self.schema(schema, base, None, read)?;
            }
        }
        for import in root.elements().filter(|e| {
            matches!(e.name.ns.as_str(), WSDL | WSDL2)
                && matches!(e.name.local.as_str(), "import" | "include")
        }) {
            let Some(location) = import.attr("location") else {
                continue;
            };
            let location = resolve(base, location);
            if let Some(imported) = self.read(&location, read)? {
                self.document(imported, &location, read)?;
            }
        }
        let target = root.attr("targetNamespace").unwrap_or_default().to_owned();
        self.documents.push((root, target));
        Ok(())
    }
}

/// Lit le WSDL `location`. `read` donne le texte d'un document par son
/// emplacement ; un import absent est noté dans [`Wsdl::missing`].
pub fn parse(location: &str, read: &dyn Fn(&str) -> Option<String>) -> Result<Wsdl, CoreError> {
    let mut loader = Loader::default();
    let Some(root) = loader.read(location, read)? else {
        return Err(CoreError::new("soap-wsdl-missing").arg("path", location));
    };
    let second = match root.name.ns.as_str() {
        WSDL if root.name.local == "definitions" => false,
        WSDL2 if root.name.local == "description" => true,
        _ => return Err(CoreError::new("soap-wsdl-invalid").arg("path", location)),
    };
    let ns = if second { WSDL2 } else { WSDL };
    loader.wsdl.name = root.attr("name").unwrap_or_default().to_owned();
    loader.wsdl.doc = xsd::documentation(&root, ns);
    loader.wsdl.prefixes = root
        .namespaces()
        .filter(|(_, uri)| !matches!(*uri, WSDL | WSDL2 | SOAP11 | SOAP12 | SOAP2 | XSD))
        .map(|(prefix, uri)| (prefix.to_owned(), uri.to_owned()))
        .collect();
    loader.document(root, location, read)?;
    let Loader {
        mut wsdl,
        documents,
        ..
    } = loader;
    wsdl.services = if second {
        services2(&documents)
    } else {
        services(&documents)
    };
    if wsdl.name.is_empty() {
        wsdl.name = wsdl
            .services
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_default();
    }
    Ok(wsdl)
}

type Named<'a> = HashMap<QName, &'a Element>;

/// Définitions d'un genre (`message`, `binding`…), par nom qualifié.
fn named<'a>(documents: &'a [(Element, String)], ns: &str, kind: &str) -> Named<'a> {
    documents
        .iter()
        .flat_map(|(root, target)| {
            root.elements()
                .filter(|e| e.is(ns, kind))
                .filter_map(move |e| Some((QName::new(target.as_str(), e.attr("name")?), e)))
        })
        .collect()
}

fn soap_child<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
    element
        .elements()
        .find(|e| matches!(e.name.ns.as_str(), SOAP11 | SOAP12) && e.name.local == name)
}

fn services(documents: &[(Element, String)]) -> Vec<Service> {
    let messages = named(documents, WSDL, "message");
    let port_types = named(documents, WSDL, "portType");
    let bindings = named(documents, WSDL, "binding");
    let port = |binding: &Element, name: &str, address: &str| {
        let soap = soap_child(binding, "binding")?;
        let port_type = port_types.get(&binding.qname(binding.attr("type")?)?)?;
        Some(Port {
            name: name.to_owned(),
            address: address.trim().to_owned(),
            version: if soap.name.ns == SOAP12 {
                Version::V12
            } else {
                Version::V11
            },
            operations: binding
                .elements()
                .filter(|e| e.is(WSDL, "operation"))
                .filter_map(|bound| operation(bound, port_type, soap.attr("style"), &messages))
                .collect(),
        })
    };
    let mut out: Vec<Service> = Vec::new();
    for service in documents
        .iter()
        .flat_map(|(root, _)| root.elements())
        .filter(|e| e.is(WSDL, "service"))
    {
        let ports: Vec<Port> = service
            .elements()
            .filter(|e| e.is(WSDL, "port"))
            .filter_map(|item| {
                let binding = bindings.get(&item.qname(item.attr("binding")?)?)?;
                let address = soap_child(item, "address").and_then(|a| a.attr("location"));
                port(
                    binding,
                    item.attr("name").unwrap_or_default(),
                    address.unwrap_or_default(),
                )
            })
            .collect();
        if !ports.is_empty() {
            out.push(Service {
                name: service.attr("name").unwrap_or_default().to_owned(),
                doc: xsd::documentation(service, WSDL),
                ports,
            });
        }
    }
    if !out.is_empty() {
        return out;
    }
    // SAP PI exporte des bindings sans service : l'adresse reste à écrire.
    documents
        .iter()
        .flat_map(|(root, _)| root.elements())
        .filter(|e| e.is(WSDL, "binding"))
        .filter_map(|binding| {
            let name = binding.attr("name")?;
            Some(Service {
                name: name.to_owned(),
                doc: None,
                ports: vec![port(binding, name, "")?],
            })
        })
        .collect()
}

fn parts(message: Option<&Element>) -> Vec<Part> {
    message
        .into_iter()
        .flat_map(Element::elements)
        .filter(|e| e.is(WSDL, "part"))
        .filter_map(|part| {
            let content = match (part.attr("element"), part.attr("type")) {
                (Some(name), _) => Content::Element(part.qname(name)?),
                (None, Some(name)) => Content::Type(part.qname(name)?),
                (None, None) => return None,
            };
            Some(Part {
                name: part.attr("name").unwrap_or_default().to_owned(),
                content,
            })
        })
        .collect()
}

fn operation(
    bound: &Element,
    port_type: &Element,
    style: Option<&str>,
    messages: &Named<'_>,
) -> Option<Operation> {
    let name = bound.attr("name")?;
    let declared = port_type
        .elements()
        .find(|e| e.is(WSDL, "operation") && e.attr("name") == Some(name))?;
    let message = |direction: &str| {
        let item = declared.child(WSDL, direction)?;
        messages.get(&item.qname(item.attr("message")?)?).copied()
    };
    let soap = soap_child(bound, "operation");
    let input = bound.child(WSDL, "input");
    // Le contenu MIME (pièces jointes) contient le même `soap:body`.
    let mime = input.and_then(|input| {
        input
            .elements()
            .find(|e| e.name.local == "multipartRelated")?
            .elements()
            .find_map(|part| soap_child(part, "body").map(|_| part))
    });
    let holder = mime.or(input);
    let body = holder.and_then(|e| soap_child(e, "body"));
    let mut all = parts(message("input"));
    if let Some(chosen) = body.and_then(|b| b.attr("parts")) {
        let chosen: Vec<&str> = chosen.split_whitespace().collect();
        all.retain(|part| chosen.contains(&part.name.as_str()));
    }
    let headers = holder
        .into_iter()
        .flat_map(Element::elements)
        .filter(|e| matches!(e.name.ns.as_str(), SOAP11 | SOAP12) && e.name.local == "header")
        .filter_map(|header| {
            let name = header.qname(header.attr("message")?)?;
            let wanted = header.attr("part")?;
            parts(messages.get(&name).copied())
                .into_iter()
                .find(|part| part.name == wanted)
        })
        .collect::<Vec<_>>();
    // Une partie envoyée en header ne l'est pas aussi dans le corps.
    all.retain(|part| !headers.contains(part));
    let style = soap.and_then(|s| s.attr("style")).or(style);
    Some(Operation {
        name: name.to_owned(),
        doc: xsd::documentation(declared, WSDL).or_else(|| xsd::documentation(bound, WSDL)),
        action: soap
            .and_then(|s| s.attr("soapAction"))
            .unwrap_or_default()
            .to_owned(),
        rpc: style == Some("rpc"),
        encoded: body.and_then(|b| b.attr("use")) == Some("encoded"),
        namespace: body
            .and_then(|b| b.attr("namespace"))
            .unwrap_or_default()
            .to_owned(),
        input: all,
        headers,
        output: parts(message("output")),
    })
}

/// WSDL 2.0 : interfaces héritées, contenu décrit par un seul élément.
fn services2(documents: &[(Element, String)]) -> Vec<Service> {
    let interfaces = named(documents, WSDL2, "interface");
    let bindings = named(documents, WSDL2, "binding");
    let mut out = Vec::new();
    for (root, _) in documents {
        for service in root.elements().filter(|e| e.is(WSDL2, "service")) {
            let Some(interface) = service.attr("interface").and_then(|i| service.qname(i)) else {
                continue;
            };
            let ports: Vec<Port> = service
                .elements()
                .filter(|e| e.is(WSDL2, "endpoint"))
                .filter_map(|endpoint| {
                    let binding = bindings.get(&endpoint.qname(endpoint.attr("binding")?)?)?;
                    if binding.attr("type") != Some(SOAP2) {
                        return None;
                    }
                    let version = match binding.attr_ns(SOAP2, "version") {
                        Some("1.1") => Version::V11,
                        _ => Version::V12,
                    };
                    let mut operations = Vec::new();
                    let mut pending = vec![interface.clone()];
                    let mut seen = BTreeSet::new();
                    while let Some(name) = pending.pop() {
                        let Some(found) = interfaces.get(&name) else {
                            continue;
                        };
                        if !seen.insert(name) {
                            continue;
                        }
                        let inherited = found.attr("extends").unwrap_or_default();
                        pending.extend(inherited.split_whitespace().filter_map(|n| found.qname(n)));
                        operations.extend(
                            found
                                .elements()
                                .filter(|e| e.is(WSDL2, "operation"))
                                .filter_map(|o| operation2(o, binding)),
                        );
                    }
                    Some(Port {
                        name: endpoint.attr("name").unwrap_or_default().to_owned(),
                        address: endpoint.attr("address").unwrap_or_default().to_owned(),
                        version,
                        operations,
                    })
                })
                .collect();
            if !ports.is_empty() {
                out.push(Service {
                    name: service.attr("name").unwrap_or_default().to_owned(),
                    doc: xsd::documentation(service, WSDL2),
                    ports,
                });
            }
        }
    }
    out
}

fn operation2(declared: &Element, binding: &Element) -> Option<Operation> {
    let name = declared.attr("name")?;
    let bound = binding.elements().find(|e| {
        e.is(WSDL2, "operation")
            && e.attr("ref")
                .is_some_and(|r| r.rsplit(':').next() == Some(name))
    });
    let content = |direction: &str| {
        declared
            .child(WSDL2, direction)
            .and_then(|item| item.qname(item.attr("element").filter(|e| !e.starts_with('#'))?))
            .map(|name| Part {
                name: direction.to_owned(),
                content: Content::Element(name),
            })
            .into_iter()
            .collect::<Vec<_>>()
    };
    Some(Operation {
        name: name.to_owned(),
        doc: xsd::documentation(declared, WSDL2),
        action: bound
            .and_then(|b| b.attr_ns(SOAP2, "action"))
            .unwrap_or_default()
            .to_owned(),
        input: content("input"),
        output: content("output"),
        ..Operation::default()
    })
}

/// Fichiers d'un WSDL, par emplacement : lecture depuis une table.
pub fn from_files(files: &BTreeMap<String, String>) -> impl Fn(&str) -> Option<String> + '_ {
    |location| files.get(location).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relocates_imports_and_nothing_else() {
        let text = "<w:definitions xmlns:w=\"http://schemas.xmlsoap.org/wsdl/\" xmlns:x=\"http://www.w3.org/2001/XMLSchema\"><w:types><x:schema><x:import schemaLocation = 'a.svc?xsd=1&amp;b=2' namespace=\"u\"/><x:import namespace=\"v\"/></x:schema></w:types><w:service name=\"schemaLocation\"/></w:definitions>";
        let out = relocate(text, &|location| {
            assert_eq!(location, "a.svc?xsd=1&b=2");
            Some("xsd1.xsd".to_owned())
        });
        assert_eq!(
            out.unwrap(),
            text.replace("a.svc?xsd=1&amp;b=2", "xsd1.xsd")
        );
    }

    #[test]
    fn resolves_locations() {
        let cases = [
            ("specs/a.wsdl", "types/b.xsd", "specs/types/b.xsd"),
            ("specs/x/a.wsdl", "../b.xsd", "specs/b.xsd"),
            (
                "https://h/s/a.svc?wsdl",
                "?xsd=xsd0",
                "https://h/s/a.svc?xsd=xsd0",
            ),
            ("https://h/s/a.svc?wsdl", "b.xsd", "https://h/s/b.xsd"),
            ("https://h/s/a", "/b.xsd", "https://h/b.xsd"),
            ("a.wsdl", "http://x/y.xsd", "http://x/y.xsd"),
        ];
        for (base, location, expected) in cases {
            assert_eq!(resolve(base, location), expected);
        }
    }
}
