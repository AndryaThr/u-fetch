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
