//! Exemple et schéma JSON d'un message, d'après son descripteur.

use std::collections::HashMap;

use prost_reflect::{FieldDescriptor, FileDescriptor, Kind, MessageDescriptor};
use serde_json::{Map, Value, json};

/// Imbrication d'un exemple au-delà de laquelle un message reste vide.
const DEPTH: usize = 6;
/// Valeurs d'un exemple au-delà desquelles les messages restent vides : quelques
/// schémas se multiplient à chaque niveau.
const FIELDS: usize = 500;

/// Commentaires des `.proto`, rangés par chemin.
#[derive(Default)]
pub(crate) struct Docs(HashMap<String, HashMap<Vec<i32>, String>>);

impl Docs {
    pub(crate) fn of(&mut self, file: &FileDescriptor, path: &[i32]) -> Option<String> {
        self.0
            .entry(file.name().to_owned())
            .or_insert_with(|| {
                file.file_descriptor_proto()
                    .source_code_info
                    .iter()
                    .flat_map(|info| &info.location)
                    .filter_map(|location| {
                        let text = location
                            .leading_comments
                            .as_deref()
                            .or(location.trailing_comments.as_deref())?;
                        let lines: Vec<&str> = text.lines().map(str::trim).collect();
                        let text = lines.join("\n").trim().to_owned();
                        (!text.is_empty()).then(|| (location.path.clone(), text))
                    })
                    .collect()
            })
            .get(path)
            .cloned()
    }
}

/// Types écrits autrement qu'un objet en JSON : exemple et schéma.
fn known(name: &str) -> Option<(Value, Value)> {
    let string = |sample: &str| (json!(sample), json!({ "type": "string" }));
    Some(match name.strip_prefix("google.protobuf.")? {
        "Timestamp" => string("2026-01-01T00:00:00Z"),
        "Duration" => string("1s"),
        "FieldMask" | "StringValue" | "BytesValue" => string(""),
        "Int64Value" | "UInt64Value" => string("0"),
        "Int32Value" | "UInt32Value" | "DoubleValue" | "FloatValue" => {
            (json!(0), json!({ "type": "number" }))
        }
        "BoolValue" => (json!(false), json!({ "type": "boolean" })),
        "Struct" => (json!({}), json!({ "type": "object" })),
        "Value" => (Value::Null, json!({})),
        "ListValue" => (json!([]), json!({ "type": "array" })),
        "Empty" => (json!({}), json!({ "type": "object", "properties": {} })),
        "Any" => (
            // Aucun type n'est sûr d'être connu : le champ est laissé de côté.
            Value::Null,
            json!({ "type": "object", "properties": { "@type": { "type": "string" } } }),
        ),
        _ => return None,
    })
}

pub(crate) fn sample(message: &MessageDescriptor) -> Value {
    message_sample(message, &mut Vec::new(), &mut 0)
}

fn message_sample(
    message: &MessageDescriptor,
    above: &mut Vec<String>,
    count: &mut usize,
) -> Value {
    if let Some((value, _)) = known(message.full_name()) {
        return value;
    }
    let mut out = Map::new();
    let name = message.full_name().to_owned();
    if above.len() >= DEPTH || above.contains(&name) || *count > FIELDS {
        return Value::Object(out);
    }
    above.push(name);
    let mut chosen: Vec<String> = Vec::new();
    for field in message.fields() {
        // Une seule branche d'un `oneof`.
        if let Some(oneof) = field.containing_oneof().filter(|o| !o.is_synthetic()) {
            if chosen.iter().any(|name| name == oneof.name()) {
                continue;
            }
            chosen.push(oneof.name().to_owned());
        }
        *count += 1;
        let empty = matches!(field.kind(), Kind::Message(ref inner)
            if !field.is_map()
                && (above.iter().any(|name| name == inner.full_name())
                    || inner.full_name() == "google.protobuf.Any"));
        let value = if empty {
            if !field.is_list() {
                continue;
            }
            json!([])
        } else if field.is_map() {
            let Kind::Message(entry) = field.kind() else {
                continue;
            };
            let key = match entry.map_entry_key_field().kind() {
                Kind::String => "key",
                Kind::Bool => "true",
                _ => "0",
            };
            let value = kind_sample(&entry.map_entry_value_field(), above, count);
            json!({ key: value })
        } else {
            let value = kind_sample(&field, above, count);
            if field.is_list() {
                json!([value])
            } else {
                value
            }
        };
        out.insert(field.json_name().to_owned(), value);
    }
    above.pop();
    Value::Object(out)
}

fn kind_sample(field: &FieldDescriptor, above: &mut Vec<String>, count: &mut usize) -> Value {
    match field.kind() {
        Kind::Message(inner) => message_sample(&inner, above, count),
        Kind::Enum(kind) => kind
            .values()
            .next()
            .map_or(json!(0), |value| json!(value.name())),
        Kind::Bool => json!(false),
        Kind::String | Kind::Bytes => json!(""),
        // Un entier de 64 bits s'écrit en texte dans le JSON de protobuf.
        Kind::Int64 | Kind::Uint64 | Kind::Sint64 | Kind::Fixed64 | Kind::Sfixed64 => json!("0"),
        _ => json!(0),
    }
}

pub(crate) fn json_schema(message: &MessageDescriptor) -> Value {
    let mut defs = Map::new();
    let mut docs = Docs::default();
    let mut queue = vec![message.clone()];
    while let Some(message) = queue.pop() {
        if defs.contains_key(message.full_name()) {
            continue;
        }
        let schema = known(message.full_name()).map_or_else(
            || object_schema(&message, &mut docs, &mut queue),
            |(_, schema)| schema,
        );
        defs.insert(message.full_name().to_owned(), schema);
    }
    json!({ "$ref": reference(message.full_name()), "$defs": defs })
}

fn reference(name: &str) -> String {
    format!("#/$defs/{name}")
}

fn object_schema(
    message: &MessageDescriptor,
    docs: &mut Docs,
    queue: &mut Vec<MessageDescriptor>,
) -> Value {
    let mut properties = Map::new();
    for field in message.fields() {
        let mut schema = if field.is_map() {
            let Kind::Message(entry) = field.kind() else {
                continue;
            };
            json!({
                "type": "object",
                "additionalProperties": kind_schema(&entry.map_entry_value_field(), queue),
            })
        } else if field.is_list() {
            json!({ "type": "array", "items": kind_schema(&field, queue) })
        } else {
            kind_schema(&field, queue)
        };
        if let Some(doc) = docs.of(&message.parent_file(), field.path()) {
            schema["description"] = json!(doc);
        }
        properties.insert(field.json_name().to_owned(), schema);
    }
    json!({ "type": "object", "properties": properties, "additionalProperties": false })
}

fn kind_schema(field: &FieldDescriptor, queue: &mut Vec<MessageDescriptor>) -> Value {
    match field.kind() {
        Kind::Message(inner) => {
            let reference = reference(inner.full_name());
            queue.push(inner);
            json!({ "$ref": reference })
        }
        Kind::Enum(kind) => json!({
            "type": "string",
            "enum": kind.values().map(|value| value.name().to_owned()).collect::<Vec<_>>(),
        }),
        Kind::Bool => json!({ "type": "boolean" }),
        Kind::Double | Kind::Float => json!({ "type": "number" }),
        Kind::Int32 | Kind::Uint32 | Kind::Sint32 | Kind::Fixed32 | Kind::Sfixed32 => {
            json!({ "type": "integer" })
        }
        _ => json!({ "type": "string" }),
    }
}
