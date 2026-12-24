//! GraphQL de base (plan 20) : variables JSON et corps de requête HTTP.

use serde_json::{Map, Value};
use uf_model::CoreError;

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("graphql-invalid").arg("message", message.into())
}

/// Lit les variables GraphQL : texte vide = objet vide, sinon un objet JSON.
pub fn parse_variables(text: &str) -> Result<Value, CoreError> {
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let value: Value = serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
    if !value.is_object() {
        return Err(invalid("les variables GraphQL doivent être un objet JSON"));
    }
    Ok(value)
}

/// Corps JSON d'un POST GraphQL : `query`, `variables`, `operationName` optionnel.
pub fn body(
    query: &str,
    variables_text: &str,
    operation_name: Option<&str>,
) -> Result<String, CoreError> {
    let mut payload = Map::new();
    payload.insert("query".into(), Value::String(query.to_owned()));
    payload.insert("variables".into(), parse_variables(variables_text)?);
    if let Some(name) = operation_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        payload.insert("operationName".into(), Value::String(name.to_owned()));
    }
    serde_json::to_string(&Value::Object(payload)).map_err(|error| invalid(error.to_string()))
}

/// Requête GET : query string encodée (`query`, `variables`, `operationName`).
pub fn query_string(
    query: &str,
    variables_text: &str,
    operation_name: Option<&str>,
) -> Result<String, CoreError> {
    let variables = parse_variables(variables_text)?;
    let mut out = format!("query={}", encode(query));
    if variables
        .as_object()
        .is_some_and(|object| !object.is_empty())
    {
        out.push_str(&format!("&variables={}", encode(&variables.to_string())));
    }
    if let Some(name) = operation_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        out.push_str(&format!("&operationName={}", encode(name)));
    }
    Ok(out)
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Problème trouvé avant l'envoi, positionné (lignes et colonnes à partir de 1).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlDiagnostic {
    /// `query`, `variables` ou `schema`.
    pub source: String,
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    /// Message du compilateur GraphQL (anglais, affiché tel quel avec sa position).
    pub message: String,
}

impl GraphqlDiagnostic {
    fn new(
        source: &str,
        range: Option<std::ops::Range<apollo_compiler::parser::LineColumn>>,
        message: String,
    ) -> Self {
        let (line, column, end_line, end_column) = range.map_or((1, 1, 1, 1), |range| {
            (
                range.start.line as u32,
                range.start.column as u32,
                range.end.line as u32,
                range.end.column as u32,
            )
        });
        Self {
            source: source.to_owned(),
            line,
            column,
            end_line,
            end_column,
            message,
        }
    }
}

const QUERY_FILE: &str = "query.graphql";

fn list_diagnostics(
    source: &str,
    list: &apollo_compiler::validation::DiagnosticList,
) -> Vec<GraphqlDiagnostic> {
    list.iter()
        .map(|diagnostic| {
            GraphqlDiagnostic::new(
                source,
                diagnostic.line_column_range(),
                diagnostic.error.to_string(),
            )
        })
        .collect()
}

/// Vérifie la requête (syntaxe, puis validation contre `schema` s'il est donné) et
/// les variables JSON (déjà rendues : `{{…}}` remplacées) contre l'opération choisie.
pub fn validate(
    schema: Option<&str>,
    query: &str,
    operation_name: Option<&str>,
    variables: &str,
) -> Vec<GraphqlDiagnostic> {
    use apollo_compiler::{ExecutableDocument, Schema, ast};

    let mut out = Vec::new();
    let variables = match parse_variables(variables) {
        Ok(value) => Some(value),
        Err(_) => {
            // Position de l'erreur JSON (serde la donne directement).
            let error = serde_json::from_str::<Value>(variables).err();
            let (line, column) = error
                .as_ref()
                .map_or((1, 1), |e| (e.line() as u32, e.column() as u32));
            out.push(GraphqlDiagnostic {
                source: "variables".to_owned(),
                line,
                column,
                end_line: line,
                end_column: column + 1,
                message: error.map_or_else(
                    || "variables must be a JSON object".to_owned(),
                    |e| e.to_string(),
                ),
            });
            None
        }
    };
    let operation_name = operation_name
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let Some(sdl) = schema else {
        match ast::Document::parse(query, QUERY_FILE) {
            Err(with_errors) => out.extend(list_diagnostics("query", &with_errors.errors)),
            Ok(document) => {
                if let Err(errors) = document.validate_standalone_executable() {
                    out.extend(list_diagnostics("query", &errors));
                }
            }
        }
        return out;
    };
    let schema = match Schema::parse_and_validate(sdl, "schema.graphql") {
        Ok(schema) => schema,
        Err(with_errors) => {
            out.extend(
                list_diagnostics("schema", &with_errors.errors)
                    .into_iter()
                    .take(5),
            );
            return out;
        }
    };
    let document = match ExecutableDocument::parse_and_validate(&schema, query, QUERY_FILE) {
        Ok(document) => document,
        Err(with_errors) => {
            out.extend(list_diagnostics("query", &with_errors.errors));
            return out;
        }
    };
    let Some(variables) = variables else {
        return out;
    };
    let operation = match document.operations.get(operation_name) {
        Ok(operation) => operation,
        Err(error) => {
            out.push(GraphqlDiagnostic::new(
                "query",
                error
                    .location()
                    .and_then(|l| l.line_column_range(&document.sources)),
                error.message().to_string(),
            ));
            return out;
        }
    };
    let values: apollo_compiler::response::JsonMap =
        match apollo_compiler::response::JsonValue::from(variables) {
            apollo_compiler::response::JsonValue::Object(map) => map,
            _ => Default::default(),
        };
    if let Err(error) =
        apollo_compiler::request::coerce_variable_values(&schema, operation, &values)
    {
        out.push(GraphqlDiagnostic::new(
            "variables",
            error
                .location()
                .and_then(|l| l.line_column_range(&document.sources)),
            error.message().to_string(),
        ));
    }
    out
}

/// Erreur d'une réponse GraphQL, avec ses positions dans la requête et son chemin.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlError {
    pub message: String,
    /// `(ligne, colonne)` à partir de 1.
    pub locations: Vec<(u32, u32)>,
    pub path: Vec<String>,
}

/// Données et erreurs d'une réponse GraphQL ; `partial` : des données ET des erreurs.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlParts {
    pub has_data: bool,
    pub errors: Vec<GraphqlError>,
    pub partial: bool,
}

/// Sépare `data` et `errors` d'une réponse ; `None` si ce n'est pas une réponse GraphQL.
pub fn response_parts(body: &[u8]) -> Option<GraphqlParts> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let object = value.as_object()?;
    if !object.contains_key("data") && !object.contains_key("errors") {
        return None;
    }
    let has_data = object.get("data").is_some_and(|data| !data.is_null());
    let errors: Vec<GraphqlError> = object
        .get("errors")
        .and_then(Value::as_array)
        .map(|errors| {
            errors
                .iter()
                .map(|error| GraphqlError {
                    message: error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    locations: error
                        .get("locations")
                        .and_then(Value::as_array)
                        .map(|locations| {
                            locations
                                .iter()
                                .filter_map(|l| {
                                    Some((
                                        l.get("line")?.as_u64()? as u32,
                                        l.get("column")?.as_u64()? as u32,
                                    ))
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    path: error
                        .get("path")
                        .and_then(Value::as_array)
                        .map(|path| {
                            path.iter()
                                .map(|part| match part {
                                    Value::String(text) => text.clone(),
                                    other => other.to_string(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Some(GraphqlParts {
        has_data,
        partial: has_data && !errors.is_empty(),
        errors,
    })
}

/// Comparaison des réponses au schéma (`graphql.validateResponse`, plan 45).
#[derive(Debug, Clone)]
pub struct ResponseCheck {
    /// SDL, ou pourquoi il manque.
    schema: Result<String, CoreError>,
    /// Requête et opération choisie, dans l'ordre du lot.
    operations: Vec<(String, Option<String>)>,
}

impl ResponseCheck {
    /// `None` si la requête ne le demande pas. Le schéma vient du fichier
    /// `schema:` : l'introspection serait un envoi de plus que rien n'annonce.
    pub(crate) fn of(
        item: &uf_store::file::Item,
        storage: &dyn uf_store::storage::Storage,
        loaded: &crate::variables::LoadedVariables,
    ) -> Result<Option<Self>, CoreError> {
        let uf_store::file::Item::Graphql(request) = item else {
            return Ok(None);
        };
        if !request.graphql.validate_response {
            return Ok(None);
        }
        let render = |text: &str| crate::request::render_text(loaded, text);
        let main = &request.graphql.query;
        let mut operations = vec![(render(main)?, request.operation_name.clone())];
        for extra in &request.graphql.batch {
            let query = extra.query.as_ref().filter(|q| !q.trim().is_empty());
            operations.push((render(query.unwrap_or(main))?, extra.operation_name.clone()));
        }
        Ok(Some(Self {
            schema: match &request.schema {
                Some(path) => read_schema(storage, path),
                None => Err(CoreError::new("graphql-schema-missing")),
            },
            operations,
        }))
    }

    pub(crate) fn run(&self, body: &[u8]) -> Vec<uf_script::TestResult> {
        let test = |name: String, problems: Vec<String>| uf_script::TestResult {
            name,
            passed: problems.is_empty(),
            skipped: false,
            error: (!problems.is_empty()).then(|| problems.join("\n")),
            line: None,
        };
        let sdl = match &self.schema {
            Ok(sdl) => sdl,
            Err(error) => return vec![test("graphql.schema".into(), vec![error.to_string()])],
        };
        let schema = match apollo_compiler::Schema::parse_and_validate(sdl, "schema.graphql") {
            Ok(schema) => schema,
            Err(error) => {
                return vec![test(
                    "graphql.schema".into(),
                    vec![error.errors.to_string()],
                )];
            }
        };
        let answers = match serde_json::from_slice::<Value>(body) {
            Ok(Value::Array(items)) => items,
            Ok(value) => vec![value],
            Err(error) => return vec![test("graphql.schema".into(), vec![error.to_string()])],
        };
        let several = self.operations.len() > 1;
        self.operations
            .iter()
            .enumerate()
            .map(|(at, (query, name))| {
                let problems = match answers.get(at) {
                    Some(answer) => check_response(&schema, query, name.as_deref(), answer),
                    None => vec!["missing response".to_owned()],
                };
                test(
                    if several {
                        format!("graphql.schema[{at}]")
                    } else {
                        "graphql.schema".to_owned()
                    },
                    problems,
                )
            })
            .collect()
    }
}

/// Écarts entre `data` et le schéma : types, nullabilité, champs absents.
fn check_response(
    schema: &apollo_compiler::validation::Valid<apollo_compiler::Schema>,
    query: &str,
    operation: Option<&str>,
    answer: &Value,
) -> Vec<String> {
    const LIMIT: usize = 20;
    use apollo_compiler::ExecutableDocument;
    let document = match ExecutableDocument::parse_and_validate(schema, query, QUERY_FILE) {
        Ok(document) => document,
        Err(error) => return vec![error.errors.to_string()],
    };
    let operation = operation.map(str::trim).filter(|name| !name.is_empty());
    let Ok(operation) = document.operations.get(operation) else {
        return vec!["unknown operation".to_owned()];
    };
    let mut check = Check {
        schema,
        document: &document,
        problems: Vec::new(),
    };
    match answer.get("data") {
        // Une erreur du serveur rend `data` absent ou nul : c'est permis.
        None | Some(Value::Null) if answer.get("errors").is_some() => {}
        None | Some(Value::Null) => check.problems.push("data: missing".to_owned()),
        Some(data) => check.object(&[&operation.selection_set], data, "data"),
    }
    check.problems.truncate(LIMIT);
    check.problems
}

struct Check<'a> {
    schema: &'a apollo_compiler::Schema,
    document: &'a apollo_compiler::ExecutableDocument,
    problems: Vec<String>,
}

impl<'a> Check<'a> {
    fn object(
        &mut self,
        sets: &[&'a apollo_compiler::executable::SelectionSet],
        value: &Value,
        path: &str,
    ) {
        let Some(object) = value.as_object() else {
            return self.expected("an object", value, path);
        };
        let name = object.get("__typename").and_then(Value::as_str);
        // Champs demandés, sous le nom de la réponse : les doublons se complètent.
        let mut fields: Vec<(&str, Vec<&'a apollo_compiler::executable::Field>, bool)> = Vec::new();
        for set in sets {
            self.collect(set, name, false, &mut fields);
        }
        for (key, list, optional) in fields {
            let path = format!("{path}.{key}");
            match object.get(key) {
                None if optional => {}
                None => self.problems.push(format!("{path}: missing")),
                Some(value) => {
                    let children: Vec<_> = list.iter().map(|field| &field.selection_set).collect();
                    self.value(&list[0].definition.ty, &children, value, &path);
                }
            }
        }
    }

    fn collect(
        &self,
        set: &'a apollo_compiler::executable::SelectionSet,
        name: Option<&str>,
        optional: bool,
        out: &mut Vec<(&'a str, Vec<&'a apollo_compiler::executable::Field>, bool)>,
    ) {
        use apollo_compiler::executable::Selection;
        let conditional = |directives: &apollo_compiler::executable::DirectiveList| {
            ["skip", "include", "defer"]
                .iter()
                .any(|name| directives.has(name))
        };
        for selection in &set.selections {
            let (inner, directives, condition) = match selection {
                Selection::Field(field) => {
                    let optional = optional || conditional(&field.directives);
                    let key = field.response_key().as_str();
                    match out.iter_mut().find(|(known, ..)| *known == key) {
                        Some((_, list, was)) => {
                            list.push(field);
                            *was &= optional;
                        }
                        None => out.push((key, vec![field], optional)),
                    }
                    continue;
                }
                Selection::InlineFragment(fragment) => (
                    &fragment.selection_set,
                    &fragment.directives,
                    fragment.type_condition.as_ref(),
                ),
                Selection::FragmentSpread(spread) => {
                    let Some(fragment) = self.document.fragments.get(&spread.fragment_name) else {
                        continue;
                    };
                    (
                        &fragment.selection_set,
                        &spread.directives,
                        Some(&fragment.selection_set.ty),
                    )
                }
            };
            // Le type réel n'est connu que si `__typename` est demandé.
            let fits = match (condition, name) {
                (Some(wanted), Some(name)) => {
                    if wanted != name && !self.schema.is_subtype(wanted, name) {
                        continue;
                    }
                    true
                }
                (Some(wanted), None) => *wanted == set.ty,
                (None, _) => true,
            };
            self.collect(
                inner,
                name,
                optional || !fits || conditional(directives),
                out,
            );
        }
    }

    fn value(
        &mut self,
        ty: &apollo_compiler::ast::Type,
        sets: &[&'a apollo_compiler::executable::SelectionSet],
        value: &Value,
        path: &str,
    ) {
        use apollo_compiler::schema::ExtendedType;
        if value.is_null() {
            if ty.is_non_null() {
                self.problems.push(format!("{path}: null, expected {ty}"));
            }
            return;
        }
        if ty.is_list() {
            let Some(items) = value.as_array() else {
                return self.expected(&ty.to_string(), value, path);
            };
            for (at, item) in items.iter().enumerate() {
                self.value(ty.item_type(), sets, item, &format!("{path}[{at}]"));
            }
            return;
        }
        let name = ty.inner_named_type();
        let fits = match self.schema.types.get(name) {
            Some(ExtendedType::Enum(ty)) => value
                .as_str()
                .is_some_and(|text| ty.values.contains_key(text)),
            Some(ExtendedType::Scalar(_)) => match name.as_str() {
                "Int" => value.as_i64().is_some_and(|n| i32::try_from(n).is_ok()),
                "Float" => value.is_number(),
                "String" => value.is_string(),
                "Boolean" => value.is_boolean(),
                "ID" => value.is_string() || value.is_i64() || value.is_u64(),
                // Un scalaire du serveur : sa forme n'est décrite nulle part.
                _ => true,
            },
            _ => return self.object(sets, value, path),
        };
        if !fits {
            self.expected(name, value, path);
        }
    }

    fn expected(&mut self, wanted: &str, value: &Value, path: &str) {
        let text: String = value.to_string().chars().take(60).collect();
        self.problems
            .push(format!("{path}: {text}, expected {wanted}"));
    }
}

/// Copie d'une requête GraphQL qui envoie la requête d'introspection standard
/// (même URL, headers, auth et réglages ; toujours en POST).
pub fn introspection_item(item: &uf_store::file::Item) -> Result<uf_store::file::Item, CoreError> {
    let uf_store::file::Item::Graphql(request) = item else {
        return Err(CoreError::new("graphql-not-graphql"));
    };
    let mut request = request.clone();
    request.transport = uf_model::collection::GraphqlTransport::Post;
    request.operation_name = Some("IntrospectionQuery".to_owned());
    request.graphql.query = uf_convert::graphql_schema::INTROSPECTION_QUERY.to_owned();
    request.graphql.variables = None;
    request.graphql.files.clear();
    request.graphql.batch.clear();
    request.graphql.persisted_query = false;
    request.graphql.validate_response = false;
    Ok(uf_store::file::Item::Graphql(request))
}

/// SDL d'après le body d'une réponse d'introspection ; les erreurs GraphQL du
/// serveur (introspection refusée…) deviennent une erreur.
pub fn schema_from_introspection(body: &[u8]) -> Result<String, CoreError> {
    let value: Value = serde_json::from_slice(body).map_err(|error| {
        CoreError::new("graphql-introspection-invalid").arg("message", error.to_string())
    })?;
    if value.get("data").is_none_or(Value::is_null)
        && let Some(message) = value
            .get("errors")
            .and_then(|errors| errors.get(0))
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
    {
        return Err(
            CoreError::new("graphql-introspection-failed").arg("message", message.to_owned())
        );
    }
    uf_convert::graphql_schema::introspection_to_sdl(&value)
}

/// Schéma lu par morceaux (plan 52) : les champs racine, la définition de `ty`, ou
/// les types et champs dont le nom contient `search`.
pub fn outline(
    sdl: &str,
    ty: Option<&str>,
    search: Option<&str>,
) -> Result<Vec<String>, CoreError> {
    use apollo_compiler::Schema;
    use apollo_compiler::ast::FieldDefinition;
    use apollo_compiler::schema::ExtendedType;

    let schema = Schema::parse(sdl, "schema.graphql").map_err(|error| {
        let first = error.errors.iter().next();
        invalid(first.map_or_else(String::new, |d| d.error.to_string()))
    })?;
    if let Some(name) = ty {
        let found = schema.types.get(name).filter(|ty| !ty.is_built_in());
        let found =
            found.ok_or_else(|| CoreError::new("graphql-type-unknown").arg("name", name))?;
        let text = match found {
            ExtendedType::Scalar(t) => t.serialize().to_string(),
            ExtendedType::Object(t) => t.serialize().to_string(),
            ExtendedType::Interface(t) => t.serialize().to_string(),
            ExtendedType::Union(t) => t.serialize().to_string(),
            ExtendedType::Enum(t) => t.serialize().to_string(),
            ExtendedType::InputObject(t) => t.serialize().to_string(),
        };
        return Ok(text.trim_end().lines().map(str::to_owned).collect());
    }
    let line = |owner: &str, field: &FieldDefinition| {
        let args: Vec<String> = field
            .arguments
            .iter()
            .map(|arg| format!("{}: {}", arg.name, arg.ty))
            .collect();
        let args = if args.is_empty() {
            String::new()
        } else {
            format!("({})", args.join(", "))
        };
        let doc = field.description.as_ref().map(|doc| {
            let first = doc.trim().lines().next().unwrap_or_default();
            format!(" # {first}")
        });
        let doc = doc.unwrap_or_default();
        format!("{owner}.{}{args}: {}{doc}", field.name, field.ty)
    };
    let roots = &schema.schema_definition;
    let wanted = search.map(str::to_lowercase);
    let matches = |name: &str| {
        wanted
            .as_ref()
            .is_none_or(|wanted| name.to_lowercase().contains(wanted))
    };
    let mut out = Vec::new();
    for (name, ty) in schema.types.iter().filter(|(_, ty)| !ty.is_built_in()) {
        let root = [&roots.query, &roots.mutation, &roots.subscription]
            .iter()
            .any(|root| root.as_ref().is_some_and(|root| root.name == *name));
        if wanted.is_none() && !root {
            continue;
        }
        if wanted.is_some() && !root && matches(name) {
            out.push(format!("type {name}"));
        }
        let fields = match ty {
            ExtendedType::Object(t) => &t.fields,
            ExtendedType::Interface(t) => &t.fields,
            _ => continue,
        };
        out.extend(
            fields
                .values()
                .filter(|field| matches(&field.name))
                .map(|field| line(name, field)),
        );
    }
    Ok(out)
}

fn schema_path_error(path: &str) -> CoreError {
    CoreError::new("graphql-schema-path").arg("path", path.to_owned())
}

/// Chemin relatif à la collection, sans `..` ni racine : un fichier de schéma
/// ne peut pas désigner un fichier hors de la collection.
fn checked_schema_path(path: &str) -> Result<String, CoreError> {
    let path = path.trim().replace('\\', "/");
    let path = path.trim_start_matches("./").to_owned();
    if path.is_empty()
        || path.starts_with('/')
        || path.contains(':')
        || path.split('/').any(|part| part == "..")
    {
        return Err(schema_path_error(&path));
    }
    Ok(path)
}

/// SDL du fichier `schema:` d'une requête (relatif à la racine de la collection).
pub fn read_schema(
    storage: &dyn uf_store::storage::Storage,
    path: &str,
) -> Result<String, CoreError> {
    let path = checked_schema_path(path)?;
    let bytes = storage.read(&path).map_err(|error| {
        CoreError::new("graphql-schema-read")
            .arg("path", path.clone())
            .arg("message", error.to_string())
    })?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Enregistre un SDL dans `specs/<slug>.graphql` (nom libre, sans écraser) ; renvoie le chemin.
pub fn save_schema(
    storage: &dyn uf_store::storage::Storage,
    name: &str,
    sdl: &str,
) -> Result<String, CoreError> {
    let stem = uf_model::slug::unique(&uf_model::slug::slugify(name), |candidate| {
        storage.exists(&format!("specs/{candidate}.graphql"))
    });
    let path = format!("specs/{stem}.graphql");
    storage.write(&path, sdl.as_bytes()).map_err(|error| {
        CoreError::new("io")
            .arg("path", path.clone())
            .arg("message", error.to_string())
    })?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_shows_the_schema_by_parts() {
        let sdl = "type Query { \"Un produit\" product(id: ID!): Product, count: Int }
            type Product { id: ID!, price: Float }
            input Filter { price: Float }";
        assert_eq!(
            outline(sdl, None, None).unwrap(),
            [
                "Query.product(id: ID!): Product # Un produit",
                "Query.count: Int"
            ]
        );
        assert_eq!(
            outline(sdl, None, Some("PR")).unwrap(),
            [
                "Query.product(id: ID!): Product # Un produit",
                "type Product",
                "Product.price: Float"
            ]
        );
        let product = outline(sdl, Some("Product"), None).unwrap();
        assert_eq!(product.first().unwrap(), "type Product {");
        assert_eq!(
            outline(sdl, Some("Nope"), None).unwrap_err().code,
            "graphql-type-unknown"
        );
    }

    #[test]
    fn body_contains_query_variables_and_name() {
        let payload = body("query Q { products { id } }", "{\"first\":2}", Some("Q")).unwrap();
        let value: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(value["query"], "query Q { products { id } }");
        assert_eq!(value["variables"]["first"], 2);
        assert_eq!(value["operationName"], "Q");
        assert!(parse_variables("[1]").is_err());
        assert!(parse_variables("{oops").is_err());
        assert_eq!(parse_variables("  ").unwrap(), Value::Object(Map::new()));
    }

    #[test]
    fn get_query_string_is_encoded() {
        let query = query_string("query { categories }", "{\"a\":\"é\"}", None).unwrap();
        assert!(query.starts_with("query=query+%7B+categories+%7D"));
        assert!(query.contains("variables="));
        assert!(query.contains("%C3%A9"));
    }

    const SDL: &str = "type Query { products(first: Int!, after: String): [Product!]! category(id: ID!): Category }\n\
        type Product { id: ID! name: String! status: Status old: String @deprecated }\n\
        type Category { id: ID! }\n\
        enum Status { ACTIVE GONE }";

    #[test]
    fn valid_query_and_variables_have_no_diagnostic() {
        let query = "query P($first: Int!) { products(first: $first) { id name status } }";
        assert!(validate(Some(SDL), query, None, r#"{"first": 2}"#).is_empty());
        assert!(validate(None, query, None, "").is_empty());
    }

    #[test]
    fn unknown_field_is_positioned() {
        let query = "query {\n  products(first: 1) {\n    id\n    nope\n  }\n}";
        let diagnostics = validate(Some(SDL), query, None, "");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let d = &diagnostics[0];
        assert_eq!((d.source.as_str(), d.line, d.column), ("query", 4, 5));
        assert!(d.message.contains("nope"), "{}", d.message);
    }

    #[test]
    fn syntax_errors_without_schema_and_bad_variables() {
        let diagnostics = validate(None, "query { products(first: ", None, "");
        assert!(!diagnostics.is_empty());
        assert_eq!(diagnostics[0].source, "query");

        let query = "query P($first: Int!) { products(first: $first) { id } }";
        let missing = validate(Some(SDL), query, None, "{}");
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert_eq!(missing[0].source, "variables");
        let wrong = validate(Some(SDL), query, None, r#"{"first": "x"}"#);
        assert_eq!(wrong[0].source, "variables");
        let json = validate(Some(SDL), query, None, "{\n  \"first\": ,\n}");
        assert_eq!((json[0].source.as_str(), json[0].line), ("variables", 2));
    }

    #[test]
    fn response_parts_split_data_and_errors() {
        let body = br#"{"data":{"a":1},"errors":[{"message":"boom","locations":[{"line":2,"column":3}],"path":["products",0,"price"]}]}"#;
        let parts = response_parts(body).unwrap();
        assert!(parts.partial);
        assert_eq!(parts.errors[0].locations, [(2, 3)]);
        assert_eq!(parts.errors[0].path, ["products", "0", "price"]);
        assert!(response_parts(b"[1]").is_none());
        assert!(!response_parts(br#"{"errors":[]}"#).unwrap().has_data);
    }

    #[test]
    fn responses_are_compared_to_the_schema() {
        let schema = apollo_compiler::Schema::parse_and_validate(
            "type Query { me: User hits: [Hit!]! at: Date }\n\
             type User { id: ID! name: String! age: Int role: Role }\n\
             type Post { title: String! }\n\
             union Hit = User | Post\n enum Role { ADMIN GUEST }\n scalar Date",
            "schema.graphql",
        )
        .unwrap();
        let query = "query ($x: Boolean!) { me { ...U age @include(if: $x) } at \
             hits { __typename ... on Post { title } ... on User { alias: name } } }\n\
             fragment U on User { id role name }";
        let check = |data: Value| {
            check_response(&schema, query, None, &serde_json::json!({ "data": data }))
        };
        let good = serde_json::json!({
            "me": {"id": 1, "role": "ADMIN", "name": "A"},
            "at": {"libre": true},
            "hits": [{"__typename": "Post", "title": "t"}, {"__typename": "User", "alias": "a"}],
        });
        assert_eq!(check(good), Vec::<String>::new());
        let bad = serde_json::json!({
            "me": {"id": null, "role": "AUTRE", "age": 1.5},
            "at": null,
            "hits": [{"__typename": "Post"}, null, 3],
        });
        assert_eq!(
            check(bad),
            [
                "data.me.id: null, expected ID!",
                "data.me.role: \"AUTRE\", expected Role",
                "data.me.name: missing",
                "data.me.age: 1.5, expected Int",
                "data.hits[0].title: missing",
                "data.hits[1]: null, expected Hit!",
                "data.hits[2]: 3, expected an object",
            ]
        );
        // Une erreur du serveur explique l'absence de données.
        let failed = serde_json::json!({ "errors": [{"message": "x"}], "data": null });
        assert!(check_response(&schema, query, None, &failed).is_empty());
    }

    #[test]
    fn schema_paths_stay_in_the_collection() {
        let storage = uf_store::storage::MemStorage::default();
        let path = save_schema(&storage, "Catalogue API", "type Query { a: Int }").unwrap();
        assert_eq!(path, "specs/catalogue-api.graphql");
        assert_eq!(
            save_schema(&storage, "Catalogue API", "x").unwrap(),
            "specs/catalogue-api-2.graphql"
        );
        assert!(
            read_schema(&storage, "./specs/catalogue-api.graphql")
                .unwrap()
                .contains("Query")
        );
        for bad in [
            "../secret.graphql",
            "/etc/passwd",
            "C:/x.graphql",
            "specs/../../x",
        ] {
            assert_eq!(
                read_schema(&storage, bad).unwrap_err().code,
                "graphql-schema-path",
                "{bad}"
            );
        }
    }
}
