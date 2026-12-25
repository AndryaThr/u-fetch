//! YAML du format disque : lecture d'un **sous-ensemble strict** et émetteur
//! **canonique** (plan 03, §3).
//!
//! - Lecture : pas d'ancres, d'alias, de tags, ni de documents multiples ;
//!   clés uniques ; scalaires non typés (le schéma décide, voir `uf_model::record`).
//! - Écriture : indentation de 2 espaces, LF, retour à la ligne final ; chaînes
//!   multilignes en bloc littéral `|` ; chaînes simples sans guillemets si c'est
//!   sans ambiguïté, sinon entre guillemets doubles.
//! - Les lignes de commentaire en tête de fichier (`# yaml-language-server: …`)
//!   sont conservées ; les autres commentaires ne le sont pas.

use std::collections::HashMap;

use saphyr_parser::{Event, Parser, ScalarStyle, ScanError, Span};
use uf_model::CoreError;
use uf_model::node::{Map, Node, Scalar};

/// Document lu : en-tête de commentaires et racine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// Lignes de commentaire initiales, avec leurs retours à la ligne.
    pub header: String,
    pub root: Node,
}

fn syntax(err: &ScanError) -> CoreError {
    CoreError::new("yaml-syntax")
        .arg("line", err.marker().line())
        .arg("column", err.marker().col() + 1)
        .arg("message", err.info())
}

fn unsupported(feature: &str, span: &Span) -> CoreError {
    CoreError::new("yaml-unsupported")
        .arg("feature", feature)
        .arg("line", span.start.line())
}

/// Lit un document du sous-ensemble strict.
pub fn parse(text: &str) -> Result<Document, CoreError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let header_len = text
        .split_inclusive('\n')
        // `\r` est aussi un saut de ligne YAML : une telle ligne n'est pas un simple commentaire.
        .take_while(|line| line.starts_with('#') && !line.contains('\r'))
        .map(str::len)
        .sum();
    let header = text[..header_len].to_owned();

    let mut events = Parser::new_from_str(text);
    let mut next = || -> Result<(Event<'_>, Span), CoreError> {
        match events.next() {
            Some(Ok(event)) => Ok(event),
            Some(Err(err)) => Err(syntax(&err)),
            None => Err(CoreError::new("yaml-empty")),
        }
    };

    let mut root = None;
    loop {
        let (event, span) = next()?;
        match event {
            Event::StreamStart | Event::DocumentEnd | Event::Nothing => {}
            Event::DocumentStart(_) if root.is_some() => {
                return Err(unsupported("multi-document", &span));
            }
            Event::DocumentStart(_) => root = Some(node(&mut next)?),
            Event::StreamEnd => break,
            _ => return Err(unsupported("structure", &span)),
        }
    }
    match root {
        Some(root) => Ok(Document { header, root }),
        None => Err(CoreError::new("yaml-empty")),
    }
}

/// Ligne et colonne (depuis 1) de chaque valeur, par pointeur JSON : celles de la
/// clé dans un objet, de l'élément dans une liste. S'arrête à la première erreur
/// de syntaxe. Un JSON se lit aussi.
pub fn positions(text: &str) -> HashMap<String, (usize, usize)> {
    fn value(
        events: &mut dyn Iterator<Item = (Event<'_>, Span)>,
        event: &Event<'_>,
        path: &str,
        out: &mut HashMap<String, (usize, usize)>,
    ) -> Option<()> {
        let at = |span: &Span| (span.start.line(), span.start.col() + 1);
        match event {
            Event::MappingStart(..) => loop {
                let (key, span) = events.next()?;
                let name = match key {
                    Event::MappingEnd => return Some(()),
                    Event::Scalar(text, ..) => text.replace('~', "~0").replace('/', "~1"),
                    _ => return None,
                };
                let child = format!("{path}/{name}");
                out.entry(child.clone()).or_insert(at(&span));
                let (event, _) = events.next()?;
                value(events, &event, &child, out)?;
            },
            Event::SequenceStart(..) => {
                for index in 0.. {
                    let (event, span) = events.next()?;
                    if matches!(event, Event::SequenceEnd) {
                        break;
                    }
                    let child = format!("{path}/{index}");
                    out.insert(child.clone(), at(&span));
                    value(events, &event, &child, out)?;
                }
                Some(())
            }
            _ => Some(()),
        }
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = HashMap::from([(String::new(), (1, 1))]);
    let mut events = Parser::new_from_str(text)
        .map_while(Result::ok)
        .skip_while(|(event, _)| {
            matches!(
                event,
                Event::StreamStart | Event::DocumentStart(_) | Event::Nothing
            )
        });
    if let Some((event, _)) = events.next() {
        value(&mut events, &event, "", &mut out);
    }
    out
}

/// Ligne (depuis 1) de chaque clé du premier niveau. Un JSON se lit aussi.
pub fn key_lines(text: &str) -> Vec<(String, usize)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut depth = 0usize;
    let mut is_key = true;
    let mut lines = Vec::new();
    for (event, span) in Parser::new_from_str(text).map_while(Result::ok) {
        match event {
            Event::MappingStart(..) | Event::SequenceStart(..) => depth += 1,
            Event::MappingEnd | Event::SequenceEnd => {
                depth = depth.saturating_sub(1);
                // La valeur qui se termine laisse la place à la clé suivante.
                is_key |= depth == 1;
            }
            Event::Scalar(name, ..) if depth == 1 => {
                if is_key {
                    lines.push((name.into_owned(), span.start.line()));
                }
                is_key = !is_key;
            }
            _ => {}
        }
    }
    lines
}

fn node<'a>(
    next: &mut impl FnMut() -> Result<(Event<'a>, Span), CoreError>,
) -> Result<Node, CoreError> {
    let (event, span) = next()?;
    value(event, span, next)
}

fn value<'a>(
    event: Event<'a>,
    span: Span,
    next: &mut impl FnMut() -> Result<(Event<'a>, Span), CoreError>,
) -> Result<Node, CoreError> {
    match event {
        Event::Alias(_) => Err(unsupported("alias", &span)),
        Event::Scalar(_, _, anchor, _)
        | Event::SequenceStart(anchor, _)
        | Event::MappingStart(anchor, _)
            if anchor != 0 =>
        {
            Err(unsupported("anchor", &span))
        }
        Event::Scalar(_, _, _, Some(_))
        | Event::SequenceStart(_, Some(_))
        | Event::MappingStart(_, Some(_)) => Err(unsupported("tag", &span)),
        Event::Scalar(text, style, _, None) => Ok(Node::Scalar(Scalar {
            text: text.into_owned(),
            plain: style == ScalarStyle::Plain,
        })),
        Event::SequenceStart(..) => {
            let mut items = Vec::new();
            loop {
                let (event, span) = next()?;
                if matches!(event, Event::SequenceEnd) {
                    return Ok(Node::Seq(items));
                }
                items.push(value(event, span, next)?);
            }
        }
        Event::MappingStart(..) => {
            let mut map = Map::new();
            loop {
                let (event, span) = next()?;
                let key = match event {
                    Event::MappingEnd => return Ok(Node::Map(map)),
                    event => match value(event, span, next)? {
                        Node::Scalar(s) => s.text,
                        _ => return Err(unsupported("complex-key", &span)),
                    },
                };
                if map.get(&key).is_some() {
                    return Err(CoreError::new("yaml-duplicate-key")
                        .arg("key", key)
                        .arg("line", span.start.line()));
                }
                let child = node(next)?;
                map.push(key, child);
            }
        }
        _ => Err(unsupported("structure", &span)),
    }
}

/// Émet un document en forme canonique.
pub fn emit(doc: &Document) -> String {
    let mut out = doc.header.clone();
    match &doc.root {
        Node::Map(map) if !map.is_empty() => emit_map(map, 0, false, &mut out),
        Node::Seq(items) if !items.is_empty() => emit_seq(items, 0, &mut out),
        other => {
            emit_inline_or_block(other, 0, &mut out);
        }
    }
    out
}

fn indent(out: &mut String, n: usize) {
    out.extend(std::iter::repeat_n(' ', n));
}

/// `first_inline` : la première clé suit un `- ` déjà écrit.
fn emit_map(map: &Map, level: usize, first_inline: bool, out: &mut String) {
    for (i, (key, value)) in map.0.iter().enumerate() {
        if !(first_inline && i == 0) {
            indent(out, level);
        }
        out.push_str(&quote_key(key));
        out.push(':');
        emit_value(value, level, out);
    }
}

/// Écrit la valeur qui suit `clé:` ou `-`, retour à la ligne compris.
fn emit_value(value: &Node, level: usize, out: &mut String) {
    match value {
        Node::Map(map) if !map.is_empty() => {
            out.push('\n');
            emit_map(map, level + 2, false, out);
        }
        Node::Seq(items) if !items.is_empty() => {
            out.push('\n');
            emit_seq(items, level + 2, out);
        }
        other => {
            out.push(' ');
            emit_inline_or_block(other, level, out);
        }
    }
}

fn emit_seq(items: &[Node], level: usize, out: &mut String) {
    for item in items {
        indent(out, level);
        out.push('-');
        match item {
            Node::Map(map) if !map.is_empty() => {
                out.push(' ');
                emit_map(map, level + 2, true, out);
            }
            other => emit_value(other, level, out),
        }
    }
}

/// Scalaire, `[]`, `{}` ou bloc littéral ; `level` est l'indentation du parent.
fn emit_inline_or_block(node: &Node, level: usize, out: &mut String) {
    match node {
        Node::Map(_) => out.push_str("{}\n"),
        Node::Seq(_) => out.push_str("[]\n"),
        Node::Scalar(s) if s.plain && plain_safe(&s.text) => {
            out.push_str(&s.text);
            out.push('\n');
        }
        Node::Scalar(s) => {
            if let Some(block) = literal_block(&s.text, level) {
                out.push_str(&block);
            } else {
                out.push_str(&quote(&s.text));
                out.push('\n');
            }
        }
    }
}

/// Caractère qui ne se relit qu'échappé, entre guillemets.
fn escaped(c: char) -> bool {
    c.is_control() || matches!(c, '\u{feff}' | '\u{2028}' | '\u{2029}')
}

/// Bloc littéral `|` pour une chaîne multiligne représentable, sinon `None`.
fn literal_block(text: &str, level: usize) -> Option<String> {
    if !text.contains('\n')
        || text.trim().is_empty()
        || text
            .chars()
            .any(|c| (c.is_control() || c == '\u{feff}') && c != '\n' && c != '\t')
        || text.starts_with('\n')
    {
        return None;
    }
    let trailing = text.len() - text.trim_end_matches('\n').len();
    let chomp = match trailing {
        0 => "-",
        1 => "",
        _ => "+",
    };
    let first = text.lines().find(|l| !l.is_empty()).unwrap_or("");
    let indicator = if first.starts_with(' ') { "2" } else { "" };
    let mut out = format!("|{indicator}{chomp}\n");
    let body = text.strip_suffix('\n').unwrap_or(text);
    for line in body.split('\n') {
        if !line.is_empty() {
            indent(&mut out, level + 2);
            out.push_str(line);
        }
        out.push('\n');
    }
    Some(out)
}

fn quote_key(key: &str) -> String {
    if needs_quotes(key) || key.contains('\n') {
        quote_double(key)
    } else {
        key.to_owned()
    }
}

/// Chaîne sur une ligne : nue si c'est sans ambiguïté, sinon entre guillemets.
fn quote(text: &str) -> String {
    if needs_quotes(text) {
        quote_double(text)
    } else {
        text.to_owned()
    }
}

fn quote_double(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            c if escaped(c) => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Vrai si le texte se relit tel quel comme scalaire nu en contexte bloc
/// (`-5` oui ; `|x`, `a: b` non). Un scalaire nu lu dans un contexte de flux
/// (`{a: |x}`) peut ne pas l'être : il est alors réémis entre guillemets.
pub fn plain_safe(text: &str) -> bool {
    let Some(first) = text.chars().next() else {
        return false;
    };
    // En début de ligne, `---` et `...` séparent des documents.
    let marker = ["---", "..."]
        .iter()
        .filter_map(|marker| text.strip_prefix(marker))
        .any(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
    let dash_ok = first == '-' && text[1..].starts_with(|c: char| !c.is_whitespace());
    text == text.trim()
        && !marker
        && (dash_ok || !"-?:,[]{}#&*!|>'\"%@`".contains(first))
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.ends_with(':')
        && !text.chars().any(escaped)
}

/// Vrai si la chaîne ne peut pas s'écrire nue sans changer de sens ou de type.
pub(crate) fn needs_quotes(text: &str) -> bool {
    let Some(first) = text.chars().next() else {
        return true;
    };
    if !plain_safe(text) || first == '-' {
        return true;
    }
    const RESERVED: &[&str] = &[
        "~", "null", "true", "false", "yes", "no", "on", "off", "y", "n", ".inf", "-.inf", "+.inf",
        ".nan",
    ];
    if RESERVED.contains(&text.to_ascii_lowercase().as_str()) {
        return true;
    }
    // Nombres, dates, sexagésimaux… : prudence, on met des guillemets.
    let numeric_start = first.is_ascii_digit()
        || (matches!(first, '+' | '.')
            && text[1..].starts_with(|c: char| c.is_ascii_digit() || c == '.'));
    numeric_start
        && text
            .chars()
            .all(|c| "0123456789abcdefABCDEFxXoObB.eE+-_:".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(text: &str) {
        let doc = parse(text).unwrap();
        assert_eq!(emit(&doc), text);
    }

    #[test]
    fn positions_cover_yaml_and_json() {
        let yaml = "# x\na: 1\nb:\n  c/d: 2\n  e:\n    - f\n    - g: 1\n";
        let at = positions(yaml);
        let want = [
            ("/a", (2, 1)),
            ("/b/c~1d", (4, 3)),
            ("/b/e/0", (6, 7)),
            ("/b/e/1/g", (7, 7)),
        ];
        for (path, place) in want {
            assert_eq!(at.get(path), Some(&place), "{path}");
        }
        let json = positions("{\n  \"a\": [1,\n    {\"b\": 2}]\n}");
        assert_eq!(json["/a/1/b"], (3, 6));
        // Une faute plus loin ne retire pas ce qui précède.
        assert_eq!(positions("a: 1\nb: [1\n")["/a"], (1, 1));
        assert_eq!(positions("").len(), 1);
    }

    #[test]
    fn key_lines_cover_yaml_and_json() {
        let keys = |text: &str| key_lines(text);
        let yaml = "# x\na: 1\nb:\n  c: 2\n  d: [1, 2]\ne:\n  - f\ng: h\n";
        let want = [("a", 2), ("b", 3), ("e", 6), ("g", 8)].map(|(k, l)| (k.to_owned(), l));
        assert_eq!(keys(yaml), want);
        let json = "{\n  \"a\": {\"b\": 1},\n  \"c\": [\n    1\n  ],\n  \"d\": 2\n}";
        let want = [("a", 2), ("c", 3), ("d", 6)].map(|(k, l)| (k.to_owned(), l));
        assert_eq!(keys(json), want);
    }

    #[test]
    fn canonical_documents_roundtrip_byte_for_byte() {
        roundtrip("a: 1\nb: texte simple\nc: \"{{baseUrl}}/x\"\nd: \"true\"\n");
        roundtrip("list:\n  - name: a\n    value: b\n  - name: c\nempty: []\nnone: {}\n");
        roundtrip("script: |\n  ligne 1\n\n    indentée\nfin: x\n");
        roundtrip("keep: |+\n  a\n\n\nstrip: |-\n  a\n  b\n");
        roundtrip("lead: |2\n    indentée\n  puis\n");
        roundtrip("# yaml-language-server: $schema=x.json\na: b\n");
        assert_eq!(parse("# a\rb: 1\n").unwrap().header, "");
        roundtrip("nested:\n  deep:\n    -\n      - x\n      - y\n    - z\n");
        roundtrip("- path: /a\n  tags:\n    - x\n- path: /b\n");
        roundtrip("seq:\n  - |\n    bloc\n    dans liste\n  - k: |-\n      a\n      b\n    l: m\n");
    }

    #[test]
    fn quotes_ambiguous_strings() {
        for (text, out) in [
            ("no", "\"no\""),
            ("42", "\"42\""),
            ("1.2.3", "\"1.2.3\""),
            ("2024-01-01", "\"2024-01-01\""),
            ("", "\"\""),
            (" x", "\" x\""),
            ("a: b", "\"a: b\""),
            ("- x", "\"- x\""),
            ("tab\tch", "\"tab\\tch\""),
            ("say \"hi\"", "say \"hi\""),
            ("200 OK", "200 OK"),
            ("... x", "\"... x\""),
            ("...", "\"...\""),
            ("...suite", "...suite"),
            ("application/json", "application/json"),
            ("Get user", "Get user"),
        ] {
            assert_eq!(quote(text), out, "{text:?}");
        }
    }

    /// Trouvé par fuzzing : une clé ou un document fait d'un seul texte est écrit en
    /// début de ligne, où ces suites séparent des documents.
    #[test]
    fn document_markers_are_quoted() {
        for text in [" ---\nab\n", "\"... a\": 1\n", "\"---\": 1\n"] {
            let doc = parse(text).unwrap();
            let again = parse(&emit(&doc)).unwrap();
            assert_eq!(emit(&again), emit(&doc), "{text:?}");
            assert!(emit(&doc).starts_with('"'), "{text:?}");
        }
    }

    #[test]
    fn emitted_strings_read_back_identically() {
        let cases = [
            "no",
            "",
            " x ",
            "a\nb",
            "a\nb\n",
            "a\n\n",
            "\nx",
            "  x\ny",
            "\r\n",
            "é\u{1}",
            "#x",
            "x #y",
            "a\\b",
            "\"q\"",
            "'s'",
            "~",
            "1e3",
            "0x1F",
            ".5",
            "a:b",
            "[x]",
            "a\nb\u{feff}c",
            "a\nb\u{2028}c",
        ];
        for text in cases {
            let mut map = Map::new();
            map.push("k", Node::string(text));
            let out = emit(&Document {
                header: String::new(),
                root: Node::Map(map),
            });
            let back = parse(&out).unwrap();
            let Node::Map(m) = back.root else { panic!() };
            let Some(Node::Scalar(s)) = m.get("k") else {
                panic!()
            };
            assert_eq!(s.text, text, "via {out:?}");
        }
    }

    #[test]
    fn rejects_the_unsupported_subset() {
        let code = |t: &str| parse(t).unwrap_err().code;
        assert_eq!(code("a: &x 1\nb: *x\n"), "yaml-unsupported");
        assert_eq!(code("a: !!str 1\n"), "yaml-unsupported");
        assert_eq!(code("a: 1\n---\nb: 2\n"), "yaml-unsupported");
        assert_eq!(code("a: 1\na: 2\n"), "yaml-duplicate-key");
        assert_eq!(code("? [a]\n: 1\n"), "yaml-unsupported");
        assert_eq!(code("a: [\n"), "yaml-syntax");
        assert_eq!(code(""), "yaml-empty");
        let err = parse("a: 1\n  b: 2\n").unwrap_err();
        assert_eq!(err.code, "yaml-syntax");
        assert!(err.args.contains_key("line"));
    }
}
