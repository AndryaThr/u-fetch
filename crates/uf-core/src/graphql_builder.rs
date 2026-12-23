//! Constructeur visuel de requêtes GraphQL (plan 45). Le texte est la seule
//! source : la sélection en est déduite, et chaque case cochée le modifie sur
//! place, sans toucher au reste (commentaires, alias, mise en forme).

use apollo_compiler::ast::{
    Argument, Definition, Document, Field, InputValueDefinition, OperationDefinition,
    OperationType, Selection, Type,
};
use apollo_compiler::parser::SourceSpan;
use apollo_compiler::schema::ExtendedType;
use apollo_compiler::{Node, Schema};
use serde::{Deserialize, Serialize};
use uf_model::CoreError;

/// Champ présent dans le texte. `path` : noms de champs depuis la racine ; un
/// fragment en ligne s'écrit `... on Type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlSelected {
    pub path: Vec<String>,
    /// Nom et texte de la valeur (`$first`, `10`, `{ name: "x" }`).
    pub arguments: Vec<(String, String)>,
}

/// Opération lue dans le texte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlSelection {
    /// `query`, `mutation` ou `subscription`.
    pub kind: String,
    pub name: Option<String>,
    pub fields: Vec<GraphqlSelected>,
}

/// Case cochée, décochée, ou valeur d'argument modifiée.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlEdit {
    pub kind: String,
    pub path: Vec<String>,
    /// Argument du champ `path` ; absent : le champ lui-même.
    pub argument: Option<String>,
    /// Texte de la valeur de l'argument ; absent : une valeur du bon type.
    pub value: Option<String>,
    pub on: bool,
}

fn parse(query: &str) -> Option<Document> {
    if query.trim().is_empty() {
        return None;
    }
    Document::parse(query, "query.graphql").ok()
}

fn operations(document: &Document) -> Vec<&Node<OperationDefinition>> {
    document
        .definitions
        .iter()
        .filter_map(|definition| match definition {
            Definition::OperationDefinition(operation) => Some(operation),
            _ => None,
        })
        .collect()
}

fn choose<'a>(
    list: &[&'a Node<OperationDefinition>],
    name: Option<&str>,
    kind: Option<OperationType>,
) -> Option<&'a Node<OperationDefinition>> {
    let fits = |o: &&&Node<OperationDefinition>| kind.is_none_or(|k| o.operation_type == k);
    let named = name.map(str::trim).filter(|name| !name.is_empty());
    list.iter()
        .filter(fits)
        .find(|o| o.name.as_deref() == named)
        .or_else(|| list.iter().find(fits))
        .copied()
}

fn step_of(selection: &Selection) -> Option<String> {
    match selection {
        Selection::Field(field) => Some(field.name.to_string()),
        Selection::InlineFragment(fragment) => {
            Some(format!("... on {}", fragment.type_condition.as_ref()?))
        }
        Selection::FragmentSpread(_) => None,
    }
}

fn children(selection: &Selection) -> &[Selection] {
    match selection {
        Selection::Field(field) => &field.selection_set,
        Selection::InlineFragment(fragment) => &fragment.selection_set,
        Selection::FragmentSpread(_) => &[],
    }
}

/// Champs sélectionnés par l'opération choisie ; `None` si le texte est invalide
/// ou vide : le constructeur attend alors qu'il soit corrigé.
pub fn selection(query: &str, operation: Option<&str>) -> Option<GraphqlSelection> {
    fn walk(query: &str, set: &[Selection], path: &[String], out: &mut Vec<GraphqlSelected>) {
        for selection in set {
            let Some(step) = step_of(selection) else {
                continue;
            };
            let mut path = path.to_vec();
            path.push(step);
            let arguments = match selection {
                Selection::Field(field) => field
                    .arguments
                    .iter()
                    .map(|argument| {
                        let text = argument.value.location().map_or("", |at| cut(query, at));
                        (argument.name.to_string(), text.to_owned())
                    })
                    .collect(),
                _ => Vec::new(),
            };
            out.push(GraphqlSelected {
                path: path.clone(),
                arguments,
            });
            walk(query, children(selection), &path, out);
        }
    }
    let document = parse(query)?;
    let operation = choose(&operations(&document), operation, None)?;
    let mut fields = Vec::new();
    walk(query, &operation.selection_set, &[], &mut fields);
    Some(GraphqlSelection {
        kind: operation.operation_type.to_string(),
        name: operation.name.as_ref().map(ToString::to_string),
        fields,
    })
}

fn cut(text: &str, at: SourceSpan) -> &str {
    text[at.offset()..at.end_offset()].trim_end()
}

/// Début et fin d'un nœud, sans les espaces ni les commentaires qui le suivent.
type Span = (usize, usize);

fn span(at: Option<SourceSpan>) -> Result<Span, CoreError> {
    let at = at.ok_or_else(|| invalid("position"))?;
    Ok((at.offset(), at.end_offset()))
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("graphql-invalid").arg("message", message.into())
}

/// Schéma prêt pour plusieurs modifications.
#[derive(Debug)]
pub struct Builder {
    schema: Schema,
}

impl Builder {
    pub fn new(sdl: &str) -> Result<Self, CoreError> {
        Schema::parse(sdl, "schema.graphql")
            .map(|schema| Self { schema })
            .map_err(|e| {
                invalid(
                    e.errors
                        .iter()
                        .next()
                        .map_or(String::new(), |d| d.error.to_string()),
                )
            })
    }

    /// Texte de la requête après `edit`.
    pub fn edit(
        &self,
        query: &str,
        operation: Option<&str>,
        edit: &GraphqlEdit,
    ) -> Result<String, CoreError> {
        let kind = match edit.kind.as_str() {
            "mutation" => OperationType::Mutation,
            "subscription" => OperationType::Subscription,
            _ => OperationType::Query,
        };
        let root = self
            .schema
            .root_operation(kind)
            .ok_or_else(|| invalid(format!("no {kind} type")))?;
        if edit.path.is_empty() {
            return Err(invalid("empty path"));
        }
        let document = match parse(query) {
            Some(document) => document,
            None if query.trim().is_empty() => Document::new(),
            None => return Err(invalid("syntax error")),
        };
        let all = operations(&document);
        let Some(operation) = choose(&all, operation, Some(kind)) else {
            if !edit.on {
                return Ok(query.to_owned());
            }
            let snippet = self.snippet(root, &edit.path, "  ")?;
            return Ok(append_operation(query, &all, kind, &snippet));
        };
        // Descend jusqu'au dernier élément déjà présent.
        let mut chain: Vec<&Selection> = Vec::new();
        let mut set = operation.selection_set.as_slice();
        let mut parent = root.to_string();
        for step in &edit.path {
            let Some(found) = set.iter().find(|s| step_of(s).as_deref() == Some(step)) else {
                break;
            };
            parent = self.child_type(&parent, step)?;
            chain.push(found);
            set = children(found);
        }
        let present = chain.len() == edit.path.len();
        if !present {
            if !edit.on {
                return Ok(query.to_owned());
            }
            let within = match chain.last() {
                Some(selection) => span_of(selection)?,
                None => span(operation.location())?,
            };
            let indent = indent_at(query, within.0);
            let snippet =
                self.snippet(&parent, &edit.path[chain.len()..], &format!("{indent}  "))?;
            let added = insert_child(query, within, !set.is_empty(), &indent, &snippet);
            return match edit.argument {
                // L'argument d'un champ pas encore coché : le champ d'abord.
                Some(_) => self.edit(&added, operation.name.as_deref(), edit),
                None => Ok(added),
            };
        }
        if let Some(name) = &edit.argument {
            let Some(Selection::Field(field)) = chain.last() else {
                return Err(invalid(name.as_str()));
            };
            let owner = match edit.path.split_last() {
                Some((_, before)) => before
                    .iter()
                    .try_fold(root.to_string(), |ty, step| self.child_type(&ty, step))?,
                None => root.to_string(),
            };
            return self.argument(query, operation, field, &owner, name, edit);
        }
        if edit.on {
            return Ok(query.to_owned());
        }
        // Un champ laissé sans sous-champ n'est plus valide : il part aussi.
        let mut at = chain.len() - 1;
        while at > 0 && children(chain[at - 1]).len() == 1 {
            at -= 1;
        }
        let gone = if at == 0 && operation.selection_set.len() == 1 {
            span(operation.location())?
        } else {
            span_of(chain[at])?
        };
        Ok(remove(query, gone))
    }

    /// Type atteint par `step` depuis `parent`.
    fn child_type(&self, parent: &str, step: &str) -> Result<String, CoreError> {
        if let Some(name) = step.strip_prefix("... on ") {
            return Ok(name.to_owned());
        }
        self.schema
            .type_field(parent, step)
            .map(|field| field.ty.inner_named_type().to_string())
            .map_err(|_| invalid(format!("{parent}.{step}")))
    }

    /// Texte de `path` sous `parent` : arguments obligatoires remplis, et un
    /// premier sous-champ pour que la requête reste valide.
    fn snippet(&self, parent: &str, path: &[String], indent: &str) -> Result<String, CoreError> {
        let Some((step, rest)) = path.split_first() else {
            return Ok(String::new());
        };
        let ty = self.child_type(parent, step)?;
        let mut out = step.clone();
        if let Ok(field) = self.schema.type_field(parent, step) {
            let required: Vec<String> = field
                .arguments
                .iter()
                .filter(|argument| argument.is_required())
                .map(|argument| format!("{}: {}", argument.name, self.sample(&argument.ty, 0)))
                .collect();
            if !required.is_empty() {
                out.push_str(&format!("({})", required.join(", ")));
            }
        }
        let inner = format!("{indent}  ");
        let child = if rest.is_empty() {
            self.first_leaf(&ty)
        } else {
            Some(self.snippet(&ty, rest, &inner)?)
        };
        if let Some(child) = child {
            out.push_str(&format!(" {{\n{inner}{child}\n{indent}}}"));
        }
        Ok(out)
    }

    /// `id`, sinon le premier champ simple ; `None` pour un type sans champ.
    fn first_leaf(&self, ty: &str) -> Option<String> {
        let fields = match self.schema.types.get(ty)? {
            ExtendedType::Object(ty) => &ty.fields,
            ExtendedType::Interface(ty) => &ty.fields,
            ExtendedType::Union(_) => return Some("__typename".to_owned()),
            _ => return None,
        };
        let simple = |name: &str| {
            fields.get(name).is_some_and(|field| {
                !field
                    .arguments
                    .iter()
                    .any(|argument| argument.is_required())
                    && self
                        .schema
                        .types
                        .get(field.ty.inner_named_type())
                        .is_some_and(ExtendedType::is_leaf)
            })
        };
        Some(if simple("id") {
            "id".to_owned()
        } else {
            fields
                .keys()
                .find(|name| simple(name))
                .map_or_else(|| "__typename".to_owned(), ToString::to_string)
        })
    }

    /// Valeur d'exemple du bon type.
    fn sample(&self, ty: &Type, depth: usize) -> String {
        if ty.is_list() {
            return "[]".to_owned();
        }
        let name = ty.inner_named_type();
        match self.schema.types.get(name) {
            Some(ExtendedType::Enum(ty)) => ty
                .values
                .keys()
                .next()
                .map_or_else(|| "null".to_owned(), ToString::to_string),
            // Un type qui se contient lui-même s'arrête là.
            Some(ExtendedType::InputObject(ty)) if depth < 4 => {
                let fields: Vec<String> = ty
                    .fields
                    .values()
                    .filter(|field| field.is_required())
                    .map(|field| format!("{}: {}", field.name, self.sample(&field.ty, depth + 1)))
                    .collect();
                format!("{{{}}}", fields.join(", "))
            }
            _ => match name.as_str() {
                "Int" | "Float" => "0".to_owned(),
                "Boolean" => "false".to_owned(),
                _ => "\"\"".to_owned(),
            },
        }
    }

    fn argument(
        &self,
        query: &str,
        operation: &Node<OperationDefinition>,
        field: &Node<Field>,
        owner: &str,
        name: &str,
        edit: &GraphqlEdit,
    ) -> Result<String, CoreError> {
        let position = field.arguments.iter().position(|a| a.name == name);
        if !edit.on {
            return match position {
                Some(at) => remove_argument(query, field, at),
                None => Ok(query.to_owned()),
            };
        }
        let definition = self
            .schema
            .type_field(owner, &field.name)
            .ok()
            .and_then(|field| field.arguments.iter().find(|a| a.name == name))
            .ok_or_else(|| invalid(name))?;
        let value = match edit.value.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => text.to_owned(),
            _ => self.sample(&definition.ty, 0),
        };
        let mut out = query.to_owned();
        match position {
            Some(at) => {
                let (start, _) = span(field.arguments[at].value.location())?;
                let end = start + cut(query, located(&field.arguments[at])?).len();
                out.replace_range(start..end, &value);
            }
            None => match field.arguments.last() {
                Some(last) => {
                    let (start, _) = span(last.location())?;
                    let end =
                        start + cut(query, last.location().ok_or_else(|| invalid(name))?).len();
                    out.insert_str(end, &format!(", {name}: {value}"));
                }
                None => {
                    let (_, end) = span(field.name.location())?;
                    out.insert_str(end, &format!("({name}: {value})"));
                }
            },
        }
        // Le texte doit rester lisible : une valeur mal écrite est refusée.
        if parse(&out).is_none() {
            return Err(invalid(value));
        }
        declare(&out, operation, definition, &value)
    }
}

fn located(argument: &Node<Argument>) -> Result<SourceSpan, CoreError> {
    argument.value.location().ok_or_else(|| invalid("position"))
}

fn span_of(selection: &Selection) -> Result<Span, CoreError> {
    span(match selection {
        Selection::Field(field) => field.location(),
        Selection::InlineFragment(fragment) => fragment.location(),
        Selection::FragmentSpread(spread) => spread.location(),
    })
}

/// Déclare la variable `$x` donnée à un argument, si elle ne l'est pas. Les
/// positions de `operation` valent avant l'argument, donc avant ce qui a changé.
fn declare(
    query: &str,
    operation: &Node<OperationDefinition>,
    argument: &InputValueDefinition,
    value: &str,
) -> Result<String, CoreError> {
    let Some(name) = value.strip_prefix('$') else {
        return Ok(query.to_owned());
    };
    if operation.variables.iter().any(|v| v.name == name) {
        return Ok(query.to_owned());
    }
    let mut out = query.to_owned();
    let definition = format!("${name}: {}", argument.ty);
    if let Some(last) = operation.variables.last() {
        let at = last.location().ok_or_else(|| invalid(name))?;
        out.insert_str(
            at.offset() + cut(query, at).len(),
            &format!(", {definition}"),
        );
        return Ok(out);
    }
    let (start, _) = span(operation.location())?;
    let kind = operation.operation_type.to_string();
    if query[start..].starts_with('{') {
        out.insert_str(start, &format!("{kind} ({definition}) "));
    } else {
        let at = match &operation.name {
            Some(name) => span(name.location())?.1,
            None => start + kind.len(),
        };
        out.insert_str(at, &format!("({definition})"));
    }
    Ok(out)
}

/// Espaces en tête de la ligne de `at`.
fn indent_at(text: &str, at: usize) -> String {
    let line = &text[text[..at].rfind('\n').map_or(0, |i| i + 1)..];
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// Ajoute `child` à la fin de la sélection du nœud `within`.
fn insert_child(text: &str, within: Span, has_set: bool, indent: &str, child: &str) -> String {
    let mut out = text.to_owned();
    if !has_set {
        let end = within.0 + text[within.0..within.1].trim_end().len();
        out.insert_str(end, &format!(" {{\n{indent}  {child}\n{indent}}}"));
        return out;
    }
    let brace = within.0 + text[within.0..within.1].rfind('}').unwrap_or_default();
    let last = text[..brace].trim_end().len();
    if text[last..brace].contains('\n') {
        out.insert_str(last, &format!("\n{indent}  {child}"));
    } else if child.contains('\n') {
        out.replace_range(last..brace, &format!("\n{indent}  {child}\n{indent}"));
    } else {
        out.replace_range(last..brace, &format!(" {child} "));
    }
    out
}

fn remove(text: &str, (start, end): Span) -> String {
    let mut end = start
        + text[start..end]
            .trim_end_matches([' ', '\t', '\r', '\n', ','])
            .len();
    let mut start = start;
    let line = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let rest = &text[end..];
    let next = rest.find('\n').map_or(rest.len(), |i| i + 1);
    let alone = text[line..start].trim().is_empty()
        && rest[..next]
            .trim_matches([' ', '\t', '\r', '\n', ','])
            .is_empty();
    if alone {
        start = line;
        end += next;
    } else {
        start = text[..start].trim_end().len();
    }
    let out = format!("{}{}", &text[..start], &text[end..]);
    if out.trim().is_empty() {
        String::new()
    } else {
        out
    }
}

fn remove_argument(text: &str, field: &Node<Field>, at: usize) -> Result<String, CoreError> {
    let bounds = |at: usize| span(field.arguments[at].location());
    let (start, end) = bounds(at)?;
    let (from, to) = if field.arguments.len() == 1 {
        let (_, name_end) = span(field.name.location())?;
        let close = text[end - 1..].find(')').ok_or_else(|| invalid(")"))?;
        // La parenthèse peut suivre des espaces déjà comptés dans l'argument.
        (name_end, end - 1 + close + 1)
    } else if at + 1 < field.arguments.len() {
        (start, bounds(at + 1)?.0)
    } else {
        let before = field.arguments[at - 1]
            .location()
            .ok_or_else(|| invalid("position"))?;
        (
            before.offset() + cut(text, before).len(),
            start + text[start..end].trim_end().len(),
        )
    };
    Ok(format!("{}{}", &text[..from], &text[to..]))
}

/// Ajoute une opération. Plusieurs opérations doivent toutes avoir un nom.
fn append_operation(
    query: &str,
    existing: &[&Node<OperationDefinition>],
    kind: OperationType,
    child: &str,
) -> String {
    let title = |kind: OperationType| {
        let text = kind.to_string();
        let base = text[..1].to_uppercase() + &text[1..];
        (1..)
            .map(|n| format!("{base}{n}"))
            .find(|name| existing.iter().all(|o| o.name.as_deref() != Some(name)))
            .unwrap_or_default()
    };
    let mut out = query.trim_end().to_owned();
    if let [only] = existing
        && only.name.is_none()
        && let Some(at) = only.location()
    {
        let start = at.offset();
        let word = only.operation_type.to_string();
        let name = title(only.operation_type);
        if out[start..].starts_with('{') {
            out.insert_str(start, &format!("{word} {name} "));
        } else {
            out.insert_str(start + word.len(), &format!(" {name}"));
        }
    }
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    let name = if existing.is_empty() {
        String::new()
    } else {
        format!("{} ", title(kind))
    };
    format!("{out}{kind} {name}{{\n  {child}\n}}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SDL: &str = "type Query { user(id: ID!): User search(text: String, first: Int = 3): [Hit!]! version: String }\n\
        type Mutation { rename(input: Rename!): User }\n\
        input Rename { id: ID! name: String! role: Role! note: String }\n\
        enum Role { ADMIN GUEST }\n\
        union Hit = User | Post\n\
        type User { name: String! posts(first: Int): [Post!]! id: ID! }\n\
        type Post { title: String author: User! }";

    fn builder() -> Builder {
        Builder::new(SDL).unwrap()
    }

    fn edit(path: &[&str], argument: Option<(&str, Option<&str>)>, on: bool) -> GraphqlEdit {
        GraphqlEdit {
            kind: "query".into(),
            path: path.iter().map(|s| (*s).to_owned()).collect(),
            argument: argument.map(|(name, _)| name.to_owned()),
            value: argument.and_then(|(_, value)| value.map(str::to_owned)),
            on,
        }
    }

    fn valid(query: &str) {
        let found = crate::graphql::validate(Some(SDL), query, None, "{}");
        let found: Vec<_> = found.iter().filter(|d| d.source == "query").collect();
        assert!(found.is_empty(), "{query}\n{found:?}");
    }

    fn paths(query: &str) -> Vec<String> {
        selection(query, None)
            .unwrap()
            .fields
            .iter()
            .map(|f| f.path.join("/"))
            .collect()
    }

    #[test]
    fn a_query_is_built_from_nothing_and_taken_apart() {
        let b = builder();
        let mut text = String::new();
        for path in [
            &["user"][..],
            &["user", "posts", "title"],
            &["user", "name"],
            &["search", "... on Post", "author", "name"],
            &["version"],
        ] {
            text = b.edit(&text, None, &edit(path, None, true)).unwrap();
            valid(&text);
        }
        assert_eq!(
            text,
            "query {\n  user(id: \"\") {\n    id\n    posts {\n      title\n    }\n    name\n  }\n  search {\n    ... on Post {\n      author {\n        name\n      }\n    }\n  }\n  version\n}\n"
        );
        assert_eq!(
            paths(&text),
            [
                "user",
                "user/id",
                "user/posts",
                "user/posts/title",
                "user/name",
                "search",
                "search/... on Post",
                "search/... on Post/author",
                "search/... on Post/author/name",
                "version"
            ]
        );
        for path in [
            &["search", "... on Post", "author", "name"][..],
            &["user", "posts"],
            &["user", "id"],
            &["user", "name"],
        ] {
            text = b.edit(&text, None, &edit(path, None, false)).unwrap();
            valid(&text);
        }
        assert_eq!(text, "query {\n  version\n}\n");
        assert_eq!(
            b.edit(&text, None, &edit(&["version"], None, false))
                .unwrap(),
            ""
        );
    }

    #[test]
    fn hand_written_text_is_kept() {
        let b = builder();
        let text =
            "# mon équipe\nquery Équipe { u: user(id: 1) { id } # à garder\n}\n".replace('É', "E");
        let added = b
            .edit(&text, None, &edit(&["user", "name"], None, true))
            .unwrap();
        assert_eq!(added, text.replace("{ id }", "{ id name }"));
        let more = b
            .edit(&added, None, &edit(&["version"], None, true))
            .unwrap();
        assert!(more.contains("# à garder\n  version\n}"), "{more}");
        valid(&more);
        let less = b
            .edit(&more, None, &edit(&["user", "id"], None, false))
            .unwrap();
        assert_eq!(less, more.replace("{ id name }", "{ name }"));
        // Un texte en cours de frappe n'est pas touché.
        assert!(selection("query { user( ", None).is_none());
        assert!(
            b.edit("query { user( ", None, &edit(&["version"], None, true))
                .is_err()
        );
    }

    #[test]
    fn arguments_and_their_variables() {
        let b = builder();
        let text = "{ search { __typename } }";
        let first = |value, on| edit(&["search"], Some(("first", value)), on);
        let one = b.edit(text, None, &first(Some("$n"), true)).unwrap();
        assert_eq!(one, "query ($n: Int) { search(first: $n) { __typename } }");
        valid(&one);
        let two = b
            .edit(
                &one,
                None,
                &edit(&["search"], Some(("text", Some("$t"))), true),
            )
            .unwrap();
        assert_eq!(
            two,
            "query ($n: Int, $t: String) { search(first: $n, text: $t) { __typename } }"
        );
        assert_eq!(
            selection(&two, None).unwrap().fields[0].arguments,
            [("first".into(), "$n".into()), ("text".into(), "$t".into())]
        );
        let changed = b.edit(&two, None, &first(Some("12"), true)).unwrap();
        assert!(changed.contains("search(first: 12, text: $t)"), "{changed}");
        let without = b.edit(&changed, None, &first(None, false)).unwrap();
        assert!(without.contains("search(text: $t)"), "{without}");
        let bare = b
            .edit(
                &without,
                None,
                &edit(&["search"], Some(("text", None)), false),
            )
            .unwrap();
        assert!(bare.contains("search { __typename }"), "{bare}");
        assert!(b.edit(text, None, &first(Some("}"), true)).is_err());
        // Un argument coche aussi son champ.
        let posts = b
            .edit(
                text,
                None,
                &edit(&["user", "posts"], Some(("first", None)), true),
            )
            .unwrap();
        assert!(posts.contains("posts(first: 0) {"), "{posts}");
        valid(&posts);
    }

    #[test]
    fn a_second_operation_names_both() {
        let b = builder();
        let rename = GraphqlEdit {
            kind: "mutation".into(),
            ..edit(&["rename"], None, true)
        };
        let text = b.edit("{ version }", None, &rename).unwrap();
        assert_eq!(
            text,
            "query Query1 { version }\n\nmutation Mutation1 {\n  rename(input: {id: \"\", name: \"\", role: ADMIN}) {\n    id\n  }\n}\n"
        );
        assert!(
            crate::graphql::validate(Some(SDL), &text, Some("Mutation1"), "").is_empty(),
            "{text}"
        );
        assert_eq!(
            selection(&text, Some("Mutation1")).unwrap().kind,
            "mutation"
        );
        // Décocher retire l'opération entière.
        let off = GraphqlEdit {
            on: false,
            ..rename
        };
        let text = b.edit(&text, Some("Mutation1"), &off).unwrap();
        assert_eq!(text.trim_end(), "query Query1 { version }");
    }
}
