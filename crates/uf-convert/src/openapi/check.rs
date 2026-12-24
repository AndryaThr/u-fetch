//! Validation (structure, `$ref`) et relecture (règles configurables) d'un
//! document OpenAPI 3.x ou AsyncAPI, avec la position de chaque remarque (plan 53).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;
use uf_model::ErrorArg;
use uf_model::collection::LintLevel;

use super::grammar::{self, Def, Need, Shape};
use super::{METHODS, parse_document, str_of};
use crate::common::list;

/// Règles de relecture et leur gravité d'origine (`ufetch.yaml > specLint`).
pub const RULES: &[(&str, LintLevel)] = &[
    ("operation-id", LintLevel::Warning),
    ("operation-id-unique", LintLevel::Error),
    ("operation-description", LintLevel::Warning),
    ("operation-success", LintLevel::Warning),
    ("operation-tag", LintLevel::Info),
    ("parameter-description", LintLevel::Info),
    ("path-parameters", LintLevel::Error),
    ("path-duplicate", LintLevel::Error),
    ("info-description", LintLevel::Info),
    ("message-payload", LintLevel::Info),
    ("unused-component", LintLevel::Info),
];

/// Remarque : `code` est traduit par la clé Fluent `spec-<code>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: String,
    pub args: BTreeMap<String, String>,
    pub level: LintLevel,
    /// Pointeur JSON de la valeur visée.
    pub pointer: String,
    /// Depuis 1.
    pub line: usize,
    pub column: usize,
}

/// Entrée du plan d'un document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    /// `operation`, `schema`, `channel` ou `message`.
    pub kind: &'static str,
    pub name: String,
    /// Méthode d'une opération, action d'un canal.
    pub method: Option<String>,
    /// Résumé ou description courte.
    pub detail: Option<String>,
    pub pointer: String,
    pub line: usize,
}

/// Résultat de [`check`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    pub diagnostics: Vec<Diagnostic>,
    pub outline: Vec<Outline>,
}

fn segment(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

struct Checker<'a> {
    root: &'a Value,
    minor: u8,
    lint: &'a dyn Fn(&str) -> LintLevel,
    /// Le document voisin existe-t-il ?
    exists: &'a dyn Fn(&str) -> bool,
    found: Vec<(String, String, BTreeMap<String, String>, LintLevel)>,
}

impl Checker<'_> {
    fn push(&mut self, pointer: &str, code: &str, args: &[(&str, &str)], level: LintLevel) {
        let args = args
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        self.found
            .push((pointer.to_owned(), code.to_owned(), args, level));
    }

    fn error(&mut self, pointer: &str, code: &str, args: &[(&str, &str)]) {
        self.push(pointer, code, args, LintLevel::Error);
    }

    fn rule(&mut self, pointer: &str, rule: &str, args: &[(&str, &str)]) {
        let level = (self.lint)(rule);
        if level != LintLevel::Off {
            self.push(pointer, rule, args, level);
        }
    }

    fn shape(&mut self, value: &Value, shape: Shape, at: &str) {
        let expected = match shape {
            Shape::Any => return,
            Shape::Text if value.is_string() => return,
            Shape::Text => "string",
            Shape::Flag if value.is_boolean() => return,
            Shape::Flag => "boolean",
            Shape::OneOf(allowed) => {
                if !value.as_str().is_some_and(|v| allowed.contains(&v)) {
                    self.error(at, "enum", &[("allowed", &allowed.join(", "))]);
                }
                return;
            }
            Shape::Texts => match value.as_array() {
                // `required: [a, 1]` : les valeurs d'un `enum` peuvent être des nombres.
                Some(items) if items.iter().all(|i| !i.is_object() && !i.is_array()) => return,
                _ => "list",
            },
            Shape::Object(def) => return self.object(value, def, at),
            Shape::Map(def) => match value.as_object() {
                Some(map) => {
                    for (name, value) in map {
                        if !name.starts_with("x-") {
                            self.object(value, def, &format!("{at}/{}", segment(name)));
                        }
                    }
                    return;
                }
                None => "object",
            },
            Shape::List(def) => match value.as_array() {
                Some(items) => {
                    for (index, value) in items.iter().enumerate() {
                        self.object(value, def, &format!("{at}/{index}"));
                    }
                    return;
                }
                None => "list",
            },
        };
        self.error(at, "type", &[("expected", expected)]);
    }

    fn object(&mut self, value: &Value, def: &'static Def, at: &str) {
        let schema = std::ptr::eq(def, &grammar::SCHEMA);
        let Some(map) = value.as_object() else {
            // Un schéma peut être un booléen.
            if !(schema && value.is_boolean()) {
                self.error(at, "type", &[("expected", "object")]);
            }
            return;
        };
        // Une référence remplace l'objet ; la cible est vérifiée à sa place.
        if map.contains_key("$ref") && !schema {
            return;
        }
        for field in def.fields {
            let needed = match field.2 {
                Need::No => false,
                Need::Always => true,
                Need::Until(until) => self.minor < until,
            };
            if needed && !map.contains_key(field.0) {
                self.error(at, "required", &[("name", field.0)]);
            }
        }
        for (name, value) in map {
            let child = format!("{at}/{}", segment(name));
            let known = def.fields.iter().find(|field| field.0 == name);
            match known {
                Some(field) if field.3 > self.minor => {
                    let since = format!("3.{}", field.3);
                    self.error(&child, "since", &[("name", name), ("version", &since)]);
                }
                Some(field) => self.shape(value, field.1, &child),
                None if name.starts_with("x-") => {}
                None => {
                    if std::ptr::eq(def, &grammar::PATHS) && !name.starts_with('/') {
                        self.error(&child, "path-slash", &[("path", name)]);
                    }
                    if std::ptr::eq(def, &grammar::RESPONSES) && !is_status(name) {
                        self.error(&child, "status", &[("status", name)]);
                    }
                    match def.rest {
                        Some(shape) => self.shape(value, shape, &child),
                        None => self.error(&child, "unknown", &[("name", name)]),
                    }
                }
            }
        }
    }

    /// `$ref` sans cible. Les exemples et valeurs libres ne sont pas suivis.
    fn references(&mut self, value: &Value, at: &str, used: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(reference)) = map.get("$ref") {
                    let (file, pointer) = reference.split_once('#').unwrap_or((reference, ""));
                    let missing = if file.is_empty() {
                        used.insert(pointer.to_owned());
                        self.root.pointer(pointer).is_none()
                    } else {
                        !file.contains("://") && !(self.exists)(file.trim_start_matches("./"))
                    };
                    if missing {
                        let place = format!("{at}/$ref");
                        self.error(&place, "ref-missing", &[("ref", reference)]);
                    }
                }
                for (name, value) in map {
                    let free = matches!(
                        name.as_str(),
                        "example" | "examples" | "default" | "const" | "enum" | "value"
                    );
                    // Une propriété nommée `example` reste un schéma.
                    let property = at.ends_with("/properties") || at.ends_with("/schemas");
                    if !free || property {
                        self.references(value, &format!("{at}/{}", segment(name)), used);
                    }
                }
            }
            Value::Array(items) => {
                for (index, value) in items.iter().enumerate() {
                    self.references(value, &format!("{at}/{index}"), used);
                }
            }
            _ => {}
        }
    }

    fn deref<'v>(&'v self, value: &'v Value) -> &'v Value {
        let mut value = value;
        for _ in 0..super::MAX_DEPTH {
            let target = value
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|r| r.strip_prefix('#'))
                .and_then(|p| self.root.pointer(p));
            match target {
                Some(next) => value = next,
                None => break,
            }
        }
        value
    }

    fn lint_openapi(&mut self) {
        let root = self.root;
        let tags: BTreeSet<&str> = list(root, "tags")
            .filter_map(|t| t.get("name")?.as_str())
            .collect();
        let mut ids: BTreeSet<String> = BTreeSet::new();
        let mut routes: BTreeSet<String> = BTreeSet::new();
        for (path, item) in root
            .get("paths")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let at = format!("/paths/{}", segment(path));
            if !routes.insert(super::sync::shape_of(path)) {
                self.rule(&at, "path-duplicate", &[("path", path)]);
            }
            let item = self.deref(item).clone();
            let shared = item.get("parameters").cloned().unwrap_or_default();
            for method in METHODS {
                let Some(op) = item.get(*method) else {
                    continue;
                };
                let at = format!("{at}/{method}");
                let name = format!("{} {path}", method.to_uppercase());
                match op.get("operationId").and_then(Value::as_str) {
                    None => self.rule(&at, "operation-id", &[("name", &name)]),
                    Some(id) if !ids.insert(id.to_owned()) => {
                        let place = format!("{at}/operationId");
                        self.rule(&place, "operation-id-unique", &[("id", id)]);
                    }
                    Some(_) => {}
                }
                if op.get("description").is_none() && op.get("summary").is_none() {
                    self.rule(&at, "operation-description", &[("name", &name)]);
                }
                let responses = op.get("responses").and_then(Value::as_object);
                let good = |code: &String| code.starts_with(['2', '3']) || code == "101";
                if responses.is_some_and(|r| !r.keys().any(good)) {
                    let place = format!("{at}/responses");
                    self.rule(&place, "operation-success", &[("name", &name)]);
                }
                for tag in list(op, "tags").filter_map(Value::as_str) {
                    if !tags.contains(tag) {
                        self.rule(&format!("{at}/tags"), "operation-tag", &[("tag", tag)]);
                    }
                }
                let own = op.get("parameters").cloned().unwrap_or_default();
                let mut declared = BTreeSet::new();
                for (index, parameter) in own.as_array().into_iter().flatten().enumerate() {
                    let resolved = self.deref(parameter).clone();
                    let parameter_name = str_of(&resolved, "name").unwrap_or_default();
                    if resolved.get("description").is_none() {
                        self.rule(
                            &format!("{at}/parameters/{index}"),
                            "parameter-description",
                            &[("name", &parameter_name)],
                        );
                    }
                }
                for parameter in own
                    .as_array()
                    .into_iter()
                    .chain(shared.as_array())
                    .flatten()
                {
                    let resolved = self.deref(parameter);
                    if resolved.get("in").and_then(Value::as_str) == Some("path") {
                        declared.extend(str_of(resolved, "name"));
                    }
                }
                let wanted: BTreeSet<String> = super::template_names(path).into_iter().collect();
                for name in wanted.symmetric_difference(&declared) {
                    self.rule(&at, "path-parameters", &[("name", name), ("path", path)]);
                }
            }
        }
    }

    fn lint_asyncapi(&mut self) {
        let root = self.root;
        let mut places: Vec<String> = Vec::new();
        for (name, channel) in root
            .get("channels")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let at = format!("/channels/{}", segment(name));
            for key in ["publish", "subscribe"] {
                if channel.pointer(&format!("/{key}/message")).is_some() {
                    places.push(format!("{at}/{key}/message"));
                }
            }
            for message in channel
                .get("messages")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|m| m.keys())
            {
                places.push(format!("{at}/messages/{}", segment(message)));
            }
        }
        for place in places {
            let Some(message) = root.pointer(&place) else {
                continue;
            };
            let message = self.deref(message);
            let bare = ["payload", "examples", "oneOf"]
                .iter()
                .all(|key| message.get(*key).is_none());
            if bare {
                self.rule(&place, "message-payload", &[]);
            }
        }
    }
}

fn is_status(code: &str) -> bool {
    let bytes = code.as_bytes();
    bytes.len() == 3
        && (b'1'..=b'5').contains(&bytes[0])
        && (&bytes[1..] == b"XX" || bytes[1..].iter().all(u8::is_ascii_digit))
}

fn outline(root: &Value) -> Vec<Outline> {
    let mut out = Vec::new();
    let mut push = |kind, name: &str, method: Option<String>, value: &Value, pointer: String| {
        out.push(Outline {
            kind,
            name: name.to_owned(),
            method,
            detail: ["summary", "title", "description"]
                .iter()
                .find_map(|key| str_of(value, key))
                .and_then(|text| text.lines().next().map(str::to_owned)),
            pointer,
            line: 0,
        });
    };
    let entries = |pointer: &str| {
        let map = root.pointer(pointer).and_then(Value::as_object);
        map.into_iter()
            .flatten()
            .map(|(name, value)| (name.clone(), value, format!("{pointer}/{}", segment(name))))
            .collect::<Vec<_>>()
    };
    for (path, item, at) in entries("/paths") {
        for method in METHODS {
            if let Some(op) = item.get(*method) {
                let shown = Some(method.to_uppercase());
                push("operation", &path, shown, op, format!("{at}/{method}"));
            }
        }
    }
    for (name, channel, at) in entries("/channels") {
        let address = str_of(channel, "address").unwrap_or(name);
        push("channel", &address, None, channel, at);
    }
    for (name, message, at) in entries("/components/messages") {
        push("message", &name, None, message, at);
    }
    for pointer in ["/components/schemas", "/definitions"] {
        for (name, schema, at) in entries(pointer) {
            push("schema", &name, None, schema, at);
        }
    }
    out
}

/// Version déclarée : `openapi 3.1.0`, `asyncapi 2.6.0`, `swagger 2.0`.
pub fn declared(root: &Value) -> Option<(&'static str, String)> {
    ["openapi", "asyncapi", "swagger"]
        .into_iter()
        .find_map(|kind| Some((kind, crate::common::scalar_text(root.get(kind)?))))
}

/// Vérifie `text`. `levels` : gravité choisie pour une règle ; `exists` : le fichier
/// voisin cité par un `$ref` est-il là ?
pub fn check(
    text: &str,
    levels: &dyn Fn(&str) -> Option<LintLevel>,
    exists: &dyn Fn(&str) -> bool,
) -> Checked {
    let at = |line, column, code: &str, args: BTreeMap<String, String>| Checked {
        diagnostics: vec![Diagnostic {
            code: code.to_owned(),
            args,
            level: LintLevel::Error,
            pointer: String::new(),
            line,
            column,
        }],
        outline: Vec::new(),
    };
    let root = match parse_document(text) {
        Ok(root) => root,
        Err(error) => {
            let args: BTreeMap<String, String> = error
                .args
                .iter()
                .map(|(name, value)| {
                    let value = match value {
                        ErrorArg::Text(text) => text.clone(),
                        ErrorArg::Number(number) => number.to_string(),
                    };
                    (name.clone(), value)
                })
                .collect();
            let number = |name: &str| args.get(name).and_then(|v| v.parse().ok()).unwrap_or(1);
            let (line, column) = (number("line"), number("column"));
            // Une erreur JSON porte sa position dans son message.
            let (line, column) = match json_place(text) {
                Some(place) if !args.contains_key("line") => place,
                _ => (line, column),
            };
            return at(line, column, &format!("syntax-{}", error.code), args);
        }
    };
    let Some((kind, version)) = declared(&root) else {
        return at(1, 1, "not-a-spec", BTreeMap::new());
    };
    let level = |rule: &str| {
        levels(rule)
            .or_else(|| RULES.iter().find(|r| r.0 == rule).map(|r| r.1))
            .unwrap_or(LintLevel::Off)
    };
    let mut checker = Checker {
        root: &root,
        minor: 0,
        lint: &level,
        exists,
        found: Vec::new(),
    };
    let mut used = BTreeSet::new();
    match grammar::root(kind, &version) {
        Some((def, minor)) => {
            checker.minor = minor;
            checker.object(&root, def, "");
            checker.references(&root, "", &mut used);
            if kind == "openapi" {
                checker.lint_openapi();
            } else {
                checker.lint_asyncapi();
            }
            if root.pointer("/info/description").is_none() && root.get("info").is_some() {
                checker.rule("/info", "info-description", &[]);
            }
            for group in ["schemas", "responses", "parameters", "messages"] {
                let pointer = format!("/components/{group}");
                for name in root
                    .pointer(&pointer)
                    .and_then(Value::as_object)
                    .into_iter()
                    .flat_map(|m| m.keys())
                {
                    let place = format!("{pointer}/{}", segment(name));
                    let inside = format!("{place}/");
                    if !used.iter().any(|u| *u == place || u.starts_with(&inside)) {
                        checker.rule(&place, "unused-component", &[("name", name)]);
                    }
                }
            }
        }
        None => checker.push(
            &format!("/{kind}"),
            "version",
            &[("format", kind), ("version", &version)],
            LintLevel::Warning,
        ),
    }
    let positions: HashMap<String, (usize, usize)> = uf_store::yaml::positions(text);
    // Sans position propre (clé absente), celle du plus proche parent.
    let place = |pointer: &str| {
        let mut pointer = pointer;
        loop {
            if let Some(place) = positions.get(pointer) {
                return *place;
            }
            match pointer.rsplit_once('/') {
                Some((parent, _)) => pointer = parent,
                None => return (1, 1),
            }
        }
    };
    let mut diagnostics: Vec<Diagnostic> = checker
        .found
        .into_iter()
        .map(|(pointer, code, args, level)| {
            let (line, column) = place(&pointer);
            Diagnostic {
                code,
                args,
                level,
                pointer,
                line,
                column,
            }
        })
        .collect();
    diagnostics.sort_by_key(|d| (d.line, d.column));
    let mut outline = outline(&root);
    for entry in &mut outline {
        entry.line = place(&entry.pointer).0;
    }
    outline.sort_by_key(|entry| entry.line);
    Checked {
        diagnostics,
        outline,
    }
}

fn json_place(text: &str) -> Option<(usize, usize)> {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with('{') {
        return None;
    }
    let error = serde_json::from_str::<Value>(trimmed).err()?;
    let skipped = text[..text.len() - trimmed.len()].matches('\n').count();
    Some((error.line() + skipped, error.column().max(1)))
}

/// Clés proposées à l'endroit `path` d'un document en cours d'écriture : seule sa
/// ligne de version est lue.
pub fn complete(text: &str, path: &[String]) -> Vec<(&'static str, bool)> {
    let version = text.lines().find_map(|line| {
        let line = line.trim_start_matches(|c: char| c == '{' || c == '"' || c.is_whitespace());
        let (kind, rest) = ["openapi", "asyncapi"]
            .into_iter()
            .find_map(|kind| Some((kind, line.strip_prefix(kind)?)))?;
        let version = rest.trim_matches(|c: char| !c.is_ascii_digit());
        grammar::root(kind, version)
    });
    grammar::keys(version.unwrap_or((&grammar::OPENAPI, 1)), path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(text: &str) -> Vec<(String, usize, LintLevel)> {
        check(text, &|_| None, &|name| name == "common.yaml")
            .diagnostics
            .into_iter()
            .map(|d| (d.code, d.line, d.level))
            .collect()
    }

    const GOOD: &str = "\
openapi: 3.1.0
info: { title: T, version: 1.0.0, description: d }
paths:
  /a/{id}:
    get:
      operationId: getA
      summary: A
      parameters:
        - { name: id, in: path, required: true, description: x, schema: { type: integer } }
      responses:
        '200': { description: OK, content: { application/json: { schema: { $ref: '#/components/schemas/A' } } } }
components:
  schemas:
    A: { type: object, properties: { example: { type: string } }, additionalProperties: false }
";

    #[test]
    fn a_good_document_has_no_remark() {
        assert_eq!(codes(GOOD), []);
        let outline = check(GOOD, &|_| None, &|_| false).outline;
        let shown: Vec<_> = outline.iter().map(|o| (o.kind, &*o.name, o.line)).collect();
        assert_eq!(shown, [("operation", "/a/{id}", 5), ("schema", "A", 14)]);
    }

    #[test]
    fn structure_faults_have_their_place() {
        let text = GOOD
            .replace("in: path", "in: body")
            .replace(
                "      summary: A\n",
                "      sumary: A\n      deprecated: oui\n",
            )
            .replace("schemas/A'", "schemas/B'")
            .replace("'200': { description: OK,", "'4040': {");
        let found = codes(&text);
        for (code, line) in [
            ("unknown", 7),
            ("type", 8),
            ("enum", 10),
            ("status", 12),
            ("required", 12),
            ("ref-missing", 12),
            ("path-parameters", 5),
            ("operation-description", 5),
            ("operation-success", 11),
            ("unused-component", 15),
        ] {
            let hit = found.iter().any(|f| f.0 == code && f.1 == line);
            assert!(hit, "{code} ligne {line} : {found:?}");
        }
    }

    #[test]
    fn versions_and_external_files() {
        let text = "openapi: 3.0.3\ninfo: { title: T, version: '1', summary: s, description: d }\n";
        assert_eq!(
            codes(text),
            [
                ("required".to_owned(), 1, LintLevel::Error),
                ("since".to_owned(), 2, LintLevel::Error)
            ]
        );
        let files = "openapi: 3.2.0\ninfo: { title: T, version: '1', description: d }\npaths:\n  /a:\n    $ref: common.yaml#/a\n  /b:\n    $ref: other.yaml#/b\n";
        assert_eq!(
            codes(files),
            [("ref-missing".to_owned(), 7, LintLevel::Error)]
        );
        assert_eq!(codes("swagger: '2.0'\n")[0].0, "version");
        assert_eq!(codes("a: 1\n")[0].0, "not-a-spec");
        assert_eq!(codes("openapi: 3.1.0\na: [1\n")[0].0, "syntax-yaml-syntax");
        assert_eq!(codes("{\n  \"openapi\": }")[0].1, 2);
    }

    #[test]
    fn rules_can_be_set() {
        let text = GOOD.replace("      operationId: getA\n", "");
        assert_eq!(codes(&text)[0].0, "operation-id");
        let off = check(&text, &|_| Some(LintLevel::Off), &|_| false);
        assert_eq!(off.diagnostics, []);
        let strict = check(&text, &|_| Some(LintLevel::Error), &|_| false);
        assert_eq!(strict.diagnostics[0].level, LintLevel::Error);
    }

    #[test]
    fn asyncapi_documents_are_checked() {
        let two = "asyncapi: 2.6.0\ninfo: { title: T, version: '1', description: d }\nchannels:\n  a:\n    publish:\n      message: { name: x }\n    subscrib: {}\n";
        assert_eq!(
            codes(two),
            [
                ("message-payload".to_owned(), 6, LintLevel::Info),
                ("unknown".to_owned(), 7, LintLevel::Error)
            ]
        );
        let three = "asyncapi: 3.0.0\ninfo: { title: T, version: '1', description: d }\noperations:\n  o:\n    action: publish\n    channel: { $ref: '#/channels/a' }\n";
        assert_eq!(
            codes(three),
            [
                ("enum".to_owned(), 5, LintLevel::Error),
                ("ref-missing".to_owned(), 6, LintLevel::Error)
            ]
        );
    }

    #[test]
    fn completion_follows_the_path() {
        let keys = |text: &str, path: &[&str]| {
            let path: Vec<String> = path.iter().map(|s| (*s).to_owned()).collect();
            complete(text, &path)
                .into_iter()
                .map(|k| k.0)
                .collect::<Vec<_>>()
        };
        assert!(keys("openapi: 3.1.0", &[]).contains(&"webhooks"));
        assert!(!keys("openapi: 3.0.0", &[]).contains(&"webhooks"));
        assert!(keys("openapi: 3.1.0", &["paths"]).is_empty());
        assert!(keys("openapi: 3.1.0", &["paths", "/a", "get"]).contains(&"operationId"));
        let parameter = ["paths", "/a", "get", "parameters", "0"];
        assert!(keys("{\n \"openapi\": \"3.1.0\"", &parameter).contains(&"in"));
        assert!(keys("asyncapi: 3.0.0", &["operations", "o"]).contains(&"action"));
    }
}
