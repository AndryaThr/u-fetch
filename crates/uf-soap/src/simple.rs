//! Types simples : contrôle d'une valeur et valeur d'exemple.

use std::cmp::Ordering;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use regex_syntax::hir::{Class, Hir, HirKind};

use crate::Problem;
use crate::xml::QName;
use crate::xsd::{Facets, Schemas, SimpleType, Type, TypeRef, Variety, XSD, is_encoding};

/// Type ramené à son type de base et aux facettes rencontrées en chemin.
struct Flat {
    kind: Kind,
    facets: Vec<Facets>,
}

enum Kind {
    Builtin(String),
    List(TypeRef),
    Union(Vec<TypeRef>),
}

fn flatten(schemas: &Schemas, ty: &TypeRef) -> Flat {
    let mut facets = Vec::new();
    let mut current = ty.clone();
    for _ in 0..64 {
        if let TypeRef::Named(QName { ns, local }) = &current
            && (ns == XSD || is_encoding(ns))
        {
            return Flat {
                kind: Kind::Builtin(local.clone()),
                facets,
            };
        }
        let next = match schemas.resolve(&current).as_deref() {
            Some(Type::Simple(SimpleType {
                variety,
                facets: own,
            })) => {
                facets.push(own.clone());
                match variety {
                    Variety::Restriction(base) => base.clone(),
                    Variety::List(of) => {
                        return Flat {
                            kind: Kind::List(of.clone()),
                            facets,
                        };
                    }
                    Variety::Union(members) => {
                        return Flat {
                            kind: Kind::Union(members.clone()),
                            facets,
                        };
                    }
                }
            }
            Some(Type::Complex(complex)) => {
                if let Some(simple) = &complex.simple {
                    facets.push(simple.facets.clone());
                }
                match &complex.base {
                    Some(base) => TypeRef::Named(base.name.clone()),
                    None => break,
                }
            }
            None => break,
        };
        current = next;
    }
    Flat {
        kind: Kind::Builtin("anySimpleType".to_owned()),
        facets,
    }
}

/// Bornes des types entiers.
fn integer_bounds(name: &str) -> Option<(Option<i128>, Option<i128>)> {
    Some(match name {
        "integer" => (None, None),
        "nonPositiveInteger" => (None, Some(0)),
        "negativeInteger" => (None, Some(-1)),
        "nonNegativeInteger" => (Some(0), None),
        "positiveInteger" => (Some(1), None),
        "long" => (Some(i64::MIN.into()), Some(i64::MAX.into())),
        "int" => (Some(i32::MIN.into()), Some(i32::MAX.into())),
        "short" => (Some(i16::MIN.into()), Some(i16::MAX.into())),
        "byte" => (Some(i8::MIN.into()), Some(i8::MAX.into())),
        "unsignedLong" => (Some(0), Some(u64::MAX.into())),
        "unsignedInt" => (Some(0), Some(u32::MAX.into())),
        "unsignedShort" => (Some(0), Some(u16::MAX.into())),
        "unsignedByte" => (Some(0), Some(u8::MAX.into())),
        _ => return None,
    })
}

const ZONE: &str = "(?:Z|[+-][0-9]{2}:[0-9]{2})?";

fn lexical(name: &str) -> Option<String> {
    const DATE: &str = "-?[0-9]{4,}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])";
    const TIME: &str = "(?:[01][0-9]|2[0-4]):[0-5][0-9]:[0-5][0-9](?:\\.[0-9]+)?";
    Some(match name {
        "decimal" => r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)".to_owned(),
        "float" | "double" => {
            r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?|-?INF|NaN".to_owned()
        }
        "boolean" => "true|false|0|1".to_owned(),
        "dateTime" => format!("{DATE}T{TIME}{ZONE}"),
        "date" => format!("{DATE}{ZONE}"),
        "time" => format!("{TIME}{ZONE}"),
        "gYear" => format!("-?[0-9]{{4,}}{ZONE}"),
        "gYearMonth" => format!("-?[0-9]{{4,}}-[0-9]{{2}}{ZONE}"),
        "gMonth" => format!("--[0-9]{{2}}{ZONE}"),
        "gMonthDay" => format!("--[0-9]{{2}}-[0-9]{{2}}{ZONE}"),
        "gDay" => format!("---[0-9]{{2}}{ZONE}"),
        "duration" => {
            r"-?P(?:[0-9]+Y)?(?:[0-9]+M)?(?:[0-9]+D)?(?:T(?:[0-9]+H)?(?:[0-9]+M)?(?:[0-9]+(?:\.[0-9]+)?S)?)?".to_owned()
        }
        "hexBinary" => "(?:[0-9a-fA-F]{2})*".to_owned(),
        "language" => "[a-zA-Z]{1,8}(?:-[a-zA-Z0-9]{1,8})*".to_owned(),
        "NMTOKEN" => r"[\p{L}\p{N}._:\-]+".to_owned(),
        "Name" | "QName" => r"[\p{L}_:][\p{L}\p{N}._:\-]*".to_owned(),
        "NCName" | "ID" | "IDREF" | "ENTITY" => r"[\p{L}_][\p{L}\p{N}._\-]*".to_owned(),
        _ => return None,
    })
}

fn full_match(pattern: &str, value: &str) -> Option<bool> {
    let regex = Regex::new(&format!("^(?:{pattern})$")).ok()?;
    Some(regex.is_match(value))
}

/// Valeur normalisée comme le fait XSD avant de la contrôler.
fn normalized(kind: &Kind, value: &str) -> String {
    match kind {
        Kind::Builtin(name) if matches!(name.as_str(), "string" | "anySimpleType" | "anyType") => {
            value.to_owned()
        }
        Kind::Builtin(name) if name == "normalizedString" => value.replace(['\t', '\n', '\r'], " "),
        _ => value.split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

/// Contrôle `value`. Un `{{…}}` n'a pas encore sa valeur : il est accepté.
pub(crate) fn check(schemas: &Schemas, ty: &TypeRef, value: &str) -> Result<(), Problem> {
    check_at(schemas, ty, value, 0)
}

fn check_at(schemas: &Schemas, ty: &TypeRef, value: &str, depth: usize) -> Result<(), Problem> {
    if value.contains("{{") || depth > 32 {
        return Ok(());
    }
    let flat = flatten(schemas, ty);
    let value = &normalized(&flat.kind, value);
    let wrong = |expected: &str| {
        Err(Problem::new("soap-value-type")
            .arg("value", shorten(value))
            .arg("type", expected))
    };
    match &flat.kind {
        Kind::Builtin(name) => {
            if let Some((min, max)) = integer_bounds(name) {
                let Ok(number) = value.trim_start_matches('+').parse::<i128>() else {
                    return wrong(name);
                };
                if min.is_some_and(|m| number < m) || max.is_some_and(|m| number > m) {
                    return wrong(name);
                }
            } else if name == "base64Binary" {
                let compact: String = value.split_whitespace().collect();
                if STANDARD.decode(compact).is_err() {
                    return wrong(name);
                }
            } else if lexical(name).is_some_and(|p| full_match(&p, value) == Some(false)) {
                return wrong(name);
            }
        }
        Kind::List(of) => {
            for item in value.split_whitespace() {
                check_at(schemas, of, item, depth + 1)?;
            }
        }
        Kind::Union(members) => {
            if !members.is_empty()
                && members
                    .iter()
                    .all(|m| check_at(schemas, m, value, depth + 1).is_err())
            {
                return wrong("union");
            }
        }
    }
    for facets in &flat.facets {
        check_facets(&flat.kind, facets, value)?;
    }
    Ok(())
}

fn shorten(value: &str) -> String {
    let mut out: String = value.chars().take(60).collect();
    if out.len() < value.len() {
        out.push('…');
    }
    out
}

fn length(kind: &Kind, value: &str) -> usize {
    match kind {
        Kind::List(_) => value.split_whitespace().count(),
        Kind::Builtin(name) if name == "hexBinary" => value.len() / 2,
        Kind::Builtin(name) if name == "base64Binary" => STANDARD
            .decode(value.split_whitespace().collect::<String>())
            .map_or(0, |bytes| bytes.len()),
        _ => value.chars().count(),
    }
}

/// Ordre de deux valeurs : nombres, sinon texte (dates au même format).
fn compare(left: &str, right: &str) -> Option<Ordering> {
    if let (Ok(l), Ok(r)) = (left.parse::<i128>(), right.parse::<i128>()) {
        return Some(l.cmp(&r));
    }
    match (left.parse::<f64>(), right.parse::<f64>()) {
        (Ok(l), Ok(r)) => l.partial_cmp(&r),
        _ => Some(left.cmp(right)),
    }
}

fn check_facets(kind: &Kind, facets: &Facets, value: &str) -> Result<(), Problem> {
    let fail = |code: &str, expected: String| {
        Err(Problem::new(code)
            .arg("value", shorten(value))
            .arg("expected", expected))
    };
    if !facets.enumeration.is_empty()
        && !facets
            .enumeration
            .iter()
            .any(|known| normalized(kind, known) == value)
    {
        return fail(
            "soap-value-enumeration",
            shorten(&facets.enumeration.join(", ")),
        );
    }
    let patterns: Vec<bool> = facets
        .patterns
        .iter()
        .filter_map(|p| full_match(&translate(p), value))
        .collect();
    if patterns.len() == facets.patterns.len() && !patterns.is_empty() && !patterns.contains(&true)
    {
        return fail("soap-value-pattern", facets.patterns.join(" | "));
    }
    if !matches!(kind, Kind::Builtin(name) if name == "QName") {
        let count = length(kind, value);
        let min = facets.length.or(facets.min_length);
        let max = facets.length.or(facets.max_length);
        if min.is_some_and(|m| count < m) || max.is_some_and(|m| count > m) {
            return fail(
                "soap-value-length",
                format!(
                    "{}–{}",
                    min.unwrap_or(0),
                    max.map_or("∞".to_owned(), |m| m.to_string())
                ),
            );
        }
    }
    let order = |bound: &Option<String>| bound.as_ref().and_then(|b| compare(value, b));
    let outside = [
        (
            &facets.min_inclusive,
            "≥",
            [Ordering::Greater, Ordering::Equal],
        ),
        (
            &facets.max_inclusive,
            "≤",
            [Ordering::Less, Ordering::Equal],
        ),
        (&facets.min_exclusive, ">", [Ordering::Greater; 2]),
        (&facets.max_exclusive, "<", [Ordering::Less; 2]),
    ]
    .into_iter()
    .find(|(bound, _, accepted)| order(bound).is_some_and(|o| !accepted.contains(&o)));
    if let Some((Some(bound), sign, _)) = outside {
        return fail("soap-value-range", format!("{sign} {bound}"));
    }
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let fraction = fraction.trim_end_matches('0').len();
    let digits = whole
        .trim_start_matches(['+', '-'])
        .trim_start_matches('0')
        .len()
        + fraction;
    if facets.total_digits.is_some_and(|m| digits > m)
        || facets.fraction_digits.is_some_and(|m| fraction > m)
    {
        return fail(
            "soap-value-digits",
            facets
                .total_digits
                .or(facets.fraction_digits)
                .unwrap_or_default()
                .to_string(),
        );
    }
    Ok(())
}

/// Motif XSD → `regex` : `\i`, `\c`, soustraction de classes, `^` et `$` littéraux.
fn translate(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut depth = 0usize;
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('i') => out.push_str(if depth > 0 { r"\p{L}_:" } else { r"[\p{L}_:]" }),
                Some('c') => out.push_str(if depth > 0 {
                    r"\p{L}\p{N}._:\-"
                } else {
                    r"[\p{L}\p{N}._:\-]"
                }),
                Some('I') => out.push_str(r"[^\p{L}_:]"),
                Some('C') => out.push_str(r"[^\p{L}\p{N}._:\-]"),
                Some(next) => {
                    out.push('\\');
                    out.push(next);
                }
                None => out.push_str(r"\\"),
            },
            '-' if depth > 0 && chars.peek() == Some(&'[') => out.push_str("--"),
            '[' => {
                depth += 1;
                out.push('[');
                if chars.peek() == Some(&'^') {
                    out.extend(chars.next());
                }
            }
            ']' if depth > 0 => {
                depth -= 1;
                out.push(']');
            }
            '^' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '&' | '~' if depth > 0 => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Valeur d'exemple : la première des candidates que le type accepte.
pub(crate) fn sample(schemas: &Schemas, ty: &TypeRef) -> String {
    sample_at(schemas, ty, 0)
}

fn sample_at(schemas: &Schemas, ty: &TypeRef, depth: usize) -> String {
    let flat = flatten(schemas, ty);
    let base = match &flat.kind {
        Kind::Builtin(name) => builtin(name).to_owned(),
        Kind::List(of) if depth < 8 => sample_at(schemas, of, depth + 1),
        Kind::Union(members) if depth < 8 => members
            .first()
            .map(|m| sample_at(schemas, m, depth + 1))
            .unwrap_or_default(),
        _ => String::new(),
    };
    let mut candidates: Vec<String> = flat
        .facets
        .iter()
        .flat_map(|f| f.enumeration.iter().cloned())
        .collect();
    candidates.push(base.clone());
    for facets in &flat.facets {
        for pattern in &facets.patterns {
            let Ok(hir) = regex_syntax::parse(&translate(pattern)) else {
                continue;
            };
            for extra in [0, 1, 2, 4, 8, 16, 32] {
                let mut text = String::new();
                generate(&hir, extra, &mut text);
                candidates.push(text);
            }
        }
        for bound in [&facets.min_inclusive, &facets.max_inclusive] {
            candidates.extend(bound.clone());
        }
        for (bound, step) in [(&facets.min_exclusive, 1.0), (&facets.max_exclusive, -1.0)] {
            if let Some(number) = bound.as_ref().and_then(|b| b.parse::<f64>().ok()) {
                candidates.push((number + step).to_string());
                candidates.push((number + step / 100.0).to_string());
            }
        }
        for count in [facets.length, facets.min_length, facets.max_length]
            .into_iter()
            .flatten()
            .filter(|n| *n <= 4096)
        {
            candidates.push(sized(&flat.kind, &base, count));
        }
    }
    candidates.push("0".to_owned());
    candidates
        .iter()
        .find(|c| check(schemas, ty, c).is_ok())
        .unwrap_or(&base)
        .clone()
}

/// Valeur de `base` ramenée à `count` caractères, octets ou éléments.
fn sized(kind: &Kind, base: &str, count: usize) -> String {
    match kind {
        Kind::Builtin(name) if name == "hexBinary" => "00".repeat(count),
        Kind::Builtin(name) if name == "base64Binary" => STANDARD.encode(vec![0u8; count]),
        Kind::List(_) => vec![base; count].join(" "),
        _ => {
            let fill = if base.is_empty() { "a" } else { base };
            fill.chars().cycle().take(count).collect()
        }
    }
}

fn builtin(name: &str) -> &'static str {
    match name {
        "boolean" => "true",
        "decimal" | "float" | "double" => "1.5",
        "negativeInteger" | "nonPositiveInteger" => "-1",
        "dateTime" => "2026-01-15T09:30:00Z",
        "date" => "2026-01-15",
        "time" => "09:30:00",
        "gYear" => "2026",
        "gYearMonth" => "2026-01",
        "gMonth" => "--01",
        "gMonthDay" => "--01-15",
        "gDay" => "---15",
        "duration" => "P1D",
        "hexBinary" => "75666574",
        "base64Binary" => "dWZldGNo",
        "anyURI" => "https://example.com",
        "language" => "en",
        "ID" | "IDREF" | "NCName" | "Name" | "NMTOKEN" | "QName" | "ENTITY" => "name",
        name if integer_bounds(name).is_some() => "1",
        _ => "string",
    }
}

/// Texte le plus simple que le motif accepte ; `extra` tours de plus par répétition.
fn generate(hir: &Hir, extra: u32, out: &mut String) {
    if out.len() > 4096 {
        return;
    }
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => {}
        HirKind::Literal(literal) => out.push_str(&String::from_utf8_lossy(&literal.0)),
        HirKind::Class(Class::Unicode(class)) => {
            let holds = |c: char| {
                class
                    .ranges()
                    .iter()
                    .any(|r| r.start() <= c && c <= r.end())
            };
            let chosen = ['a', 'A', '1', '0', '-', ' ']
                .into_iter()
                .find(|c| holds(*c))
                .or_else(|| ('!'..='~').find(|c| holds(*c)))
                .or_else(|| class.ranges().first().map(|r| r.start()));
            out.extend(chosen);
        }
        HirKind::Class(Class::Bytes(class)) => {
            out.extend(class.ranges().first().map(|r| char::from(r.start())));
        }
        HirKind::Repetition(repetition) => {
            let wanted = repetition.min.saturating_add(extra);
            for _ in 0..repetition
                .max
                .map_or(wanted, |max| wanted.min(max))
                .min(4096)
            {
                generate(&repetition.sub, extra, out);
            }
        }
        HirKind::Capture(capture) => generate(&capture.sub, extra, out),
        HirKind::Concat(parts) => parts.iter().for_each(|p| generate(p, extra, out)),
        HirKind::Alternation(parts) => {
            if let Some(first) = parts.first() {
                generate(first, extra, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    fn schemas(body: &str) -> Schemas {
        let text = format!(
            "<xs:schema xmlns:xs=\"{XSD}\" xmlns=\"urn:t\" targetNamespace=\"urn:t\">{body}</xs:schema>"
        );
        let mut schemas = Schemas::default();
        schemas.add(&xml::parse(&text).unwrap(), None);
        schemas
    }

    fn named(name: &str) -> TypeRef {
        TypeRef::Named(QName::new("urn:t", name))
    }

    #[test]
    fn samples_respect_their_facets() {
        let restriction = |name: &str, base: &str, facets: &str| {
            format!(
                "<xs:simpleType name=\"{name}\"><xs:restriction base=\"xs:{base}\">{facets}</xs:restriction></xs:simpleType>"
            )
        };
        let all = [
            restriction("color", "string", "<xs:enumeration value=\"RED\"/>"),
            restriction(
                "guid",
                "string",
                "<xs:pattern value=\"[\\da-fA-F]{8}-[\\da-fA-F]{4}\"/>",
            ),
            restriction(
                "id",
                "string",
                "<xs:pattern value=\"[a-z-[aeiou]]+\"/><xs:minLength value=\"5\"/>",
            ),
            restriction(
                "name",
                "string",
                "<xs:pattern value=\"\\i\\c*\"/><xs:maxLength value=\"3\"/>",
            ),
            restriction("short", "string", "<xs:maxLength value=\"2\"/>"),
            restriction(
                "percent",
                "int",
                "<xs:minInclusive value=\"10\"/><xs:maxInclusive value=\"20\"/>",
            ),
            restriction("above", "decimal", "<xs:minExclusive value=\"99.5\"/>"),
            restriction("hash", "hexBinary", "<xs:length value=\"20\"/>"),
            restriction(
                "price",
                "decimal",
                "<xs:totalDigits value=\"3\"/><xs:fractionDigits value=\"0\"/>",
            ),
        ];
        let schemas = schemas(&all.concat());
        for name in [
            "color", "guid", "id", "name", "short", "percent", "above", "hash", "price",
        ] {
            let value = sample(&schemas, &named(name));
            assert!(
                check(&schemas, &named(name), &value).is_ok(),
                "{name}: {value}"
            );
        }
        assert_eq!(sample(&schemas, &named("color")), "RED");
        let code = |name: &str, value: &str| check(&schemas, &named(name), value).unwrap_err().code;
        assert_eq!(code("color", "BLUE"), "soap-value-enumeration");
        assert_eq!(code("percent", "21"), "soap-value-range");
        assert_eq!(code("percent", "x"), "soap-value-type");
        assert_eq!(code("short", "abc"), "soap-value-length");
        assert_eq!(code("id", "aeiou"), "soap-value-pattern");
        assert!(check(&schemas, &named("percent"), "{{n}}").is_ok());
    }
}
