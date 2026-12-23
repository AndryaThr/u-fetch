//! Éléments et attributs proposés par l'éditeur, tirés du XSD de l'opération.

use std::collections::{BTreeMap, BTreeSet};

use crate::envelope::{ENV11, ENV12};
use crate::wsdl::{Content, Operation, Version, Wsdl};
use crate::xml::QName;
use crate::xsd::{Particle, Schemas, Term, Type, TypeRef};

/// Élément connu, avec ses enfants et ses attributs possibles. Deux éléments de
/// même nom et de types différents sont fondus en un seul.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hint {
    pub doc: Option<String>,
    pub children: BTreeSet<QName>,
    pub attributes: BTreeSet<String>,
    pub values: Vec<String>,
}

const MAX_HINTS: usize = 3000;

/// Propositions pour l'enveloppe d'une opération.
pub fn hints(wsdl: &Wsdl, version: Version, operation: &Operation) -> BTreeMap<QName, Hint> {
    let ns = match version {
        Version::V11 => ENV11,
        Version::V12 => ENV12,
    };
    let name = |local: &str| QName::new(ns, local);
    let mut out: BTreeMap<QName, Hint> = BTreeMap::new();
    out.entry(name("Envelope"))
        .or_default()
        .children
        .extend([name("Header"), name("Body")]);
    let mut pending: Vec<Found> = Vec::new();
    let mut add = |parts: &[crate::wsdl::Part], parent: QName| {
        for part in parts {
            let (child, ty) = match &part.content {
                Content::Element(name) => {
                    let decl = wsdl.schemas.elements.get(name);
                    (name.clone(), decl.map(|decl| decl.ty.clone()))
                }
                Content::Type(ty) => (
                    QName::new("", part.name.as_str()),
                    Some(TypeRef::Named(ty.clone())),
                ),
            };
            out.entry(parent.clone())
                .or_default()
                .children
                .insert(child.clone());
            let doc = wsdl
                .schemas
                .elements
                .get(&child)
                .and_then(|d| d.doc.clone());
            pending.push((child, ty, doc));
        }
    };
    add(&operation.headers, name("Header"));
    if operation.rpc {
        let wrapper = QName::new(operation.namespace.as_str(), operation.name.as_str());
        add(&operation.input, wrapper.clone());
        out.entry(name("Body"))
            .or_default()
            .children
            .insert(wrapper);
    } else {
        add(&operation.input, name("Body"));
    }
    let mut seen: BTreeSet<(QName, QName)> = BTreeSet::new();
    while let Some((element, ty, doc)) = pending.pop() {
        if out.len() >= MAX_HINTS {
            break;
        }
        let hint = out.entry(element.clone()).or_default();
        hint.doc = hint.doc.take().or(doc);
        let Some(ty) = ty else { continue };
        if let TypeRef::Named(name) = &ty
            && !seen.insert((element.clone(), name.clone()))
        {
            continue;
        }
        match wsdl.schemas.resolve(&ty).as_deref() {
            Some(Type::Simple(simple)) => {
                hint.values
                    .extend(simple.facets.enumeration.iter().cloned());
            }
            Some(Type::Complex(complex)) => {
                let (attributes, _) = wsdl.schemas.attributes_of(complex);
                hint.attributes
                    .extend(attributes.into_iter().map(|(decl, _)| decl.name.local));
                let mut children = Vec::new();
                for particle in wsdl.schemas.particles(complex) {
                    collect(&wsdl.schemas, &particle, 0, &mut children);
                }
                for (name, ty, doc) in children {
                    hint.children.insert(name.clone());
                    pending.push((name, ty, doc));
                }
            }
            None => {}
        }
    }
    out
}

/// Élément, son type et sa documentation.
type Found = (QName, Option<TypeRef>, Option<String>);

fn collect(schemas: &Schemas, particle: &Particle, depth: usize, out: &mut Vec<Found>) {
    if depth > 32 || out.len() > MAX_HINTS {
        return;
    }
    match &particle.term {
        Term::Element(decl) => {
            out.push((decl.name.clone(), Some(decl.ty.clone()), decl.doc.clone()))
        }
        Term::Reference(name) => out.extend(
            schemas
                .substitutes(name)
                .into_iter()
                .map(|d| (d.name.clone(), Some(d.ty.clone()), d.doc.clone())),
        ),
        Term::Sequence(items) | Term::Choice(items) | Term::All(items) => {
            for item in items {
                collect(schemas, item, depth + 1, out);
            }
        }
        Term::Group(name) => {
            if let Some(particle) = schemas.group(name) {
                collect(schemas, particle, depth + 1, out);
            }
        }
        Term::Any { .. } => {}
    }
}
