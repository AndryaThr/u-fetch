//! JSON Schema des profils (`schemas/profile.schema.json`), tiré des options :
//! il ne peut pas les contredire.

use std::any::TypeId;

use clap::{Arg, Command};
use serde_json::{Map, Value, json};

use crate::profile::{arguments, is_flag, is_list, is_pair, key_of};

fn property(arg: &Arg) -> Value {
    let kind = arg.get_value_parser().type_id();
    let one = if is_flag(arg) {
        json!({ "type": "boolean" })
    } else if is_pair(arg) {
        json!({ "type": "object", "additionalProperties": { "type": ["string", "number", "boolean"] } })
    } else if kind == TypeId::of::<u16>()
        || kind == TypeId::of::<u32>()
        || kind == TypeId::of::<u64>()
    {
        json!({ "type": "integer", "minimum": 0 })
    } else {
        let values: Vec<String> = arg
            .get_possible_values()
            .iter()
            .map(|value| value.get_name().to_owned())
            .collect();
        if values.is_empty() {
            json!({ "type": "string" })
        } else {
            json!({ "enum": values })
        }
    };
    let mut schema = if is_list(arg) && !is_pair(arg) {
        json!({ "anyOf": [one.clone(), { "type": "array", "items": one }] })
    } else {
        one
    };
    if let (Value::Object(map), Some(help)) = (&mut schema, arg.get_help()) {
        map.insert("description".into(), help.to_string().into());
    }
    schema
}

/// Un cas par commande : sans `command`, un profil sert à toute commande qui
/// connaît ses clés, d'où `anyOf` et non `oneOf`.
pub fn profile(root: &Command) -> Value {
    let commands: Vec<Value> = crate::args::paths(root)
        .into_iter()
        .filter(|path| path != &["configure"])
        .map(|path| {
            let mut properties = Map::new();
            properties.insert("$schema".into(), json!({ "type": "string" }));
            properties.insert("command".into(), json!({ "const": path.join(" ") }));
            for arg in arguments(root, &path) {
                properties.insert(key_of(arg), property(arg));
            }
            json!({
                "title": path.join(" "),
                "type": "object",
                "properties": properties,
                "additionalProperties": false,
            })
        })
        .collect();
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "ufetch profile",
        "anyOf": commands,
    })
}
