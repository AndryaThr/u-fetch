//! Réponses GraphQL générées depuis un SDL (plan 55).

use apollo_compiler::ExecutableDocument;
use apollo_compiler::Schema;
use apollo_compiler::ast::Type;
use apollo_compiler::executable::{Field, Selection, SelectionSet};
use apollo_compiler::schema::ExtendedType;
use apollo_compiler::validation::Valid;
use serde_json::{Map, Value, json};
use uf_model::CoreError;

/// Schéma GraphQL d'une route de mock.
#[derive(Debug, Clone)]
pub struct GraphqlMock {
    pub schema: Valid<Schema>,
}

impl GraphqlMock {
    /// Lit un SDL ; les erreurs de schéma sont celles d'apollo-compiler.
    pub fn parse(sdl: &str) -> Result<Self, CoreError> {
        match Schema::parse_and_validate(sdl, "schema.graphql") {
            Ok(schema) => Ok(Self { schema }),
            Err(errors) => {
                let message = errors
                    .errors
                    .iter()
                    .map(|error| error.error.to_string())
                    .collect::<Vec<_>>()
                    .join("; ");
                Err(CoreError::new("mock-graphql-schema").arg("message", message))
            }
        }
    }

    /// Exécute une requête contre le schéma et rend `{ "data": … }` (ou `errors`).
    pub fn execute(&self, query: &str, operation: Option<&str>, _variables: &Value) -> Value {
        let document =
            match ExecutableDocument::parse_and_validate(&self.schema, query, "query.graphql") {
                Ok(document) => document,
                Err(errors) => {
                    let list: Vec<Value> = errors
                        .errors
                        .iter()
                        .map(|error| json!({ "message": error.error.to_string() }))
                        .collect();
                    return json!({ "errors": list });
                }
            };
        let operation = match document.operations.get(operation) {
            Ok(operation) => operation,
            Err(error) => {
                return json!({ "errors": [ { "message": error.message().to_string() } ] });
            }
        };
        let data = self.selection(&document, &operation.selection_set, 0);
        json!({ "data": data })
    }

    fn selection(&self, document: &ExecutableDocument, set: &SelectionSet, depth: usize) -> Value {
        let mut out = Map::new();
        if depth > 12 {
            return Value::Object(out);
        }
        for selection in &set.selections {
            match selection {
                Selection::Field(field) => {
                    let key = field_key(field);
                    if field.name.as_str() == "__typename" {
                        out.insert(key, json!(set.ty.as_str()));
                        continue;
                    }
                    let value = self.ty(
                        &field.definition.ty,
                        field.name.as_str(),
                        &field.selection_set,
                        document,
                        depth + 1,
                    );
                    out.insert(key, value);
                }
                Selection::InlineFragment(fragment) => {
                    if let Value::Object(map) =
                        self.selection(document, &fragment.selection_set, depth)
                    {
                        out.extend(map);
                    }
                }
                Selection::FragmentSpread(spread) => {
                    if let Some(fragment) = document.fragments.get(&spread.fragment_name)
                        && let Value::Object(map) =
                            self.selection(document, &fragment.selection_set, depth)
                    {
                        out.extend(map);
                    }
                }
            }
        }
        Value::Object(out)
    }

    fn ty(
        &self,
        ty: &Type,
        field: &str,
        set: &SelectionSet,
        document: &ExecutableDocument,
        depth: usize,
    ) -> Value {
        if depth > 12 {
            return Value::Null;
        }
        match ty {
            Type::Named(name) | Type::NonNullNamed(name) => {
                self.named(name.as_str(), field, set, document, depth)
            }
            Type::List(inner) | Type::NonNullList(inner) => {
                Value::Array(vec![self.ty(inner, field, set, document, depth + 1)])
            }
        }
    }

    fn named(
        &self,
        name: &str,
        field: &str,
        set: &SelectionSet,
        document: &ExecutableDocument,
        depth: usize,
    ) -> Value {
        match self.schema.types.get(name) {
            Some(ExtendedType::Enum(ty)) => ty
                .values
                .keys()
                .next()
                .map_or(Value::Null, |value| json!(value.as_str())),
            Some(ExtendedType::Object(_)) | Some(ExtendedType::Interface(_)) => {
                self.selection(document, set, depth)
            }
            Some(ExtendedType::Union(ty)) => {
                let mut out = Map::new();
                if let Some(member) = ty.members.iter().next() {
                    out.insert("__typename".to_owned(), json!(member.as_str()));
                }
                Value::Object(out)
            }
            Some(ExtendedType::InputObject(_)) => Value::Object(Map::new()),
            Some(ExtendedType::Scalar(_)) | None => scalar(name, field),
        }
    }
}

/// Clé de sortie d'un champ : son alias s'il existe.
fn field_key(field: &Field) -> String {
    field
        .alias
        .as_ref()
        .unwrap_or(&field.name)
        .as_str()
        .to_owned()
}

/// Valeur par type, avec des indices sur le nom du champ.
fn scalar(ty: &str, field: &str) -> Value {
    match ty {
        "Int" => json!(1),
        "Float" => json!(1.5),
        "Boolean" => json!(true),
        "ID" => json!("1"),
        _ => {
            let name = field.to_ascii_lowercase();
            let text = if name.contains("email") {
                "user@example.com"
            } else if name.contains("date") || name.contains("time") {
                "2024-01-01T00:00:00Z"
            } else if name.contains("url") || name.contains("uri") || name.contains("link") {
                "https://example.com"
            } else if name == "id" || name.ends_with("id") {
                "1"
            } else if name.contains("name") {
                "Ada Lovelace"
            } else if name.contains("phone") {
                "+1-555-0100"
            } else if name.contains("title") || name.contains("description") {
                "Example"
            } else {
                "string"
            };
            json!(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SDL: &str = "type Query { user(id: ID!): User! users: [User!]! status: Status } type User { id: ID! name: String! email: String order: [Order!] } type Order { id: ID! total: Float! } enum Status { ACTIVE ARCHIVED }";

    #[test]
    fn generates_a_value_for_each_selected_field() {
        let mock = GraphqlMock::parse(SDL).unwrap();
        let data = mock.execute("query { user(id: 1) { id name email orders: order { id total } } users { name } status }", None, &json!({}));
        let user = &data["data"]["user"];
        assert_eq!(user["id"], "1");
        assert_eq!(user["name"], "Ada Lovelace");
        assert_eq!(user["email"], "user@example.com");
        assert_eq!(user["orders"][0]["total"], 1.5);
        assert_eq!(data["data"]["users"][0]["name"], "Ada Lovelace");
        assert_eq!(data["data"]["status"], "ACTIVE");
    }

    #[test]
    fn reports_invalid_queries() {
        let mock = GraphqlMock::parse(SDL).unwrap();
        let data = mock.execute("{ nope }", None, &json!({}));
        assert!(data["errors"].is_array());
    }
}
