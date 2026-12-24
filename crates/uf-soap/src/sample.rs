//! Élément d'exemple tiré d'une déclaration XSD.

use std::cell::Cell;

use crate::simple;
use crate::validate::allows;
use crate::xml::{Attribute, Child, Element, QName};
use crate::xsd::{
    ComplexType, ElementDecl, Particle, SOAP_ENC, Schemas, Term, Type, TypeRef, XSD, XSI,
    is_encoding,
};

/// Au-delà, les éléments facultatifs sont laissés de côté.
const MAX_ELEMENTS: usize = 400;
const MAX_DEPTH: usize = 40;
/// Particules parcourues : borne un schéma dont les groupes se citent en boucle.
const MAX_STEPS: usize = 50_000;

pub(crate) struct Sampler<'a> {
    pub schemas: &'a Schemas,
    /// Écrit aussi ce qui est facultatif.
    pub optional: bool,
    count: usize,
    steps: Cell<usize>,
    depth: usize,
    /// Types en cours : un type qui se contient ne s'écrit qu'une fois.
    stack: Vec<QName>,
}

impl<'a> Sampler<'a> {
    pub fn new(schemas: &'a Schemas, optional: bool) -> Self {
        Self {
            schemas,
            optional,
            count: 0,
            steps: Cell::new(0),
            depth: 0,
            stack: Vec::new(),
        }
    }

    pub fn element(&mut self, decl: &ElementDecl) -> Element {
        self.count += 1;
        let mut out = Element::new(decl.name.clone());
        if let Some(value) = &decl.value {
            text(&mut out, value.clone());
            return out;
        }
        self.typed(&mut out, &decl.ty, decl.nillable);
        out
    }

    pub fn typed(&mut self, out: &mut Element, ty: &TypeRef, nillable: bool) {
        let nil = |out: &mut Element| {
            out.attributes.clear();
            out.children.clear();
            attribute(out, QName::new(XSI, "nil"), "true".to_owned());
        };
        if let TypeRef::Named(name) = ty {
            if name.ns == XSD && name.local == "anyType" {
                return;
            }
            // Un type récursif s'arrête là où le schéma le permet.
            if nillable && self.stack.contains(name) {
                return nil(out);
            }
            if is_encoding(&name.ns) && name.local == "Array" || self.stack.len() > MAX_DEPTH {
                return;
            }
        }
        let Some(found) = self.schemas.resolve(ty) else {
            if matches!(ty, TypeRef::Named(name) if name.ns == XSD || is_encoding(&name.ns)) {
                text(out, simple::sample(self.schemas, ty));
            }
            return;
        };
        let Type::Complex(complex) = found.as_ref() else {
            return text(out, simple::sample(self.schemas, ty));
        };
        if let (true, TypeRef::Named(name)) = (complex.is_abstract, ty) {
            let concrete = self.schemas.concrete(name).into_iter().next().cloned();
            if let Some(concrete) = concrete.filter(|c| !self.stack.contains(c)) {
                attribute(out, QName::new(XSI, "type"), concrete.to_string());
                self.typed(out, &TypeRef::Named(concrete), nillable);
            }
            return;
        }
        let name = match ty {
            TypeRef::Named(name) => name.clone(),
            TypeRef::Inline(_) => QName::default(),
        };
        self.stack.push(name);
        if let Some(item) = self.schemas.array_item(complex) {
            self.array(out, item);
        } else {
            self.complex(out, complex, ty);
        }
        self.stack.pop();
    }

    /// Tableau SOAP encodé : un élément `item`.
    fn array(&mut self, out: &mut Element, item: QName) {
        let ty = TypeRef::Named(item.clone());
        attribute(
            out,
            QName::new(XSI, "type"),
            QName::new(SOAP_ENC, "Array").to_string(),
        );
        attribute(out, QName::new(SOAP_ENC, "arrayType"), format!("{item}[1]"));
        if self.stack.contains(&item) {
            return;
        }
        let mut child = Element::new(QName::new("", "item"));
        attribute(&mut child, QName::new(XSI, "type"), item.to_string());
        self.typed(&mut child, &ty, false);
        out.children.push(Child::Element(child));
    }

    fn complex(&mut self, out: &mut Element, complex: &ComplexType, ty: &TypeRef) {
        let (attributes, _) = self.schemas.attributes_of(complex);
        for (decl, required) in attributes {
            if required || self.optional && self.count < MAX_ELEMENTS && decl.name.ns.is_empty() {
                let value = decl
                    .value
                    .clone()
                    .unwrap_or_else(|| simple::sample(self.schemas, &decl.ty));
                attribute(out, decl.name, value);
            }
        }
        if complex.simple.is_some() {
            return text(out, simple::sample(self.schemas, ty));
        }
        for particle in self.schemas.particles(complex) {
            self.particle(&particle, out);
        }
    }

    fn particle(&mut self, particle: &Particle, out: &mut Element) {
        if particle.max == Some(0) {
            return;
        }
        let times = if particle.min == 0 {
            if !self.optional || self.count >= MAX_ELEMENTS || self.recursive(particle, 0) {
                return;
            }
            1
        } else {
            particle.min.min(64)
        };
        if self.depth > 4 * MAX_DEPTH || self.spent() {
            return;
        }
        self.depth += 1;
        for _ in 0..times {
            self.term(&particle.term, out);
        }
        self.depth -= 1;
    }

    fn spent(&self) -> bool {
        self.steps.set(self.steps.get() + 1);
        self.steps.get() > MAX_STEPS
    }

    /// Vrai si écrire la particule rouvrirait un type en cours.
    fn recursive(&self, particle: &Particle, depth: usize) -> bool {
        if depth > 16 || self.spent() {
            return true;
        }
        let opens = |ty: &TypeRef| match ty {
            TypeRef::Named(name) => self.stack.contains(name),
            TypeRef::Inline(_) => self.stack.len() > MAX_DEPTH / 2,
        };
        match &particle.term {
            Term::Element(decl) => opens(&decl.ty),
            Term::Reference(name) => self
                .schemas
                .elements
                .get(name)
                .is_some_and(|decl| opens(&decl.ty) || self.stack.len() > MAX_DEPTH / 2),
            Term::Sequence(items) | Term::Choice(items) | Term::All(items) => items
                .iter()
                .any(|p| p.min > 0 && self.recursive(p, depth + 1)),
            Term::Group(name) => self
                .schemas
                .group(name)
                .is_some_and(|p| self.recursive(p, depth + 1)),
            Term::Any { .. } => true,
        }
    }

    fn term(&mut self, term: &Term, out: &mut Element) {
        match term {
            Term::Element(decl) => {
                let child = self.element(decl);
                out.children.push(Child::Element(child));
            }
            Term::Reference(name) => {
                let decl = self.schemas.substitutes(name).into_iter().next().cloned();
                let child = match decl {
                    Some(decl) => self.element(&decl),
                    None => Element::new(name.clone()),
                };
                out.children.push(Child::Element(child));
            }
            Term::Sequence(items) | Term::All(items) => {
                for item in items {
                    self.particle(item, out);
                }
            }
            Term::Choice(items) => {
                // Première branche qui se termine.
                let chosen = items
                    .iter()
                    .find(|item| !self.recursive(item, 0))
                    .or_else(|| items.first());
                if let Some(chosen) = chosen {
                    let single = Particle {
                        min: chosen.min.max(1),
                        ..chosen.clone()
                    };
                    self.particle(&single, out);
                }
            }
            Term::Group(name) => {
                if let Some(particle) = self.schemas.group(name).cloned() {
                    self.particle(&particle, out);
                }
            }
            Term::Any { namespace, target } => {
                let ns = if allows(namespace, target, "urn:any") {
                    "urn:any"
                } else {
                    match namespace.split_whitespace().next() {
                        Some("##targetNamespace") => target,
                        Some(uri) if !uri.starts_with("##") => uri,
                        _ => "",
                    }
                };
                // Un élément réel du namespace demandé, sinon un nom neutre.
                let known = self
                    .schemas
                    .elements
                    .values()
                    .filter(|e| e.name.ns == ns && !e.is_abstract)
                    .min_by(|a, b| a.name.cmp(&b.name))
                    .cloned();
                let child = match known {
                    Some(decl) => self.element(&decl),
                    None => Element::new(QName::new(ns, "any")),
                };
                out.children.push(Child::Element(child));
            }
        }
    }
}

fn text(out: &mut Element, value: String) {
    if !value.is_empty() {
        out.children.push(Child::Text(value));
    }
}

pub(crate) fn attribute(out: &mut Element, name: QName, value: String) {
    if !out.attributes.iter().any(|a| a.name == name) {
        out.attributes.push(Attribute {
            name,
            value,
            ..Attribute::default()
        });
    }
}
