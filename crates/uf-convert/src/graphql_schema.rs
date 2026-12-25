//! Schéma GraphQL : résultat d'introspection (JSON) → SDL (plans 20 et 22).

use std::fmt::Write;

use serde_json::Value;
use uf_model::CoreError;

/// Requête d'introspection standard (sans `isRepeatable` ni `specifiedByURL`, pour
/// rester compatible avec les serveurs anciens).
pub const INTROSPECTION_QUERY: &str = "query IntrospectionQuery {
  __schema {
    queryType { name }
    mutationType { name }
    subscriptionType { name }
    types { ...FullType }
    directives { name description locations args { ...InputValue } }
  }
}
fragment FullType on __Type {
  kind name description
  fields(includeDeprecated: true) {
    name description args { ...InputValue } type { ...TypeRef } isDeprecated deprecationReason
  }
  inputFields { ...InputValue }
  interfaces { ...TypeRef }
  enumValues(includeDeprecated: true) { name description isDeprecated deprecationReason }
  possibleTypes { ...TypeRef }
}
fragment InputValue on __InputValue { name description type { ...TypeRef } defaultValue }
fragment TypeRef on __Type {
  kind name
  ofType { kind name ofType { kind name ofType { kind name ofType { kind name
    ofType { kind name ofType { kind name ofType { kind name } } } } } } }
}";

fn invalid(message: &str) -> CoreError {
    CoreError::new("graphql-introspection-invalid").arg("message", message.to_owned())
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Référence de type : `[Int!]!`.
fn type_ref(value: &Value) -> Result<String, CoreError> {
    match text(value, "kind") {
        Some("NON_NULL") => Ok(format!(
            "{}!",
            type_ref(value.get("ofType").ok_or_else(|| invalid("NON_NULL"))?)?
        )),
        Some("LIST") => Ok(format!(
            "[{}]",
            type_ref(value.get("ofType").ok_or_else(|| invalid("LIST"))?)?
        )),
        _ => text(value, "name")
            .map(str::to_owned)
            .ok_or_else(|| invalid("type sans nom")),
    }
}

fn description(out: &mut String, value: &Value, indent: &str) {
    let Some(text) = text(value, "description").filter(|text| !text.is_empty()) else {
        return;
    };
    let escaped = text.replace("\"\"\"", "\\\"\"\"");
    if escaped.contains('\n') {
        let _ = writeln!(out, "{indent}\"\"\"");
        for line in escaped.lines() {
            let _ = writeln!(out, "{indent}{line}");
        }
        let _ = writeln!(out, "{indent}\"\"\"");
    } else {
        let _ = writeln!(out, "{indent}\"\"\"{escaped}\"\"\"");
    }
}

fn deprecated(value: &Value) -> String {
    if value.get("isDeprecated").and_then(Value::as_bool) != Some(true) {
        return String::new();
    }
    match text(value, "deprecationReason") {
        Some(reason) if reason != "No longer supported" => {
            format!(" @deprecated(reason: {})", Value::String(reason.to_owned()))
        }
        _ => " @deprecated".to_owned(),
    }
}

fn arguments(args: &[Value]) -> Result<String, CoreError> {
    if args.is_empty() {
        return Ok(String::new());
    }
    let mut parts = Vec::new();
    for arg in args {
        let mut part = format!(
            "{}: {}",
            text(arg, "name").ok_or_else(|| invalid("argument sans nom"))?,
            type_ref(
                arg.get("type")
                    .ok_or_else(|| invalid("argument sans type"))?
            )?
        );
        if let Some(default) = text(arg, "defaultValue") {
            let _ = write!(part, " = {default}");
        }
        parts.push(part);
    }
    Ok(format!("({})", parts.join(", ")))
}

fn is_builtin(name: &str) -> bool {
    name.starts_with("__") || matches!(name, "String" | "Int" | "Float" | "Boolean" | "ID")
}

/// Convertit `{"data": {"__schema": …}}` (ou `{"__schema": …}`) en SDL.
pub fn introspection_to_sdl(json: &Value) -> Result<String, CoreError> {
    let schema = json
        .get("data")
        .unwrap_or(json)
        .get("__schema")
        .ok_or_else(|| invalid("__schema absent"))?;
    let mut out = String::new();
    let root = |key: &str| {
        schema
            .get(key)
            .and_then(|value| text(value, "name"))
            .map(str::to_owned)
    };
    let (query, mutation, subscription) = (
        root("queryType"),
        root("mutationType"),
        root("subscriptionType"),
    );
    let conventional = query.as_deref().is_none_or(|n| n == "Query")
        && mutation.as_deref().is_none_or(|n| n == "Mutation")
        && subscription.as_deref().is_none_or(|n| n == "Subscription");
    if !conventional {
        out.push_str("schema {\n");
        for (label, name) in [
            ("query", &query),
            ("mutation", &mutation),
            ("subscription", &subscription),
        ] {
            if let Some(name) = name {
                let _ = writeln!(out, "  {label}: {name}");
            }
        }
        out.push_str("}\n\n");
    }
    for directive in list(schema, "directives") {
        let name = text(directive, "name").unwrap_or_default();
        if matches!(
            name,
            "skip" | "include" | "deprecated" | "specifiedBy" | "oneOf" | "defer" | "stream"
        ) {
            continue;
        }
        description(&mut out, directive, "");
        let locations: Vec<&str> = list(directive, "locations")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let _ = writeln!(
            out,
            "directive @{name}{} on {}\n",
            arguments(list(directive, "args"))?,
            locations.join(" | ")
        );
    }
    let mut types: Vec<&Value> = list(schema, "types").iter().collect();
    types.sort_by_key(|value| text(value, "name").unwrap_or_default().to_owned());
    for ty in types {
        let name = text(ty, "name").ok_or_else(|| invalid("type sans nom"))?;
        if is_builtin(name) {
            continue;
        }
        description(&mut out, ty, "");
        match text(ty, "kind") {
            Some("SCALAR") => {
                let _ = writeln!(out, "scalar {name}\n");
            }
            Some(kind @ ("OBJECT" | "INTERFACE")) => {
                let keyword = if kind == "OBJECT" {
                    "type"
                } else {
                    "interface"
                };
                let interfaces: Vec<String> = list(ty, "interfaces")
                    .iter()
                    .map(type_ref)
                    .collect::<Result<_, _>>()?;
                let implements = if interfaces.is_empty() {
                    String::new()
                } else {
                    format!(" implements {}", interfaces.join(" & "))
                };
                let _ = writeln!(out, "{keyword} {name}{implements} {{");
                for field in list(ty, "fields") {
                    description(&mut out, field, "  ");
                    let _ = writeln!(
                        out,
                        "  {}{}: {}{}",
                        text(field, "name").ok_or_else(|| invalid("champ sans nom"))?,
                        arguments(list(field, "args"))?,
                        type_ref(
                            field
                                .get("type")
                                .ok_or_else(|| invalid("champ sans type"))?
                        )?,
                        deprecated(field)
                    );
                }
                out.push_str("}\n\n");
            }
            Some("UNION") => {
                let members: Vec<String> = list(ty, "possibleTypes")
                    .iter()
                    .map(type_ref)
                    .collect::<Result<_, _>>()?;
                let _ = writeln!(out, "union {name} = {}\n", members.join(" | "));
            }
            Some("ENUM") => {
                let _ = writeln!(out, "enum {name} {{");
                for value in list(ty, "enumValues") {
                    description(&mut out, value, "  ");
                    let _ = writeln!(
                        out,
                        "  {}{}",
                        text(value, "name").unwrap_or_default(),
                        deprecated(value)
                    );
                }
                out.push_str("}\n\n");
            }
            Some("INPUT_OBJECT") => {
                let _ = writeln!(out, "input {name} {{");
                for field in list(ty, "inputFields") {
                    description(&mut out, field, "  ");
                    let mut line = format!(
                        "  {}: {}",
                        text(field, "name").unwrap_or_default(),
                        type_ref(
                            field
                                .get("type")
                                .ok_or_else(|| invalid("champ sans type"))?
                        )?
                    );
                    if let Some(default) = text(field, "defaultValue") {
                        let _ = write!(line, " = {default}");
                    }
                    let _ = writeln!(out, "{line}");
                }
                out.push_str("}\n\n");
            }
            _ => return Err(invalid("genre de type inconnu")),
        }
    }
    Ok(out.trim_end().to_owned() + "\n")
}

/// Résultat d'introspection : `{"data": {"__schema": …}}` ou `{"__schema": …}`.
pub fn detect_introspection(value: &Value) -> bool {
    value.get("data").unwrap_or(value).get("__schema").is_some()
}

/// Vrai si le texte commence, commentaires et description passés, par une définition
/// SDL. Un source TypeScript s'ouvre pareil (`interface A {`), mais finit ses lignes
/// par `;`.
pub fn looks_like_sdl(text: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "type",
        "schema",
        "schema{",
        "interface",
        "enum",
        "input",
        "scalar",
        "union",
        "extend",
        "directive",
    ];
    let mut rest = text.trim_start();
    loop {
        rest = if rest.starts_with('#') {
            rest.split_once('\n').map_or("", |(_, after)| after)
        } else if let Some(after) = rest.strip_prefix("\"\"\"") {
            after.split_once("\"\"\"").map_or("", |(_, after)| after)
        } else {
            break;
        }
        .trim_start();
    }
    rest.split_whitespace()
        .next()
        .is_some_and(|word| KEYWORDS.contains(&word))
        && !text.lines().any(|line| line.trim_end().ends_with(';'))
}

/// Import d'un schéma (SDL ou introspection) : un fichier `specs/<nom>.graphql`.
pub fn import(
    input: &crate::ir::Input,
    ids: crate::ir::Ids<'_>,
) -> Result<crate::ir::Import, CoreError> {
    let text = input.text();
    let sdl = if text.trim_start().starts_with('{') {
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| crate::ir::invalid("graphql-schema", e.to_string()))?;
        introspection_to_sdl(&value)?
    } else {
        text
    };
    let stem = input
        .name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("schema")
        .split('.')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("schema")
        .to_owned();
    let mut out = crate::ir::Import::new(crate::ir::Format::GraphqlSchema, stem.clone(), ids());
    out.files.push((
        format!("specs/{}.graphql", uf_model::slug::slugify(&stem)),
        sdl.into_bytes(),
    ));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_schema_looks_like_one() {
        for sdl in [
            "type Query { a: Int }",
            "# Schéma\n\"\"\"\nDoc\n\"\"\"\ntype Query {\n  a: Int\n}",
            "schema{ query: Q }",
            "directive @a on FIELD",
        ] {
            assert!(looks_like_sdl(sdl), "{sdl}");
        }
        for other in [
            "import a from 'a';\ntype X = { a: string };",
            "interface A {\n  b: string;\n}",
            "Une note.\ntype de chose",
            "",
        ] {
            assert!(!looks_like_sdl(other), "{other}");
        }
    }

    #[test]
    fn converts_objects_enums_inputs_and_deprecations() {
        let json: Value = serde_json::from_str(
            r#"{"data":{"__schema":{
              "queryType":{"name":"Query"},"mutationType":null,"subscriptionType":null,
              "directives":[{"name":"deprecated","locations":["FIELD_DEFINITION"],"args":[]}],
              "types":[
                {"kind":"OBJECT","name":"Query","fields":[
                  {"name":"products","args":[{"name":"first","type":{"kind":"NON_NULL","name":null,"ofType":{"kind":"SCALAR","name":"Int"}},"defaultValue":"10"}],
                   "type":{"kind":"NON_NULL","name":null,"ofType":{"kind":"LIST","name":null,"ofType":{"kind":"OBJECT","name":"Product"}}},"isDeprecated":false},
                  {"name":"old","args":[],"type":{"kind":"SCALAR","name":"String"},"isDeprecated":true,"deprecationReason":"use products"}
                ],"interfaces":[]},
                {"kind":"OBJECT","name":"Product","description":"Un produit","fields":[
                  {"name":"id","args":[],"type":{"kind":"NON_NULL","name":null,"ofType":{"kind":"SCALAR","name":"ID"}}},
                  {"name":"status","args":[],"type":{"kind":"ENUM","name":"Status"}}
                ],"interfaces":[]},
                {"kind":"ENUM","name":"Status","enumValues":[{"name":"ACTIVE"},{"name":"GONE","isDeprecated":true}]},
                {"kind":"INPUT_OBJECT","name":"NewProduct","inputFields":[{"name":"name","type":{"kind":"NON_NULL","name":null,"ofType":{"kind":"SCALAR","name":"String"}}}]},
                {"kind":"SCALAR","name":"String"},
                {"kind":"OBJECT","name":"__Type","fields":[]}
              ]}}}"#,
        )
        .unwrap();
        let sdl = introspection_to_sdl(&json).unwrap();
        assert!(sdl.contains("type Query {\n  products(first: Int! = 10): [Product]!\n  old: String @deprecated(reason: \"use products\")\n}"), "{sdl}");
        assert!(
            sdl.contains("\"\"\"Un produit\"\"\"\ntype Product {"),
            "{sdl}"
        );
        assert!(
            sdl.contains("enum Status {\n  ACTIVE\n  GONE @deprecated\n}"),
            "{sdl}"
        );
        assert!(
            sdl.contains("input NewProduct {\n  name: String!\n}"),
            "{sdl}"
        );
        assert!(!sdl.contains("__Type"));
        assert!(!sdl.contains("scalar String"));
        assert!(!sdl.contains("schema {"));
        assert!(introspection_to_sdl(&serde_json::json!({"data": {}})).is_err());
    }
}
