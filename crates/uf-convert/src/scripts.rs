//! Conversion de scripts entre dialectes (plan 35) : `pm` ↔ `insomnia`, `bru`,
//! `jetbrains`. L'arbre syntaxique (oxc) dit quoi remplacer ; seules ces parties
//! du texte changent, la mise en forme et les commentaires restent. `pm` sert de
//! pivot. Ce qui n'a pas d'équivalent reste intact et part dans les remarques.

use std::collections::{BTreeMap, HashSet};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, BindingProperty, CallExpression, Expression,
    IdentifierReference, ObjectProperty, StaticMemberExpression,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::{ParseOptions, Parser};
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::{GetSpan, SourceType, Span};
use uf_model::collection::Scripts;
use uf_model::node::Map;

use crate::ir::{Note, Report};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Pm,
    Insomnia,
    Bru,
    Jetbrains,
}

impl Dialect {
    /// Nom écrit dans `scripts.dialect` ; un nom inconnu n'est pas convertible.
    pub fn parse(name: Option<&str>) -> Option<Self> {
        Some(match name {
            None | Some("pm") => Self::Pm,
            Some("insomnia") => Self::Insomnia,
            Some("bru") => Self::Bru,
            Some("jetbrains") => Self::Jetbrains,
            Some(_) => return None,
        })
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Pm => "pm",
            Self::Insomnia => "insomnia",
            Self::Bru => "bru",
            Self::Jetbrains => "jetbrains",
        }
    }

    /// Noms globaux propres au dialecte.
    fn globals(self) -> &'static [&'static str] {
        match self {
            Self::Pm => &[
                "pm",
                "postman",
                "tests",
                "responseBody",
                "responseCode",
                "responseHeaders",
                "responseTime",
                "responseCookies",
            ],
            Self::Insomnia => &["insomnia"],
            Self::Bru => &["bru", "req", "res", "test", "expect", "assert"],
            Self::Jetbrains => &["client", "request", "response"],
        }
    }
}

/// `pm`, `bru`, `jetbrains` ; vide : pas d'équivalent. `x()` : appel, dont les
/// arguments sont gardés. `$` : place de l'unique argument (cible seulement). À la lecture, la
/// première ligne qui correspond l'emporte.
const RULES: &[[&str; 3]] = &[
    ["pm.test()", "test()", "client.test()"],
    ["pm.expect()", "expect()", ""],
    ["pm.expect($).to.be.ok", "", "client.assert()"],
    [
        "pm.globals.get()",
        "bru.getGlobalEnvVar()",
        "client.global.get()",
    ],
    [
        "pm.globals.set()",
        "bru.setGlobalEnvVar()",
        "client.global.set()",
    ],
    ["pm.globals.unset()", "", "client.global.clear()"],
    ["pm.globals.clear()", "", "client.global.clearAll()"],
    [
        "pm.environment.get()",
        "bru.getEnvVar()",
        "request.environment.get()",
    ],
    [
        "pm.environment.set()",
        "bru.setEnvVar()",
        "client.global.set()",
    ],
    [
        "pm.environment.unset()",
        "bru.deleteEnvVar()",
        "client.global.clear()",
    ],
    ["pm.environment.has()", "bru.hasEnvVar()", ""],
    ["pm.environment.name", "bru.getEnvName()", ""],
    [
        "pm.collectionVariables.get()",
        "bru.getVar()",
        "client.global.get()",
    ],
    [
        "pm.collectionVariables.set()",
        "bru.setVar()",
        "client.global.set()",
    ],
    [
        "pm.collectionVariables.unset()",
        "bru.deleteVar()",
        "client.global.clear()",
    ],
    ["pm.collectionVariables.has()", "bru.hasVar()", ""],
    ["pm.collectionVariables.get()", "bru.getCollectionVar()", ""],
    [
        "pm.variables.get()",
        "bru.getVar()",
        "request.variables.get()",
    ],
    [
        "pm.variables.set()",
        "bru.setVar()",
        "request.variables.set()",
    ],
    ["pm.variables.has()", "bru.hasVar()", ""],
    ["pm.variables.get()", "bru.getRequestVar()", ""],
    ["pm.variables.replaceIn()", "bru.interpolate()", ""],
    ["pm.response.json()", "res.getBody()", "response.body"],
    ["pm.response.json()", "res.body", ""],
    ["pm.response.code", "res.getStatus()", "response.status"],
    ["pm.response.code", "res.status", ""],
    ["pm.response.status", "res.getStatusText()", ""],
    ["pm.response.status", "res.statusText", ""],
    ["pm.response.responseTime", "res.getResponseTime()", ""],
    ["pm.response.responseTime", "res.responseTime", ""],
    [
        "pm.response.headers.get()",
        "res.getHeader()",
        "response.headers.valueOf()",
    ],
    [
        "pm.response.to.have.status()",
        "expect(res.getStatus()).to.equal($)",
        "client.assert(response.status === $)",
    ],
    [
        "pm.response.to.have.header()",
        "expect(res.getHeader($)).to.not.equal(undefined)",
        "client.assert(response.headers.valueOf($) !== null)",
    ],
    [
        "pm.request.url.toString()",
        "req.getUrl()",
        "request.url.tryGetSubstituted()",
    ],
    ["pm.request.url.update()", "req.setUrl()", ""],
    ["pm.request.method", "req.getMethod()", "request.method"],
    ["pm.request.headers.get()", "req.getHeader()", ""],
    ["pm.request.headers.remove()", "req.deleteHeader()", ""],
    ["pm.info.requestName", "req.getName()", ""],
    [
        "pm.execution.setNextRequest()",
        "bru.runner.setNextRequest()",
        "",
    ],
    ["pm.execution.setNextRequest()", "bru.setNextRequest()", ""],
    ["pm.execution.skipRequest()", "bru.runner.skipRequest()", ""],
    ["console.log()", "", "client.log()"],
    // API héritée de Postman, jamais produite.
    [
        "postman.setNextRequest()",
        "bru.runner.setNextRequest()",
        "",
    ],
    [
        "postman.setEnvironmentVariable()",
        "bru.setEnvVar()",
        "client.global.set()",
    ],
    [
        "postman.getEnvironmentVariable()",
        "bru.getEnvVar()",
        "client.global.get()",
    ],
    [
        "postman.clearEnvironmentVariable()",
        "bru.deleteEnvVar()",
        "client.global.clear()",
    ],
    [
        "postman.setGlobalVariable()",
        "bru.setGlobalEnvVar()",
        "client.global.set()",
    ],
    [
        "postman.getGlobalVariable()",
        "bru.getGlobalEnvVar()",
        "client.global.get()",
    ],
    ["postman.clearGlobalVariable()", "", "client.global.clear()"],
    [
        "postman.getResponseHeader()",
        "res.getHeader()",
        "response.headers.valueOf()",
    ],
    ["responseCode.code", "res.getStatus()", "response.status"],
    ["responseTime", "res.getResponseTime()", ""],
];

/// Script converti et ce qui n'a pas pu l'être (`extrait`, ligne depuis 1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Converted {
    pub code: String,
    pub notes: Vec<Untranslated>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untranslated {
    /// Expression laissée telle quelle ; vide : le script n'a pas pu être lu.
    pub expression: String,
    pub line: u32,
}

/// Convertit `code`. Une erreur de syntaxe laisse tout le script intact.
pub fn convert(code: &str, from: Dialect, to: Dialect) -> Converted {
    if from == to || code.trim().is_empty() {
        return Converted {
            code: code.to_owned(),
            notes: Vec::new(),
        };
    }
    let mut code = code.to_owned();
    let mut notes: Vec<Untranslated> = Vec::new();
    let steps = [(from, Dialect::Pm), (Dialect::Pm, to)];
    for (from, to) in steps.into_iter().filter(|(a, b)| a != b) {
        match step(&code, from, to) {
            Ok(done) => {
                code = done.code;
                notes.extend(done.notes);
            }
            Err(line) => {
                notes.push(Untranslated {
                    expression: String::new(),
                    line,
                });
                break;
            }
        }
    }
    notes.dedup();
    Converted { code, notes }
}

/// Scripts d'un élément dans le dialecte `to` ; ce qui n'est pas traduit va au
/// rapport.
pub fn convert_scripts(
    scripts: &Scripts,
    to: Dialect,
    location: &str,
    report: &mut Report,
) -> Scripts {
    let Some(from) = Dialect::parse(scripts.dialect.as_deref()) else {
        report
            .approximations
            .push(Note::new(location, "script-unread").arg("line", "1"));
        return scripts.clone();
    };
    let mut one = |code: &Option<String>| {
        let done = convert(code.as_deref()?, from, to);
        for note in done.notes {
            let line = note.line.to_string();
            report.approximations.push(if note.expression.is_empty() {
                Note::new(location, "script-unread").arg("line", line)
            } else {
                Note::new(location, "script-untranslated")
                    .arg("code", note.expression)
                    .arg("line", line)
            });
        }
        Some(done.code)
    };
    Scripts {
        pre_request: one(&scripts.pre_request),
        post_response: one(&scripts.post_response),
        dialect: (to != Dialect::Pm).then(|| to.code().to_owned()),
        extra: Map::new(),
    }
}

fn column(dialect: Dialect) -> usize {
    match dialect {
        Dialect::Pm | Dialect::Insomnia => 0,
        Dialect::Bru => 1,
        Dialect::Jetbrains => 2,
    }
}

fn line_at(code: &str, offset: u32) -> u32 {
    let before = &code.as_bytes()[..(offset as usize).min(code.len())];
    u32::try_from(before.iter().filter(|b| **b == b'\n').count()).unwrap_or(u32::MAX - 1) + 1
}

fn step(code: &str, from: Dialect, to: Dialect) -> Result<Converted, u32> {
    let allocator = Allocator::default();
    let options = ParseOptions {
        allow_return_outside_function: true,
        ..ParseOptions::default()
    };
    // Module : un script de requête peut utiliser `await` au premier niveau.
    let parsed = Parser::new(&allocator, code, SourceType::mjs())
        .with_options(options)
        .parse();
    if let Some(error) = parsed.diagnostics.first() {
        let offset = error.labels.first().map_or(0, |label| label.offset());
        return Err(line_at(code, offset));
    }
    let semantic = SemanticBuilder::new().build(&parsed.program).semantic;
    let scoping = semantic.scoping();
    let mut visitor = Rewriter {
        code,
        scoping,
        from,
        to,
        edits: Vec::new(),
        notes: Vec::new(),
        renames: renames(scoping, to),
        shorthand: HashSet::new(),
    };
    visitor.visit_program(&parsed.program);
    let Rewriter {
        mut edits, notes, ..
    } = visitor;
    edits.sort_by_key(|(span, _)| (span.start, span.end));
    let mut out = String::with_capacity(code.len());
    let mut at = 0;
    for (span, text) in &edits {
        // Deux remplacements ne se chevauchent jamais ; par prudence, le premier gagne.
        if (span.start as usize) < at {
            continue;
        }
        out.push_str(&code[at..span.start as usize]);
        out.push_str(text);
        at = span.end as usize;
    }
    out.push_str(&code[at..]);
    Ok(Converted { code: out, notes })
}

/// Variables du script qui masqueraient un nom global de la cible
/// (`const res = …` devant `res.getBody()`).
fn renames(scoping: &Scoping, to: Dialect) -> BTreeMap<String, String> {
    let names: HashSet<&str> = scoping.symbol_names().collect();
    to.globals()
        .iter()
        .filter(|name| names.contains(**name))
        .map(|name| {
            let mut new = format!("{name}_");
            while names.contains(new.as_str()) {
                new.push('_');
            }
            ((*name).to_owned(), new)
        })
        .collect()
}

struct Rewriter<'s> {
    code: &'s str,
    scoping: &'s Scoping,
    from: Dialect,
    to: Dialect,
    edits: Vec<(Span, String)>,
    notes: Vec<Untranslated>,
    renames: BTreeMap<String, String>,
    /// Débuts des identifiants écrits en raccourci (`{ res }`).
    shorthand: HashSet<u32>,
}

impl<'a> Rewriter<'_> {
    fn is_global(&self, ident: &IdentifierReference<'a>) -> bool {
        ident
            .reference_id
            .get()
            .is_none_or(|id| !self.scoping.has_binding(id))
    }

    /// `a.b.c` d'une chaîne qui part d'un nom global.
    fn path(&self, expression: &Expression<'a>) -> Option<String> {
        match expression {
            Expression::Identifier(ident) => self.is_global(ident).then(|| ident.name.to_string()),
            Expression::StaticMemberExpression(member) => self.member_path(member),
            _ => None,
        }
    }

    fn member_path(&self, member: &StaticMemberExpression<'a>) -> Option<String> {
        if member.optional {
            return None;
        }
        let object = self.path(&member.object)?;
        Some(format!("{object}.{}", member.property.name))
    }

    /// Cible de `path` (terminé par `()` pour un appel).
    fn rule(&self, path: &str) -> Option<&'static str> {
        let (from, to) = (column(self.from), column(self.to));
        if from == to {
            return None;
        }
        RULES
            .iter()
            .find(|rule| rule[from] == path && !rule[to].is_empty())
            .map(|rule| rule[to])
    }

    fn edit(&mut self, start: u32, end: u32, text: impl Into<String>) {
        self.edits.push((Span::new(start, end), text.into()));
    }

    fn note(&mut self, span: Span) {
        let text = &self.code[span.start as usize..span.end as usize];
        self.notes.push(Untranslated {
            expression: text.split_whitespace().collect::<Vec<_>>().join(" "),
            line: line_at(self.code, span.start),
        });
    }

    fn call(&mut self, call: &CallExpression<'a>) -> bool {
        if call.optional {
            return false;
        }
        let Some(target) = self
            .path(&call.callee)
            .and_then(|path| self.rule(&format!("{path}()")))
        else {
            return self.to == Dialect::Jetbrains
                && self.assertion(call.span, &call.callee, Some(call));
        };
        let span = call.span;
        if let Some(callee) = target.strip_suffix("()") {
            let old = call.callee.span();
            self.edit(old.start, old.end, callee);
        } else if let Some((before, after)) = target.split_once('$') {
            let (Some(first), Some(last)) = (call.arguments.first(), call.arguments.last()) else {
                return false;
            };
            // `client.assert(condition, message)` garde ses deux arguments.
            if call.arguments.len() > 1 && !after.starts_with(").to.be.ok") {
                return false;
            }
            let (first, last) = (first.span(), last.span());
            self.edit(span.start, first.start, before);
            self.edit(last.end, span.end, after);
        } else if call.arguments.is_empty() {
            self.edit(span.start, span.end, target);
            return true;
        } else {
            return false;
        }
        for argument in &call.arguments {
            self.visit_argument(argument);
        }
        true
    }

    /// `pm.expect(a).to.equal(b)` → `client.assert(a === b)` : le client HTTP de
    /// JetBrains n'a pas chai. Seules les égalités strictes se traduisent.
    fn assertion(
        &mut self,
        span: Span,
        chain: &Expression<'a>,
        outer: Option<&CallExpression<'a>>,
    ) -> bool {
        let mut words = Vec::new();
        let mut current = chain;
        let expect = loop {
            match current {
                Expression::StaticMemberExpression(member) => {
                    words.push(member.property.name.as_str());
                    current = &member.object;
                }
                Expression::CallExpression(call) => break call,
                _ => return false,
            }
        };
        if self.path(&expect.callee).as_deref() != Some("pm.expect") || expect.arguments.len() != 1
        {
            return false;
        }
        let Some(actual) = expect.arguments[0].as_expression() else {
            return false;
        };
        words.reverse();
        words.retain(|w| !matches!(*w, "to" | "be" | "is" | "that" | "have"));
        let negated = words.first() == Some(&"not");
        if negated {
            words.remove(0);
        }
        let operator = if negated { "!==" } else { "===" };
        let actual_span = actual.span();
        let simple = matches!(
            actual,
            Expression::Identifier(_)
                | Expression::StaticMemberExpression(_)
                | Expression::ComputedMemberExpression(_)
                | Expression::CallExpression(_)
        );
        let (open, close) = if simple { ("", "") } else { ("(", ")") };
        match (words.as_slice(), outer) {
            ([word @ ("equal" | "equals" | "eq" | "eql")], Some(call))
                if call.arguments.len() == 1 =>
            {
                let Some(expected) = call.arguments[0].as_expression() else {
                    return false;
                };
                // `eql` compare en profondeur : pareil que `===` pour un littéral.
                if *word == "eql" && !expected.is_literal() {
                    return false;
                }
                let expected_span = expected.span();
                self.edit(
                    span.start,
                    actual_span.start,
                    format!("client.assert({open}"),
                );
                self.edit(
                    actual_span.end,
                    expected_span.start,
                    format!("{close} {operator} "),
                );
                self.edit(expected_span.end, span.end, ")");
                self.visit_expression(actual);
                self.visit_expression(expected);
                true
            }
            ([word @ ("true" | "false" | "null" | "undefined")], None) => {
                self.edit(
                    span.start,
                    actual_span.start,
                    format!("client.assert({open}"),
                );
                self.edit(
                    actual_span.end,
                    span.end,
                    format!("{close} {operator} {word})"),
                );
                self.visit_expression(actual);
                true
            }
            _ => false,
        }
    }

    fn rename(&mut self, span: Span, name: &str) {
        if let Some(new) = self.renames.get(name) {
            let text = if self.shorthand.contains(&span.start) {
                format!("{name}: {new}")
            } else {
                new.clone()
            };
            self.edits
                .push((Span::new(span.start, span.start + name.len() as u32), text));
        }
    }
}

impl<'a> Visit<'a> for Rewriter<'_> {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if !self.call(call) {
            walk::walk_call_expression(self, call);
        }
    }

    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        if let Some(path) = self.member_path(member) {
            if let Some(target) = self.rule(&path) {
                self.edit(member.span.start, member.span.end, target);
                return;
            }
            let root = path.split('.').next().unwrap_or_default();
            // `response.body.token` : le début du chemin se traduit, plus bas.
            let known = path
                .match_indices('.')
                .any(|(at, _)| self.rule(&path[..at]).is_some());
            if !known && self.from.globals().contains(&root) && column(self.from) != column(self.to)
            {
                self.note(member.span);
                return;
            }
        } else if self.to == Dialect::Jetbrains {
            let handled = match &member.object {
                Expression::StaticMemberExpression(_) | Expression::CallExpression(_) => {
                    self.assertion_property(member)
                }
                _ => false,
            };
            if handled {
                return;
            }
        }
        walk::walk_static_member_expression(self, member);
    }

    fn visit_identifier_reference(&mut self, ident: &IdentifierReference<'a>) {
        let name = ident.name.as_str();
        if !self.is_global(ident) {
            self.rename(ident.span, name);
            return;
        }
        if let Some(target) = self.rule(name) {
            self.edit(ident.span.start, ident.span.end, target);
        } else if column(self.from) == column(self.to) {
            // `pm` et `insomnia` ont la même API sous deux noms.
            if self.from.globals()[0] == name {
                let new = self.to.globals()[0];
                self.edit(ident.span.start, ident.span.end, new);
            } else if self.from.globals().contains(&name) {
                self.note(ident.span);
            }
        } else if self.from.globals().contains(&name) {
            self.note(ident.span);
        }
    }

    fn visit_binding_identifier(&mut self, ident: &BindingIdentifier<'a>) {
        self.rename(ident.span, ident.name.as_str());
    }

    fn visit_object_property(&mut self, property: &ObjectProperty<'a>) {
        if property.shorthand {
            self.shorthand.insert(property.value.span().start);
            self.visit_expression(&property.value);
        } else {
            walk::walk_object_property(self, property);
        }
    }

    fn visit_binding_property(&mut self, property: &BindingProperty<'a>) {
        if property.shorthand {
            let start = match &property.value {
                BindingPattern::AssignmentPattern(pattern) => pattern.left.span().start,
                other => other.span().start,
            };
            self.shorthand.insert(start);
            self.visit_binding_pattern(&property.value);
        } else {
            walk::walk_binding_property(self, property);
        }
    }
}

impl<'a> Rewriter<'_> {
    /// `pm.expect(x).to.be.true`, sans appel final.
    fn assertion_property(&mut self, member: &StaticMemberExpression<'a>) -> bool {
        let mut words = vec![member.property.name.as_str()];
        let mut current = &member.object;
        while let Expression::StaticMemberExpression(inner) = current {
            words.push(inner.property.name.as_str());
            current = &inner.object;
        }
        let Expression::CallExpression(expect) = current else {
            return false;
        };
        if self.path(&expect.callee).as_deref() != Some("pm.expect") || expect.arguments.len() != 1
        {
            return false;
        }
        let word = words[0];
        let negated = words.contains(&"not");
        if !matches!(word, "true" | "false" | "null" | "undefined") {
            return false;
        }
        let Some(actual) = expect.arguments[0].as_expression() else {
            return false;
        };
        let inner = actual.span();
        self.edit(member.span.start, inner.start, "client.assert((");
        let operator = if negated { "!==" } else { "===" };
        self.edit(inner.end, member.span.end, format!(") {operator} {word})"));
        self.visit_expression(actual);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Dialect::{Bru, Insomnia, Jetbrains, Pm};

    fn ok(code: &str, from: Dialect, to: Dialect) -> String {
        let done = convert(code, from, to);
        assert_eq!(done.notes, [], "{code}");
        done.code
    }

    #[test]
    fn postman_to_bruno_and_back() {
        let pm = "// jeton\npm.test(\"ok\", () => {\n  const body = pm.response.json();\n  pm.expect(body.id).to.eql(1);\n  pm.environment.set('t', body.token);\n});";
        let bru = "// jeton\ntest(\"ok\", () => {\n  const body = res.getBody();\n  expect(body.id).to.eql(1);\n  bru.setEnvVar('t', body.token);\n});";
        assert_eq!(ok(pm, Pm, Bru), bru);
        assert_eq!(ok(bru, Bru, Pm), pm);
        assert_eq!(
            ok("pm.response.to.have.status(200)", Pm, Bru),
            "expect(res.getStatus()).to.equal(200)"
        );
        assert_eq!(
            ok("if (res.status === 200) {}", Bru, Pm),
            "if (pm.response.code === 200) {}"
        );
        assert_eq!(
            ok("tick(responseTime)", Pm, Bru),
            "tick(res.getResponseTime())"
        );
    }

    #[test]
    fn local_names_do_not_hide_the_target_api() {
        assert_eq!(
            ok(
                "const res = pm.response.json(); log({ res }, res.a, x.res);",
                Pm,
                Bru
            ),
            "const res_ = res.getBody(); log({ res: res_ }, res_.a, x.res);"
        );
        assert_eq!(
            ok("const { req = 1 } = o; f(req);", Pm, Bru),
            "const { req: req_ = 1 } = o; f(req_);"
        );
        // Un `pm` local n'est pas l'API.
        assert_eq!(
            ok("function f(pm) { return pm.test(1); }", Pm, Bru),
            "function f(pm) { return pm.test(1); }"
        );
    }

    #[test]
    fn jetbrains_assertions() {
        assert_eq!(
            ok(
                "pm.test('a', function () { pm.expect(pm.response.json().n).to.equal(2); pm.expect(a || b).to.be.true; });",
                Pm,
                Jetbrains
            ),
            "client.test('a', function () { client.assert(response.body.n === 2); client.assert((a || b) === true); });"
        );
        assert_eq!(
            ok(
                "client.test('s', () => { client.assert(response.status === 200, 'ko'); });\nclient.global.set('t', response.body.token);",
                Jetbrains,
                Pm
            ),
            "pm.test('s', () => { pm.expect(pm.response.code === 200, 'ko').to.be.ok; });\npm.globals.set('t', pm.response.json().token);"
        );
        assert_eq!(
            ok("client.assert(response.body.a)", Jetbrains, Bru),
            "expect(res.getBody().a).to.be.ok"
        );
    }

    #[test]
    fn insomnia_is_postman_under_another_name() {
        assert_eq!(
            ok(
                "insomnia.expect(insomnia.response.code).to.eql(1)",
                Insomnia,
                Pm
            ),
            "pm.expect(pm.response.code).to.eql(1)"
        );
        assert_eq!(
            ok("pm.environment.get('a')", Pm, Insomnia),
            "insomnia.environment.get('a')"
        );
    }

    #[test]
    fn untranslated_calls_stay_and_are_listed() {
        let done = convert(
            "let a;\npm.sendRequest('x', cb);\npm.vault.get('k');",
            Pm,
            Bru,
        );
        assert_eq!(
            done.code,
            "let a;\npm.sendRequest('x', cb);\npm.vault.get('k');"
        );
        assert_eq!(
            done.notes,
            [
                Untranslated {
                    expression: "pm.sendRequest".into(),
                    line: 2
                },
                Untranslated {
                    expression: "pm.vault.get".into(),
                    line: 3
                },
            ]
        );
        let broken = convert("a;\nfunction (", Pm, Bru);
        assert_eq!(broken.code, "a;\nfunction (");
        assert_eq!(broken.notes.len(), 1);
        assert!(broken.notes[0].expression.is_empty());
        assert_eq!(
            ok("await wait(1); return;", Pm, Bru),
            "await wait(1); return;"
        );
    }
}
