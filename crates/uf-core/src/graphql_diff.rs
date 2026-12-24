//! Diff de deux schémas GraphQL (plan 54) : cassant, dangereux ou sûr.

use apollo_compiler::schema::{ExtendedType, Type};
use serde::Serialize;
use uf_model::CoreError;

/// Gravité d'un changement de schéma.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Severity {
    Breaking,
    Dangerous,
    Safe,
}

/// Un changement entre deux schémas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SchemaChange {
    /// `Type.champ`, `Type.champ(arg:)` ou `Type.VALEUR`.
    pub path: String,
    /// Code stable en majuscules : `FIELD_REMOVED`, `ENUM_VALUE_ADDED`…
    pub kind: String,
    pub severity: Severity,
}

fn change(out: &mut Vec<SchemaChange>, path: String, kind: &str, severity: Severity) {
    out.push(SchemaChange {
        path,
        kind: kind.to_owned(),
        severity,
    });
}

type Fields = apollo_compiler::collections::IndexMap<
    apollo_compiler::Name,
    apollo_compiler::schema::Component<apollo_compiler::schema::FieldDefinition>,
>;

/// Champs et arguments d'un type objet ou interface.
fn fields_diff(name: &str, old: &Fields, new: &Fields, out: &mut Vec<SchemaChange>) {
    for (field_name, field) in old {
        let path = format!("{name}.{field_name}");
        let Some(against) = new.get(field_name) else {
            change(out, path, "FIELD_REMOVED", Severity::Breaking);
            continue;
        };
        if field.ty != against.ty {
            change(out, path.clone(), "FIELD_TYPE_CHANGED", Severity::Breaking);
        }
        for argument in &field.arguments {
            let arg_path = format!("{path}({}:)", argument.name);
            match against.arguments.iter().find(|a| a.name == argument.name) {
                None => change(out, arg_path, "ARG_REMOVED", Severity::Breaking),
                Some(found) => {
                    if argument.ty != found.ty {
                        change(out, arg_path, "ARG_TYPE_CHANGED", Severity::Breaking);
                    } else if argument.default_value != found.default_value {
                        change(out, arg_path, "ARG_DEFAULT_CHANGED", Severity::Dangerous);
                    }
                }
            }
        }
        for argument in &against.arguments {
            if field.arguments.iter().any(|a| a.name == argument.name) {
                continue;
            }
            let arg_path = format!("{path}({}:)", argument.name);
            if !nullable(&argument.ty) && argument.default_value.is_none() {
                change(out, arg_path, "ARG_REQUIRED_ADDED", Severity::Breaking);
            } else {
                change(out, arg_path, "ARG_ADDED", Severity::Dangerous);
            }
        }
    }
    for field_name in new.keys() {
        if !old.contains_key(field_name) {
            change(
                out,
                format!("{name}.{field_name}"),
                "FIELD_ADDED",
                Severity::Safe,
            );
        }
    }
}
fn nullable(ty: &Type) -> bool {
    matches!(ty, Type::Named(_) | Type::List(_))
}

/// `graphql_schema_diff(a, b)`: changements de `a` vers `b`.
pub fn graphql_schema_diff(a: &str, b: &str) -> Result<Vec<SchemaChange>, CoreError> {
    let old = apollo_compiler::Schema::parse_and_validate(a, "a.graphql").map_err(|e| {
        CoreError::new("graphql-schema-invalid").arg("message", e.errors.to_string())
    })?;
    let new = apollo_compiler::Schema::parse_and_validate(b, "b.graphql").map_err(|e| {
        CoreError::new("graphql-schema-invalid").arg("message", e.errors.to_string())
    })?;
    let mut out = Vec::new();
    for (name, old_ty) in old.types.iter() {
        if old_ty.is_built_in() {
            continue;
        }
        let Some(new_ty) = new.types.get(name) else {
            change(
                &mut out,
                name.as_str().to_owned(),
                "TYPE_REMOVED",
                Severity::Breaking,
            );
            continue;
        };
        match (old_ty, new_ty) {
            (ExtendedType::Object(old), ExtendedType::Object(new)) => {
                fields_diff(name.as_str(), &old.fields, &new.fields, &mut out);
            }
            (ExtendedType::Interface(old), ExtendedType::Interface(new)) => {
                fields_diff(name.as_str(), &old.fields, &new.fields, &mut out);
            }
            (ExtendedType::Enum(old), ExtendedType::Enum(new)) => {
                for value in old.values.keys() {
                    if !new.values.contains_key(value) {
                        change(
                            &mut out,
                            format!("{name}.{value}"),
                            "ENUM_VALUE_REMOVED",
                            Severity::Breaking,
                        );
                    }
                }
                for value in new.values.keys() {
                    if !old.values.contains_key(value) {
                        change(
                            &mut out,
                            format!("{name}.{value}"),
                            "ENUM_VALUE_ADDED",
                            Severity::Dangerous,
                        );
                    }
                }
            }
            (ExtendedType::InputObject(old), ExtendedType::InputObject(new)) => {
                for (field_name, field) in &old.fields {
                    let path = format!("{name}.{field_name}");
                    match new.fields.get(field_name) {
                        None => change(&mut out, path, "INPUT_FIELD_REMOVED", Severity::Breaking),
                        Some(against) if against.ty != field.ty => change(
                            &mut out,
                            path,
                            "INPUT_FIELD_TYPE_CHANGED",
                            Severity::Breaking,
                        ),
                        _ => {}
                    }
                }
                for (field_name, field) in &new.fields {
                    if old.fields.contains_key(field_name) {
                        continue;
                    }
                    let path = format!("{name}.{field_name}");
                    if !nullable(&field.ty) && field.default_value.is_none() {
                        change(
                            &mut out,
                            path,
                            "INPUT_FIELD_REQUIRED_ADDED",
                            Severity::Breaking,
                        );
                    } else {
                        change(&mut out, path, "INPUT_FIELD_ADDED", Severity::Dangerous);
                    }
                }
            }
            (ExtendedType::Union(old), ExtendedType::Union(new)) => {
                for member in &old.members {
                    if !new.members.contains(member) {
                        change(
                            &mut out,
                            format!("{name}.{member}"),
                            "UNION_MEMBER_REMOVED",
                            Severity::Breaking,
                        );
                    }
                }
                for member in &new.members {
                    if !old.members.contains(member) {
                        change(
                            &mut out,
                            format!("{name}.{member}"),
                            "UNION_MEMBER_ADDED",
                            Severity::Dangerous,
                        );
                    }
                }
            }
            (ExtendedType::Scalar(_), ExtendedType::Scalar(_)) => {}
            _ => change(
                &mut out,
                name.as_str().to_owned(),
                "TYPE_KIND_CHANGED",
                Severity::Breaking,
            ),
        }
    }
    for name in new.types.keys() {
        if new.types.get(name).is_some_and(|ty| !ty.is_built_in()) && !old.types.contains_key(name)
        {
            change(
                &mut out,
                name.as_str().to_owned(),
                "TYPE_ADDED",
                Severity::Safe,
            );
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &str = "enum Category { A B }\ntype Product { id: ID! name: String price: Float }\ntype Query { product(id: ID!): Product products(first: Int = 3): [Product!]! }";
    const V2: &str = "enum Category { A B C }\ntype Product { id: ID! name: String! rating: Float }\ntype Query { product(id: ID! slug: String): Product products(first: Int = 5): [Product!]! }";

    #[test]
    fn classifies_a_v2_change() {
        let changes = graphql_schema_diff(V1, V2).unwrap();
        let at = |path: &str, kind: &str| {
            changes
                .iter()
                .find(|c| c.path == path && c.kind == kind)
                .unwrap_or_else(|| panic!("{path} {kind}: {changes:?}"))
                .severity
        };
        assert_eq!(at("Category.C", "ENUM_VALUE_ADDED"), Severity::Dangerous);
        assert_eq!(at("Product.rating", "FIELD_ADDED"), Severity::Safe);
        assert_eq!(at("Product.price", "FIELD_REMOVED"), Severity::Breaking);
        assert_eq!(at("Product.name", "FIELD_TYPE_CHANGED"), Severity::Breaking);
        assert_eq!(at("Query.product(slug:)", "ARG_ADDED"), Severity::Dangerous);
        assert_eq!(
            at("Query.products(first:)", "ARG_DEFAULT_CHANGED"),
            Severity::Dangerous
        );
    }

    #[test]
    fn a_required_argument_added_is_breaking() {
        let old = "type Query { a: Int }";
        let new = "type Query { a(x: Int!): Int }";
        let changes = graphql_schema_diff(old, new).unwrap();
        assert_eq!(changes[0].kind, "ARG_REQUIRED_ADDED");
        assert_eq!(changes[0].severity, Severity::Breaking);
    }
}
