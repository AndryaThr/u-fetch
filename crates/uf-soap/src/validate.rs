//! Validation d'un élément contre les schémas : une liste d'écarts, jamais un refus.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::simple;
use crate::xml::{Child, Element, QName};
use crate::xsd::{ComplexType, ElementDecl, Particle, Schemas, Term, Type, TypeRef, XSD, XSI};
use crate::{Issue, Problem};

/// Au-delà, le rapport n'apprend plus rien.
const MAX_ISSUES: usize = 200;
const MAX_STEPS: usize = 500_000;

pub(crate) struct Validator<'a> {
    pub schemas: &'a Schemas,
    pub issues: Vec<Issue>,
}

impl<'a> Validator<'a> {
    pub fn new(schemas: &'a Schemas) -> Self {
        Self {
            schemas,
            issues: Vec::new(),
        }
    }

    pub fn report(&mut self, element: &Element, problem: Problem) {
        if self.issues.len() < MAX_ISSUES {
            self.issues.push(Issue {
                offset: element.start.0,
                element: element.name.local.clone(),
                code: problem.code,
                args: problem.args,
            });
        }
    }

    /// Valide `element` contre la déclaration globale de son nom.
    pub fn global(&mut self, element: &Element) {
        match self.schemas.elements.get(&element.name) {
            Some(decl) => {
                let decl = decl.clone();
                self.element(element, &decl);
            }
            None if self.schemas.described.contains(&element.name.ns) => {
                self.report(element, Problem::new("soap-element-unknown"));
            }
            None => {}
        }
    }

    pub fn element(&mut self, element: &Element, decl: &ElementDecl) {
        if matches!(element.attr_ns(XSI, "nil"), Some("true" | "1")) {
            if !decl.nillable {
                self.report(element, Problem::new("soap-nil"));
            }
            return;
        }
        let ty = match element.attr_ns(XSI, "type").and_then(|v| element.qname(v)) {
            Some(name) => TypeRef::Named(name),
            None => decl.ty.clone(),
        };
        self.typed(element, &ty);
    }

    pub fn typed(&mut self, element: &Element, ty: &TypeRef) {
        if let TypeRef::Named(name) = ty {
            if name.ns == XSD && name.local == "anyType" || self.schemas.encoded(name) {
                return;
            }
            if name.ns == XSD {
                return self.simple(element, ty);
            }
        }
        // Un type sans définition : son schéma n'a pas été trouvé, rien à comparer.
        let Some(found) = self.schemas.resolve(ty) else {
            return;
        };
        match found.as_ref() {
            Type::Simple(_) => self.simple(element, ty),
            Type::Complex(complex) => {
                if complex.is_abstract {
                    self.report(element, Problem::new("soap-type-abstract"));
                }
                self.attributes(element, complex);
                if complex.simple.is_some() {
                    self.simple(element, ty);
                } else {
                    self.content(element, complex);
                }
            }
        }
    }

    fn simple(&mut self, element: &Element, ty: &TypeRef) {
        if let Some(child) = element.elements().next() {
            // XOP remplace le texte en base64 par une référence.
            if child.name.local != "Include" {
                self.report(child, Problem::new("soap-element-unexpected"));
            }
            return;
        }
        if let Err(problem) = simple::check(self.schemas, ty, &element.text()) {
            self.report(element, problem);
        }
    }

    fn attributes(&mut self, element: &Element, ty: &ComplexType) {
        let (known, any) = self.schemas.attributes_of(ty);
        for attribute in &element.attributes {
            if attribute.name.ns == XSI {
                continue;
            }
            match known.iter().find(|(decl, _)| decl.name == attribute.name) {
                Some((decl, _)) => {
                    if let Err(problem) = simple::check(self.schemas, &decl.ty, &attribute.value) {
                        self.report(element, problem);
                    }
                }
                None if any => {}
                None => self.report(
                    element,
                    Problem::new("soap-attribute-unknown").arg("name", &*attribute.name.local),
                ),
            }
        }
        for (decl, required) in &known {
            if *required && !element.attributes.iter().any(|a| a.name == decl.name) {
                self.report(
                    element,
                    Problem::new("soap-attribute-missing").arg("name", &*decl.name.local),
                );
            }
        }
    }

    fn content(&mut self, element: &Element, ty: &ComplexType) {
        let children: Vec<&Element> = element.elements().collect();
        let mixed = ty.mixed;
        let stray = element
            .children
            .iter()
            .any(|c| matches!(c, Child::Text(t) if !t.trim().is_empty() && !t.contains("{{")));
        if stray && !mixed {
            self.report(element, Problem::new("soap-text-unexpected"));
        }
        let particles = self.schemas.particles(ty);
        let mut matcher = Matcher {
            schemas: self.schemas,
            children: &children,
            decls: BTreeMap::new(),
            reached: 0,
            expected: BTreeSet::new(),
            depth: 0,
            steps: 0,
        };
        let ends = matcher.sequence(&particles, BTreeSet::from([0]));
        let (reached, expected, decls) = (matcher.reached, matcher.expected, matcher.decls);
        if !ends.contains(&children.len()) {
            let expected = expected.into_iter().take(8).collect::<Vec<_>>().join(", ");
            match children.get(reached) {
                Some(child) if expected.is_empty() => {
                    self.report(child, Problem::new("soap-element-unexpected"));
                }
                Some(child) => self.report(
                    child,
                    Problem::new("soap-element-order").arg("expected", expected),
                ),
                None => self.report(
                    element,
                    Problem::new("soap-element-missing").arg("expected", expected),
                ),
            }
        }
        for (at, child) in children.iter().enumerate() {
            match decls.get(&at) {
                Some(Some(decl)) => self.element(child, decl),
                Some(None) => self.global(child),
                None => {}
            }
        }
    }
}

/// Reconnaissance du contenu : positions atteintes après chaque particule. Le
/// travail reste proportionnel au nombre d'enfants, même pour un modèle ambigu.
struct Matcher<'a> {
    schemas: &'a Schemas,
    children: &'a [&'a Element],
    /// Déclaration retenue par enfant ; `None` : accepté par un joker.
    decls: BTreeMap<usize, Option<Arc<ElementDecl>>>,
    reached: usize,
    /// Noms attendus à la position la plus avancée.
    expected: BTreeSet<String>,
    depth: usize,
    steps: usize,
}

type Places = BTreeSet<usize>;

impl Matcher<'_> {
    fn sequence(&mut self, items: &[Particle], from: Places) -> Places {
        items.iter().fold(from, |places, item| {
            if places.is_empty() {
                places
            } else {
                self.particle(item, places)
            }
        })
    }

    fn particle(&mut self, particle: &Particle, from: Places) -> Places {
        // Des groupes qui se citent en boucle n'ont pas de fin : le contenu est accepté.
        self.steps += 1;
        if self.depth > 64 || self.steps > MAX_STEPS {
            return Places::from([self.children.len()]);
        }
        self.depth += 1;
        let mut out = if particle.min == 0 {
            from.clone()
        } else {
            Places::new()
        };
        let mut current = from;
        let mut turn = 0u32;
        while particle.max.is_none_or(|max| turn < max) && !current.is_empty() {
            let next = self.term(&particle.term, &current);
            turn += 1;
            // Un tour qui n'avance plus vaut pour tous les suivants.
            let stuck = next.is_subset(&current);
            if turn >= particle.min || stuck {
                let known = out.len();
                out.extend(&next);
                if stuck || turn > particle.min && out.len() == known {
                    break;
                }
            }
            current = next;
        }
        self.depth -= 1;
        out
    }

    fn term(&mut self, term: &Term, from: &Places) -> Places {
        match term {
            Term::Element(decl) => {
                self.names(from, std::slice::from_ref(decl.as_ref()), &decl.name)
            }
            Term::Reference(name) => {
                let decls: Vec<ElementDecl> = self
                    .schemas
                    .substitutes(name)
                    .into_iter()
                    .cloned()
                    .collect();
                if decls.is_empty() && !self.schemas.elements.contains_key(name) {
                    // Schéma de la référence absent : le nom suffit.
                    return self.any(from, |child| child.name == *name, name);
                }
                self.names(from, &decls, name)
            }
            Term::Sequence(items) => self.sequence(items, from.clone()),
            Term::Choice(items) => {
                if items.is_empty() {
                    return from.clone();
                }
                items
                    .iter()
                    .flat_map(|item| self.particle(item, from.clone()))
                    .collect()
            }
            Term::All(items) => self.all(items, from),
            Term::Group(name) => match self.schemas.group(name).cloned() {
                Some(particle) => self.particle(&particle, from.clone()),
                None => from.clone(),
            },
            Term::Any { namespace, target } => self.any(
                from,
                |child| allows(namespace, target, &child.name.ns),
                &QName::new("", "*"),
            ),
        }
    }

    fn names(&mut self, from: &Places, decls: &[ElementDecl], wanted: &QName) -> Places {
        let mut out = Places::new();
        for at in from {
            let found = self
                .children
                .get(*at)
                .and_then(|child| decls.iter().find(|d| d.name == child.name));
            match found {
                Some(decl) => {
                    self.decls.insert(*at, Some(Arc::new(decl.clone())));
                    self.advance(*at, &mut out);
                }
                None => self.expect(*at, wanted),
            }
        }
        out
    }

    fn any(&mut self, from: &Places, accepts: impl Fn(&Element) -> bool, wanted: &QName) -> Places {
        let mut out = Places::new();
        for at in from {
            if self.children.get(*at).is_some_and(|child| accepts(child)) {
                self.decls.entry(*at).or_insert(None);
                self.advance(*at, &mut out);
            } else {
                self.expect(*at, wanted);
            }
        }
        out
    }

    /// Chaque élément au plus une fois, dans n'importe quel ordre.
    fn all(&mut self, items: &[Particle], from: &Places) -> Places {
        let mut out = Places::new();
        for start in from {
            let mut left: Vec<&Particle> = items.iter().collect();
            let mut at = *start;
            while let Some(index) = left.iter().position(|item| {
                let single = Particle {
                    min: 1,
                    ..(*item).clone()
                };
                self.particle(&single, Places::from([at]))
                    .contains(&(at + 1))
            }) {
                left.remove(index);
                at += 1;
            }
            if left.iter().all(|item| item.min == 0) {
                out.insert(at);
            }
        }
        out
    }

    fn advance(&mut self, at: usize, out: &mut Places) {
        out.insert(at + 1);
        if at + 1 > self.reached {
            self.reached = at + 1;
            self.expected.clear();
        }
    }

    fn expect(&mut self, at: usize, wanted: &QName) {
        if at == self.reached {
            self.expected.insert(wanted.local.clone());
        }
    }
}

/// Contrainte `namespace` d'un joker.
pub(crate) fn allows(constraint: &str, target: &str, ns: &str) -> bool {
    match constraint.trim() {
        "##any" => true,
        "##other" => !ns.is_empty() && ns != target,
        list => list.split_whitespace().any(|item| match item {
            "##targetNamespace" => ns == target,
            "##local" => ns.is_empty(),
            uri => ns == uri,
        }),
    }
}
