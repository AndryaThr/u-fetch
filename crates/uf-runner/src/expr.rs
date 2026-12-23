//! Expressions des automatisations (plan 31) : littéraux, références
//! `steps.…`/`inputs.…`/`loop.…`, JSONPath, comparaisons, logique et trois
//! fonctions (`len`, `contains`, `empty`). Évaluées ici, sans moteur JavaScript.

use serde_json::Value;
use serde_json_path::JsonPath;
use uf_model::CoreError;

/// Racines de référence reconnues dans `{{ … }}`.
const ROOTS: [&str; 3] = ["steps", "inputs", "loop"];

/// Valeurs nommées que voit une expression.
pub trait Names {
    /// Valeur de `segments` (`["steps", "login", "token"]`) ; `None` si absente.
    fn get(&self, segments: &[String]) -> Option<Value>;
}

/// Opérateur de comparaison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Fonction du langage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    Len,
    Contains,
    Empty,
}

/// Référence : segments, puis JSONPath éventuel (`steps.a.body.$.items`).
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub segments: Vec<String>,
    path: Option<(JsonPath, bool)>,
}

/// Expression analysée.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Literal(Value),
    Reference(Reference),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Compare(Box<Expr>, Op, Box<Expr>),
    Call(Function, Vec<Expr>),
}

impl Reference {
    /// JSONPath appliqué à la valeur désignée, s'il y en a un.
    pub fn json_path(&self) -> Option<String> {
        self.path.as_ref().map(|(path, _)| path.to_string())
    }

    /// Segments d'une référence sans JSONPath.
    pub fn plain(&self) -> Option<&[String]> {
        self.path.is_none().then_some(self.segments.as_slice())
    }
}

fn invalid(expression: &str, position: usize) -> CoreError {
    CoreError::new("automation-expression-invalid")
        .arg("expression", expression)
        .arg("position", position + 1)
}

/// Vrai si le contenu d'un `{{ … }}` désigne le contexte de l'automatisation
/// plutôt qu'une variable.
pub fn is_reference(token: &str) -> bool {
    ROOTS.iter().any(|root| {
        token
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('.'))
    })
}

/// Un JSONPath « singulier » désigne au plus une valeur : ni joker, ni filtre,
/// ni tranche, ni union, ni descente récursive.
fn singular(path: &str) -> bool {
    let mut quote = None;
    let mut previous = ' ';
    for c in path.chars() {
        match quote {
            Some(open) if c == open && previous != '\\' => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None if matches!(c, '*' | '?' | ',' | ':') || (c == '.' && previous == '.') => {
                return false;
            }
            None => {}
        }
        previous = c;
    }
    true
}

/// Valeur d'un JSONPath : la valeur (ou rien) s'il est singulier, sinon la liste.
pub fn jsonpath(path: &str, value: &Value) -> Result<Option<Value>, CoreError> {
    let parsed = JsonPath::parse(path).map_err(|error| {
        CoreError::new("response-jsonpath-invalid").arg("message", error.to_string())
    })?;
    Ok(select(&parsed, singular(path), value))
}

fn select(path: &JsonPath, singular: bool, value: &Value) -> Option<Value> {
    let mut nodes = path.query(value).all().into_iter().cloned();
    if singular {
        nodes.next()
    } else {
        Some(Value::Array(nodes.collect()))
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Expr {
    /// Analyse une expression, écrite ou non entre `{{` et `}}`.
    pub fn parse(source: &str) -> Result<Self, CoreError> {
        let trimmed = source.trim();
        let text = trimmed
            .strip_prefix("{{")
            .and_then(|rest| rest.strip_suffix("}}"))
            .unwrap_or(trimmed);
        let mut parser = Parser { text, at: 0 };
        let expr = parser.or()?;
        parser.spaces();
        if parser.at < text.len() {
            return Err(parser.error());
        }
        Ok(expr)
    }

    /// Références lues par l'expression.
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            Expr::Literal(_) => Vec::new(),
            Expr::Reference(reference) => vec![reference],
            Expr::Not(inner) => inner.references(),
            Expr::And(a, b) | Expr::Or(a, b) | Expr::Compare(a, _, b) => {
                let mut out = a.references();
                out.extend(b.references());
                out
            }
            Expr::Call(_, args) => args.iter().flat_map(Expr::references).collect(),
        }
    }

    /// Évalue l'expression ; une valeur absente vaut `null`.
    pub fn eval(&self, names: &dyn Names) -> Value {
        match self {
            Expr::Literal(value) => value.clone(),
            Expr::Reference(reference) => reference.value(names).unwrap_or(Value::Null),
            Expr::Not(inner) => Value::Bool(!truthy(&inner.eval(names))),
            Expr::And(a, b) => Value::Bool(truthy(&a.eval(names)) && truthy(&b.eval(names))),
            Expr::Or(a, b) => Value::Bool(truthy(&a.eval(names)) || truthy(&b.eval(names))),
            Expr::Compare(a, op, b) => Value::Bool(compare(&a.eval(names), *op, &b.eval(names))),
            Expr::Call(function, args) => {
                let args: Vec<Value> = args.iter().map(|arg| arg.eval(names)).collect();
                call(*function, &args)
            }
        }
    }

    /// Évalue l'expression comme une condition.
    pub fn test(&self, names: &dyn Names) -> bool {
        truthy(&self.eval(names))
    }
}

impl Reference {
    fn value(&self, names: &dyn Names) -> Option<Value> {
        let value = names.get(&self.segments)?;
        let Some((path, singular)) = &self.path else {
            return Some(value);
        };
        // Un body est du texte : le JSONPath s'applique au document qu'il contient.
        let parsed = match &value {
            Value::String(text) => serde_json::from_str(text).ok()?,
            _ => value,
        };
        select(path, *singular, &parsed)
    }
}

impl Parser<'_> {
    fn error(&self) -> CoreError {
        invalid(self.text.trim(), self.text[..self.at].chars().count())
    }

    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn spaces(&mut self) {
        self.at = self.text.len() - self.rest().trim_start().len();
    }

    fn eat(&mut self, token: &str) -> bool {
        self.spaces();
        let found = self.rest().starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }

    fn or(&mut self) -> Result<Expr, CoreError> {
        let mut left = self.and()?;
        while self.eat("||") {
            left = Expr::Or(left.into(), self.and()?.into());
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, CoreError> {
        let mut left = self.comparison()?;
        while self.eat("&&") {
            left = Expr::And(left.into(), self.comparison()?.into());
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, CoreError> {
        let left = self.unary()?;
        // Les opérateurs à deux signes d'abord : `<=` commence par `<`.
        for (token, op) in [
            ("==", Op::Eq),
            ("!=", Op::Ne),
            ("<=", Op::Le),
            (">=", Op::Ge),
            ("<", Op::Lt),
            (">", Op::Gt),
        ] {
            if self.eat(token) {
                return Ok(Expr::Compare(left.into(), op, self.unary()?.into()));
            }
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, CoreError> {
        self.spaces();
        if self.rest().starts_with('!') && !self.rest().starts_with("!=") {
            self.at += 1;
            return Ok(Expr::Not(self.unary()?.into()));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, CoreError> {
        if self.eat("(") {
            let inner = self.or()?;
            return if self.eat(")") {
                Ok(inner)
            } else {
                Err(self.error())
            };
        }
        match self.rest().chars().next() {
            Some(quote @ ('\'' | '"')) => self.string(quote),
            Some(c) if c.is_ascii_digit() || c == '-' => self.number(),
            Some(c) if c.is_alphabetic() || c == '_' => self.word(),
            _ => Err(self.error()),
        }
    }

    fn string(&mut self, quote: char) -> Result<Expr, CoreError> {
        let mut out = String::new();
        let mut chars = self.rest().char_indices().skip(1);
        while let Some((_, c)) = chars.next() {
            match c {
                c if c == quote => {
                    let end = chars.next().map_or(self.rest().len(), |(i, _)| i);
                    self.at += end;
                    return Ok(Expr::Literal(Value::String(out)));
                }
                '\\' => match chars.next() {
                    Some((_, 'n')) => out.push('\n'),
                    Some((_, 't')) => out.push('\t'),
                    Some((_, c)) => out.push(c),
                    None => break,
                },
                c => out.push(c),
            }
        }
        Err(self.error())
    }

    fn number(&mut self) -> Result<Expr, CoreError> {
        let end = self
            .rest()
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.')))
            .unwrap_or(self.rest().len());
        let value = serde_json::from_str::<serde_json::Number>(&self.rest()[..end])
            .map_err(|_| self.error())?;
        self.at += end;
        Ok(Expr::Literal(Value::Number(value)))
    }

    /// Nom de segment : un tiret est permis (`headers.Content-Type`), le langage
    /// n'ayant pas de soustraction.
    fn segment(&mut self) -> Result<String, CoreError> {
        let end = self
            .rest()
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-')))
            .unwrap_or(self.rest().len());
        if end == 0 {
            return Err(self.error());
        }
        let segment = self.rest()[..end].to_owned();
        self.at += end;
        Ok(segment)
    }

    fn word(&mut self) -> Result<Expr, CoreError> {
        let start = self.at;
        let word = self.segment()?;
        let function = match word.as_str() {
            "true" => return Ok(Expr::Literal(Value::Bool(true))),
            "false" => return Ok(Expr::Literal(Value::Bool(false))),
            "null" => return Ok(Expr::Literal(Value::Null)),
            "len" => Some((Function::Len, 1)),
            "empty" => Some((Function::Empty, 1)),
            "contains" => Some((Function::Contains, 2)),
            _ => None,
        };
        if let Some((function, arity)) = function {
            let mut args = Vec::new();
            let open = self.eat("(");
            while open && args.len() < arity {
                args.push(self.or()?);
                if args.len() < arity && !self.eat(",") {
                    break;
                }
            }
            return if args.len() == arity && self.eat(")") {
                Ok(Expr::Call(function, args))
            } else {
                Err(self.error())
            };
        }
        if !ROOTS.contains(&word.as_str()) || !self.rest().starts_with('.') {
            self.at = start;
            return Err(self.error());
        }
        let mut segments = vec![word];
        loop {
            // `iterations[2]` s'écrit aussi `iterations.2`.
            if let Some(rest) = self.rest().strip_prefix('[') {
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                if digits == 0 || !rest[digits..].starts_with(']') {
                    return Err(self.error());
                }
                segments.push(rest[..digits].to_owned());
                self.at += digits + 2;
                continue;
            }
            if !self.rest().starts_with('.') {
                break;
            }
            self.at += 1;
            if self.rest().starts_with('$') {
                let path = self.json_path()?;
                return Ok(Expr::Reference(Reference {
                    segments,
                    path: Some(path),
                }));
            }
            segments.push(self.segment()?);
        }
        Ok(Expr::Reference(Reference {
            segments,
            path: None,
        }))
    }

    /// Un JSONPath va jusqu'au premier espace, opérateur, `)` ou `,` hors de ses
    /// crochets et de ses chaînes.
    fn json_path(&mut self) -> Result<(JsonPath, bool), CoreError> {
        let mut depth = 0u32;
        let mut quote = None;
        let mut previous = ' ';
        let mut end = self.rest().len();
        for (i, c) in self.rest().char_indices() {
            match quote {
                Some(open) if c == open && previous != '\\' => quote = None,
                Some(_) => {}
                None => match c {
                    '\'' | '"' => quote = Some(c),
                    '[' => depth += 1,
                    ']' => depth = depth.saturating_sub(1),
                    _ if depth > 0 => {}
                    c if c.is_whitespace() || ")=!<>&|,".contains(c) => {
                        end = i;
                        break;
                    }
                    _ => {}
                },
            }
            previous = c;
        }
        let text = &self.rest()[..end];
        let path = JsonPath::parse(text).map_err(|_| self.error())?;
        let singular = singular(text);
        self.at += end;
        Ok((path, singular))
    }
}

/// `false`, `0`, et tout ce qui est vide sont faux.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        other => !empty(other),
    }
}

fn empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        Value::Bool(_) | Value::Number(_) => false,
    }
}

/// Un nombre, ou un texte qui en est un : une entrée et un extrait de header
/// sont toujours du texte (`inputs.max > 10`).
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn equal(a: &Value, b: &Value) -> bool {
    if a.is_number() || b.is_number() {
        return number(a).is_some_and(|a| Some(a) == number(b));
    }
    match (a, b) {
        (Value::Bool(flag), Value::String(text)) | (Value::String(text), Value::Bool(flag)) => {
            text == if *flag { "true" } else { "false" }
        }
        _ => a == b,
    }
}

/// Deux valeurs qui ne se comparent pas (`null < 3`) donnent faux.
fn compare(a: &Value, op: Op, b: &Value) -> bool {
    match op {
        Op::Eq => return equal(a, b),
        Op::Ne => return !equal(a, b),
        _ => {}
    }
    let order = match (number(a), number(b), a, b) {
        (Some(a), Some(b), _, _) => a.partial_cmp(&b),
        (_, _, Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        _ => None,
    };
    order.is_some_and(|order| match op {
        Op::Lt => order.is_lt(),
        Op::Le => order.is_le(),
        Op::Gt => order.is_gt(),
        _ => order.is_ge(),
    })
}

fn call(function: Function, args: &[Value]) -> Value {
    match (function, args) {
        (Function::Empty, [value]) => Value::Bool(empty(value)),
        (Function::Len, [value]) => Value::from(match value {
            Value::Null => 0,
            Value::String(text) => text.chars().count(),
            Value::Array(items) => items.len(),
            Value::Object(map) => map.len(),
            Value::Bool(_) | Value::Number(_) => 1,
        }),
        (Function::Contains, [all, one]) => Value::Bool(match all {
            Value::String(text) => text.contains(&text_of(one)),
            Value::Array(items) => items.iter().any(|item| equal(item, one)),
            Value::Object(map) => map.contains_key(&text_of(one)),
            _ => false,
        }),
        _ => Value::Null,
    }
}

/// Texte d'une valeur injectée dans une requête : une chaîne telle quelle, le
/// reste en JSON.
pub fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Fixture(Value);

    impl Names for Fixture {
        fn get(&self, segments: &[String]) -> Option<Value> {
            segments
                .iter()
                .try_fold(&self.0, |value, key| match value {
                    Value::Array(items) => items.get(key.parse::<usize>().ok()?),
                    _ => value.get(key),
                })
                .cloned()
        }
    }

    fn names() -> Fixture {
        Fixture(json!({
            "steps": {
                "login": { "status": 200, "token": "abc", "headers": { "X-Next-Page": "3" } },
                "list": { "body": r#"{"items":[{"id":1,"ok":true},{"id":2}],"next":null,"a b":[7]}"# },
                "one": { "body": r#"{"items":[{"id":1,"ok":true}]}"# },
                "none": { "body": r#"{"items":[]}"# },
                "all": { "iterations": [{ "one": { "id": 1 } }, { "one": { "id": 2 } }] },
            },
            "inputs": { "max": "10", "flag": "true", "name": "Ada" },
        }))
    }

    #[test]
    fn evaluates_expressions() {
        let cases = [
            ("{{ 1 == 1 }}", json!(true)),
            ("1 == 1.0", json!(true)),
            ("-2 < 1", json!(true)),
            ("'a' == \"a\"", json!(true)),
            ("'it\\'s' == \"it's\"", json!(true)),
            ("'é' == 'é'", json!(true)),
            ("true && false || true", json!(true)),
            ("true || false && false", json!(true)),
            ("!(1 == 2)", json!(true)),
            ("!!true", json!(true)),
            ("null == steps.login.nope", json!(true)),
            ("steps.login.status == 200", json!(true)),
            ("steps.login.status != 200", json!(false)),
            (
                "steps.login.status >= 200 && steps.login.status < 300",
                json!(true),
            ),
            ("steps.login.token", json!("abc")),
            ("steps.login.headers.X-Next-Page > 2", json!(true)),
            // Une entrée est du texte : comparée comme un nombre face à un nombre.
            ("inputs.max > 9", json!(true)),
            ("inputs.max == 10", json!(true)),
            ("inputs.flag == true", json!(true)),
            ("inputs.name < 'Bob'", json!(true)),
            ("inputs.name < 3", json!(false)),
            ("null < 3", json!(false)),
            ("steps.list.body.$.items[0].id", json!(1)),
            ("steps.list.body.$['a b'][0] == 7", json!(true)),
            ("steps.all.iterations[1].one.id", json!(2)),
            ("steps.all.iterations.0.one.id == 1", json!(true)),
            ("steps.all.iterations.$[*].one.id", json!([1, 2])),
            ("steps.list.body.$.next == null", json!(true)),
            ("len(steps.list.body.$.items) == 2", json!(true)),
            ("len(steps.list.body.$.items[*])", json!(2)),
            // Un seul résultat d'un chemin multiple reste une liste.
            ("len(steps.one.body.$.items[*])", json!(1)),
            ("len(steps.list.body.$.items[?@.ok == true])", json!(1)),
            ("len(steps.none.body.$.items) == 0", json!(true)),
            ("empty(steps.none.body.$.items)", json!(true)),
            ("empty(steps.login.token)", json!(false)),
            ("empty(steps.login.nope)", json!(true)),
            ("len('été')", json!(3)),
            ("contains('abc', 'b')", json!(true)),
            ("contains(steps.list.body.$.items[*].id, 2)", json!(true)),
            ("contains(steps.list.body.$.items[*].id, 9)", json!(false)),
        ];
        for (source, expected) in cases {
            let expr = Expr::parse(source).unwrap_or_else(|e| panic!("{source} : {e}"));
            assert_eq!(expr.eval(&names()), expected, "{source}");
        }
    }

    #[test]
    fn conditions_treat_empty_values_as_false() {
        for (source, expected) in [
            ("steps.login.token", true),
            ("steps.login.nope", false),
            ("steps.none.body.$.items", false),
            ("0", false),
            ("''", false),
            ("'0'", true),
        ] {
            assert_eq!(
                Expr::parse(source).unwrap().test(&names()),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn rejects_invalid_expressions() {
        for source in [
            "",
            "{{ }}",
            "1 ==",
            "1 == 2 == 3",
            "(1",
            "'open",
            "len()",
            "len(1, 2)",
            "contains('a')",
            "unknown.x",
            "steps",
            "steps.",
            "steps.a.$[",
            "steps.a[x]",
            "steps.a[1",
            "alert(1)",
            "1 + 1",
            "a && b",
        ] {
            let error = Expr::parse(source).expect_err(source);
            assert_eq!(error.code, "automation-expression-invalid", "{source}");
        }
    }

    #[test]
    fn lists_its_references() {
        let expr = Expr::parse("len(steps.a.body.$.x) > inputs.n && !steps.b.ok").unwrap();
        let found: Vec<String> = expr
            .references()
            .iter()
            .map(|r| r.segments.join("."))
            .collect();
        assert_eq!(found, ["steps.a.body", "inputs.n", "steps.b.ok"]);
        assert!(is_reference("steps.a.b") && !is_reference("stepsize") && !is_reference("steps"));
    }
}
