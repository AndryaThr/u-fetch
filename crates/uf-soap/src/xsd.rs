//! XSD 1.0, sous-ensemble utile aux services : éléments, types, groupes,
//! dérivations, substitutions, jokers. Une construction inconnue est ignorée :
//! la validation ne bloque jamais un envoi.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use crate::xml::{Element, QName};

pub const XSD: &str = "http://www.w3.org/2001/XMLSchema";
pub const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
pub const SOAP_ENC: &str = "http://schemas.xmlsoap.org/soap/encoding/";
const SOAP_ENC12: &str = "http://www.w3.org/2003/05/soap-encoding";

/// Namespace des types encodés, SOAP 1.1 ou 1.2.
pub(crate) fn is_encoding(ns: &str) -> bool {
    ns == SOAP_ENC || ns == SOAP_ENC12
}

/// Schémas chargés, tous namespaces confondus.
#[derive(Debug, Clone, Default)]
pub struct Schemas {
    pub(crate) elements: HashMap<QName, ElementDecl>,
    pub(crate) types: HashMap<QName, Arc<Type>>,
    pub(crate) attributes: HashMap<QName, AttributeDecl>,
    groups: HashMap<QName, Particle>,
    attribute_groups: HashMap<QName, Vec<AttributeUse>>,
    /// Namespaces réellement décrits : un nom absent d'un autre namespace n'est
    /// pas une erreur du document, mais un schéma manquant.
    pub(crate) described: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct ElementDecl {
    pub name: QName,
    pub ty: TypeRef,
    pub nillable: bool,
    pub is_abstract: bool,
    pub value: Option<String>,
    pub substitutes: Option<QName>,
    pub doc: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AttributeDecl {
    pub name: QName,
    pub ty: TypeRef,
    pub value: Option<String>,
}

#[derive(Debug, Clone)]
pub enum TypeRef {
    Named(QName),
    Inline(Arc<Type>),
}

impl TypeRef {
    pub(crate) fn any() -> Self {
        Self::Named(QName::new(XSD, "anyType"))
    }
}

#[derive(Debug, Clone)]
pub enum Type {
    Simple(SimpleType),
    Complex(ComplexType),
}

#[derive(Debug, Clone)]
pub struct SimpleType {
    pub variety: Variety,
    pub facets: Facets,
}

#[derive(Debug, Clone)]
pub enum Variety {
    Restriction(TypeRef),
    List(TypeRef),
    Union(Vec<TypeRef>),
}

#[derive(Debug, Clone, Default)]
pub struct Facets {
    pub enumeration: Vec<String>,
    /// Motifs d'une même restriction : l'un d'eux suffit.
    pub patterns: Vec<String>,
    pub length: Option<usize>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    pub min_inclusive: Option<String>,
    pub max_inclusive: Option<String>,
    pub min_exclusive: Option<String>,
    pub max_exclusive: Option<String>,
    pub total_digits: Option<usize>,
    pub fraction_digits: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct ComplexType {
    pub is_abstract: bool,
    pub mixed: bool,
    pub base: Option<Base>,
    /// Texte seul (`simpleContent`) ; sinon les éléments de `content`.
    pub simple: Option<SimpleContent>,
    pub content: Option<Particle>,
    pub attributes: Vec<AttributeUse>,
    pub any_attribute: bool,
}

#[derive(Debug, Clone)]
pub struct Base {
    pub name: QName,
    pub extension: bool,
}

#[derive(Debug, Clone)]
pub struct SimpleContent {
    pub facets: Facets,
}

#[derive(Debug, Clone)]
pub enum AttributeUse {
    Attribute {
        /// Déclaration locale, ou nom d'un attribut global.
        decl: Result<AttributeDecl, QName>,
        required: bool,
        prohibited: bool,
        /// Type d'un tableau SOAP encodé (`wsdl:arrayType`), crochets retirés.
        array: Option<QName>,
    },
    Group(QName),
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub min: u32,
    pub max: Option<u32>,
    pub term: Term,
}

#[derive(Debug, Clone)]
pub enum Term {
    Element(Arc<ElementDecl>),
    Reference(QName),
    Sequence(Vec<Particle>),
    Choice(Vec<Particle>),
    All(Vec<Particle>),
    Group(QName),
    /// Joker : contrainte de namespace, et namespace du schéma qui l'écrit.
    Any {
        namespace: String,
        target: String,
    },
}

struct Context<'a> {
    target: &'a str,
    qualified: bool,
    qualified_attributes: bool,
}

/// `minOccurs`/`maxOccurs`.
fn occurs(element: &Element) -> (u32, Option<u32>) {
    let min = element
        .attr("minOccurs")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(1);
    let max = match element.attr("maxOccurs").map(str::trim) {
        Some("unbounded") => None,
        Some(value) => Some(value.parse().unwrap_or(1)),
        None => Some(1),
    };
    (min, max)
}

pub(crate) fn documentation(element: &Element, ns: &str) -> Option<String> {
    let text = if ns == XSD {
        element
            .child(XSD, "annotation")?
            .child(XSD, "documentation")?
            .text()
    } else {
        element.child(ns, "documentation")?.text()
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

impl Schemas {
    /// Ajoute un `xs:schema`. `including` : namespace du schéma qui l'inclut, pris
    /// par un schéma qui n'en a pas.
    pub fn add(&mut self, schema: &Element, including: Option<&str>) {
        let own = schema.attr("targetNamespace").unwrap_or_default();
        let target = if own.is_empty() {
            including.unwrap_or_default()
        } else {
            own
        };
        let qualified = |name: &str| schema.attr(name) == Some("qualified");
        let context = Context {
            target,
            qualified: qualified("elementFormDefault"),
            qualified_attributes: qualified("attributeFormDefault"),
        };
        self.described.insert(target.to_owned());
        self.declarations(schema, &context);
    }

    fn declarations(&mut self, parent: &Element, context: &Context<'_>) {
        for item in parent.elements().filter(|e| e.name.ns == XSD) {
            let name = QName::new(context.target, item.attr("name").unwrap_or_default());
            match item.name.local.as_str() {
                "element" => {
                    if let Some(decl) = element(item, context, true) {
                        self.elements.insert(name, decl);
                    }
                }
                "complexType" => {
                    let ty = Type::Complex(complex(item, context));
                    self.types.insert(name, Arc::new(ty));
                }
                "simpleType" => {
                    let ty = Type::Simple(simple(item, context));
                    self.types.insert(name, Arc::new(ty));
                }
                "attribute" => {
                    if let Some(decl) = attribute_decl(item, context, true) {
                        self.attributes.insert(name, decl);
                    }
                }
                "group" => {
                    if let Some(particle) = item.elements().find_map(|e| particle(e, context)) {
                        self.groups.insert(name, particle);
                    }
                }
                "attributeGroup" => {
                    self.attribute_groups
                        .insert(name, attributes(item, context).0);
                }
                // Lu comme une inclusion : la redéfinition remplace l'original.
                "redefine" | "override" => self.declarations(item, context),
                _ => {}
            }
        }
    }

    pub(crate) fn resolve(&self, ty: &TypeRef) -> Option<Arc<Type>> {
        match ty {
            TypeRef::Inline(ty) => Some(ty.clone()),
            TypeRef::Named(name) => self.types.get(name).cloned(),
        }
    }

    pub(crate) fn group(&self, name: &QName) -> Option<&Particle> {
        self.groups.get(name)
    }

    /// Éléments qui peuvent remplacer `head`, lui compris s'il n'est pas abstrait.
    pub(crate) fn substitutes(&self, head: &QName) -> Vec<&ElementDecl> {
        let mut names = vec![head.clone()];
        let mut at = 0;
        while at < names.len() {
            let mut next: Vec<QName> = self
                .elements
                .values()
                .filter(|e| e.substitutes.as_ref() == Some(&names[at]) && !names.contains(&e.name))
                .map(|e| e.name.clone())
                .collect();
            next.sort();
            names.extend(next);
            at += 1;
        }
        names
            .iter()
            .filter_map(|name| self.elements.get(name))
            .filter(|e| !e.is_abstract)
            .collect()
    }

    /// Vrai si `ty` est `base` ou en dérive.
    pub(crate) fn derives(&self, ty: &QName, base: &QName) -> bool {
        let mut current = ty.clone();
        for _ in 0..64 {
            if current == *base || base.ns == XSD && base.local == "anyType" {
                return true;
            }
            current = match self.types.get(&current).map(Arc::as_ref) {
                Some(Type::Complex(ComplexType {
                    base: Some(base), ..
                })) => base.name.clone(),
                Some(Type::Simple(SimpleType {
                    variety: Variety::Restriction(TypeRef::Named(base)),
                    ..
                })) => base.clone(),
                _ => return false,
            };
        }
        false
    }

    /// Types concrets dérivés de `base`, dans l'ordre alphabétique.
    pub(crate) fn concrete(&self, base: &QName) -> Vec<&QName> {
        let mut found: Vec<&QName> = self
            .types
            .iter()
            .filter(|(name, ty)| {
                matches!(ty.as_ref(), Type::Complex(c) if !c.is_abstract)
                    && *name != base
                    && self.derives(name, base)
            })
            .map(|(name, _)| name)
            .collect();
        found.sort();
        found
    }

    /// Contenu complet d'un type complexe : celui de ses bases étendues, puis le sien.
    pub(crate) fn particles(&self, ty: &ComplexType) -> Vec<Particle> {
        let mut out = Vec::new();
        let mut current = Some(Arc::new(Type::Complex(ty.clone())));
        for _ in 0..64 {
            let Some(Type::Complex(complex)) = current.as_deref() else {
                break;
            };
            out.extend(complex.content.clone());
            current = match &complex.base {
                Some(base) if base.extension => self.types.get(&base.name).cloned(),
                _ => None,
            };
        }
        out.reverse();
        out
    }

    /// Attributs acceptés, ceux des bases compris ; vrai si d'autres sont permis.
    pub(crate) fn attributes_of(&self, ty: &ComplexType) -> (Vec<(AttributeDecl, bool)>, bool) {
        let mut out: BTreeMap<QName, (AttributeDecl, bool)> = BTreeMap::new();
        let mut prohibited: BTreeSet<QName> = BTreeSet::new();
        let mut any = false;
        let mut current = Some(Arc::new(Type::Complex(ty.clone())));
        for _ in 0..64 {
            let Some(Type::Complex(complex)) = current.as_deref() else {
                break;
            };
            any |= complex.any_attribute;
            let mut pending: Vec<&AttributeUse> = complex.attributes.iter().collect();
            let mut groups: BTreeSet<&QName> = BTreeSet::new();
            while let Some(item) = pending.pop() {
                match item {
                    AttributeUse::Group(name) => {
                        if groups.insert(name) {
                            pending.extend(self.attribute_groups.get(name).into_iter().flatten());
                        }
                    }
                    AttributeUse::Attribute {
                        decl,
                        required,
                        prohibited: forbidden,
                        ..
                    } => {
                        let decl = match decl {
                            Ok(decl) => decl.clone(),
                            Err(name) => self.attributes.get(name).cloned().unwrap_or_else(|| {
                                AttributeDecl {
                                    name: name.clone(),
                                    ty: TypeRef::Named(QName::new(XSD, "anySimpleType")),
                                    value: None,
                                }
                            }),
                        };
                        if *forbidden {
                            prohibited.insert(decl.name);
                        } else if !prohibited.contains(&decl.name) {
                            out.entry(decl.name.clone()).or_insert((decl, *required));
                        }
                    }
                }
            }
            current = complex
                .base
                .as_ref()
                .and_then(|base| self.types.get(&base.name).cloned());
        }
        (out.into_values().collect(), any)
    }

    /// Type des éléments si `ty` est un tableau SOAP encodé.
    pub(crate) fn array_item(&self, ty: &ComplexType) -> Option<QName> {
        let base = ty.base.as_ref()?;
        if !is_encoding(&base.name.ns) || base.name.local != "Array" {
            return None;
        }
        ty.attributes.iter().find_map(|a| match a {
            AttributeUse::Attribute { array, .. } => array.clone(),
            AttributeUse::Group(_) => None,
        })
    }

    /// Vrai si le type est, ou étend, un tableau SOAP encodé : contenu libre.
    pub(crate) fn encoded(&self, name: &QName) -> bool {
        is_encoding(&name.ns)
            || matches!(
                self.types.get(name).map(Arc::as_ref),
                Some(Type::Complex(ComplexType { base: Some(base), .. })) if is_encoding(&base.name.ns)
            )
    }
}

fn reference(element: &Element, attribute: &str) -> Option<QName> {
    element.qname(element.attr(attribute)?)
}

/// Référence à un nom d'un schéma sans namespace inclus dans un autre.
fn adopt(name: QName, context: &Context<'_>) -> QName {
    if name.ns.is_empty() {
        QName::new(context.target, name.local)
    } else {
        name
    }
}

fn element(item: &Element, context: &Context<'_>, global: bool) -> Option<ElementDecl> {
    let qualified = global
        || item
            .attr("form")
            .map_or(context.qualified, |form| form == "qualified");
    let ty = if let Some(name) = reference(item, "type") {
        TypeRef::Named(adopt(name, context))
    } else if let Some(ty) = item.child(XSD, "complexType") {
        TypeRef::Inline(Arc::new(Type::Complex(complex(ty, context))))
    } else if let Some(ty) = item.child(XSD, "simpleType") {
        TypeRef::Inline(Arc::new(Type::Simple(simple(ty, context))))
    } else {
        TypeRef::any()
    };
    Some(ElementDecl {
        name: QName::new(
            if qualified { context.target } else { "" },
            item.attr("name")?,
        ),
        ty,
        nillable: is_true(item, "nillable"),
        is_abstract: is_true(item, "abstract"),
        value: item
            .attr("fixed")
            .or_else(|| item.attr("default"))
            .map(str::to_owned),
        substitutes: reference(item, "substitutionGroup").map(|name| adopt(name, context)),
        doc: documentation(item, XSD),
    })
}

fn is_true(element: &Element, attribute: &str) -> bool {
    matches!(element.attr(attribute).map(str::trim), Some("true" | "1"))
}

fn particle(item: &Element, context: &Context<'_>) -> Option<Particle> {
    if item.name.ns != XSD {
        return None;
    }
    let (min, max) = occurs(item);
    let inner = || {
        item.elements()
            .filter_map(|e| particle(e, context))
            .collect()
    };
    let term = match item.name.local.as_str() {
        "element" => match reference(item, "ref") {
            Some(name) => Term::Reference(adopt(name, context)),
            None => Term::Element(Arc::new(element(item, context, false)?)),
        },
        "sequence" => Term::Sequence(inner()),
        "choice" => Term::Choice(inner()),
        "all" => Term::All(inner()),
        "group" => Term::Group(adopt(reference(item, "ref")?, context)),
        "any" => Term::Any {
            namespace: item.attr("namespace").unwrap_or("##any").to_owned(),
            target: context.target.to_owned(),
        },
        _ => return None,
    };
    Some(Particle { min, max, term })
}

fn attribute_decl(item: &Element, context: &Context<'_>, global: bool) -> Option<AttributeDecl> {
    let qualified = global
        || item
            .attr("form")
            .map_or(context.qualified_attributes, |form| form == "qualified");
    Some(AttributeDecl {
        name: QName::new(
            if qualified { context.target } else { "" },
            item.attr("name")?,
        ),
        ty: if let Some(name) = reference(item, "type") {
            TypeRef::Named(adopt(name, context))
        } else if let Some(ty) = item.child(XSD, "simpleType") {
            TypeRef::Inline(Arc::new(Type::Simple(simple(ty, context))))
        } else {
            TypeRef::Named(QName::new(XSD, "anySimpleType"))
        },
        value: item
            .attr("fixed")
            .or_else(|| item.attr("default"))
            .map(str::to_owned),
    })
}

fn attributes(parent: &Element, context: &Context<'_>) -> (Vec<AttributeUse>, bool) {
    let mut out = Vec::new();
    let mut any = false;
    for item in parent.elements().filter(|e| e.name.ns == XSD) {
        match item.name.local.as_str() {
            "attribute" => {
                let decl = match reference(item, "ref") {
                    Some(name) => Err(adopt(name, context)),
                    None => match attribute_decl(item, context, false) {
                        Some(decl) => Ok(decl),
                        None => continue,
                    },
                };
                let array = item
                    .attributes
                    .iter()
                    .find(|a| a.name.local == "arrayType")
                    .and_then(|a| item.qname(a.value.split('[').next().unwrap_or_default()));
                out.push(AttributeUse::Attribute {
                    decl,
                    required: item.attr("use") == Some("required"),
                    prohibited: item.attr("use") == Some("prohibited"),
                    array,
                });
            }
            "attributeGroup" => {
                if let Some(name) = reference(item, "ref") {
                    out.push(AttributeUse::Group(adopt(name, context)));
                }
            }
            "anyAttribute" => any = true,
            _ => {}
        }
    }
    (out, any)
}

fn complex(item: &Element, context: &Context<'_>) -> ComplexType {
    let mut out = ComplexType {
        is_abstract: is_true(item, "abstract"),
        mixed: is_true(item, "mixed"),
        ..ComplexType::default()
    };
    let simple_content = item.child(XSD, "simpleContent");
    let derived = simple_content.or_else(|| item.child(XSD, "complexContent"));
    let body = derived.and_then(|content| {
        out.mixed |= is_true(content, "mixed");
        content
            .elements()
            .find(|e| e.is(XSD, "extension") || e.is(XSD, "restriction"))
    });
    if let Some(body) = body {
        out.base = reference(body, "base").map(|name| Base {
            name: adopt(name, context),
            extension: body.name.local == "extension",
        });
    }
    let body = body.unwrap_or(item);
    if simple_content.is_some() {
        out.simple = Some(SimpleContent {
            facets: facets(body),
        });
    } else {
        out.content = body.elements().find_map(|e| particle(e, context));
    }
    (out.attributes, out.any_attribute) = attributes(body, context);
    out
}

fn simple(item: &Element, context: &Context<'_>) -> SimpleType {
    let inner = |parent: &Element| {
        parent
            .elements()
            .filter(|e| e.is(XSD, "simpleType"))
            .map(|e| TypeRef::Inline(Arc::new(Type::Simple(simple(e, context)))))
            .collect::<Vec<_>>()
    };
    let string = || TypeRef::Named(QName::new(XSD, "string"));
    if let Some(list) = item.child(XSD, "list") {
        let of = reference(list, "itemType")
            .map(|name| TypeRef::Named(adopt(name, context)))
            .or_else(|| inner(list).into_iter().next());
        return SimpleType {
            variety: Variety::List(of.unwrap_or_else(string)),
            facets: Facets::default(),
        };
    }
    if let Some(union) = item.child(XSD, "union") {
        let mut members: Vec<TypeRef> = union
            .attr("memberTypes")
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|name| union.qname(name))
            .map(|name| TypeRef::Named(adopt(name, context)))
            .collect();
        members.extend(inner(union));
        return SimpleType {
            variety: Variety::Union(members),
            facets: Facets::default(),
        };
    }
    let Some(body) = item.child(XSD, "restriction") else {
        return SimpleType {
            variety: Variety::Restriction(string()),
            facets: Facets::default(),
        };
    };
    SimpleType {
        variety: Variety::Restriction(
            reference(body, "base")
                .map(|name| TypeRef::Named(adopt(name, context)))
                .or_else(|| inner(body).into_iter().next())
                .unwrap_or_else(string),
        ),
        facets: facets(body),
    }
}

fn facets(body: &Element) -> Facets {
    let mut out = Facets::default();
    for item in body.elements().filter(|e| e.name.ns == XSD) {
        let Some(value) = item.attr("value") else {
            continue;
        };
        let text = || Some(value.trim().to_owned());
        let count = || value.trim().parse().ok();
        match item.name.local.as_str() {
            "enumeration" => out.enumeration.push(value.to_owned()),
            "pattern" => out.patterns.push(value.to_owned()),
            "length" => out.length = count(),
            "minLength" => out.min_length = count(),
            "maxLength" => out.max_length = count(),
            "minInclusive" => out.min_inclusive = text(),
            "maxInclusive" => out.max_inclusive = text(),
            "minExclusive" => out.min_exclusive = text(),
            "maxExclusive" => out.max_exclusive = text(),
            "totalDigits" => out.total_digits = count(),
            "fractionDigits" => out.fraction_digits = count(),
            _ => {}
        }
    }
    out
}
