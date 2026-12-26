//! Les JSON Schemas commités (`schemas/*.json`, autocomplétion dans les IDE) doivent
//! correspondre aux types Rust. `UF_UPDATE_GENERATED=1` les réécrit (`cargo xtask gen`).

use std::path::Path;

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::Value;
use uf_model::automation::Automation;
use uf_model::collection::{
    Environment, Example, Folder, GraphqlRequest, Manifest, Request, SoapRequest,
};
use uf_model::load::LoadTest;
use uf_model::mock::MockRule;
use uf_model::note::Note;
use uf_model::protocol::{
    GrpcRequest, LlmRequest, McpRequest, MqttRequest, SioRequest, SseRequest, WsRequest,
};
use uf_model::settings::AppSettings;
use uf_model::snapshot::Snapshot;
use uf_model::theme::Theme;

fn render<T: JsonSchema>() -> String {
    let generator = SchemaSettings::draft2020_12().into_generator();
    let mut schema = serde_json::to_value(generator.into_root_schema_for::<T>()).unwrap();
    drop_null(&mut schema);
    serde_json::to_string_pretty(&schema).unwrap() + "\n"
}

/// Un champ facultatif est absent du fichier, jamais `null` : on retire les
/// variantes `null` que schemars ajoute aux `Option`.
fn drop_null(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Array(types)) = map.get_mut("type") {
                types.retain(|t| t != "null");
                if types.len() == 1 {
                    let single = types.remove(0);
                    map.insert("type".into(), single);
                }
            }
            if let Some(Value::Array(any)) = map.get("anyOf") {
                let kept: Vec<Value> = any
                    .iter()
                    .filter(|v| v.get("type").is_none_or(|t| t != "null"))
                    .cloned()
                    .collect();
                if kept.len() == 1 {
                    map.remove("anyOf");
                    if let Value::Object(inner) = &kept[0] {
                        for (k, v) in inner {
                            map.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
            map.values_mut().for_each(drop_null);
        }
        Value::Array(items) => items.iter_mut().for_each(drop_null),
        _ => {}
    }
}

#[test]
fn json_schemas_are_up_to_date() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
    let files = [
        ("manifest", render::<Manifest>()),
        ("folder", render::<Folder>()),
        ("request", render::<Request>()),
        ("soap", render::<SoapRequest>()),
        ("graphql", render::<GraphqlRequest>()),
        ("ws", render::<WsRequest>()),
        ("sse", render::<SseRequest>()),
        ("sio", render::<SioRequest>()),
        ("grpc", render::<GrpcRequest>()),
        ("mqtt", render::<MqttRequest>()),
        ("llm", render::<LlmRequest>()),
        ("mcp", render::<McpRequest>()),
        ("automation", render::<Automation>()),
        ("load", render::<LoadTest>()),
        ("mock", render::<MockRule>()),
        ("note", render::<Note>()),
        ("environment", render::<Environment>()),
        ("example", render::<Example>()),
        ("settings", render::<AppSettings>()),
        ("snapshot", render::<Snapshot>()),
        ("theme", render::<Theme>()),
    ];
    let update = std::env::var_os("UF_UPDATE_GENERATED").is_some();
    for (name, content) in files {
        let path = dir.join(format!("{name}.schema.json"));
        if update {
            std::fs::write(&path, &content).unwrap();
        } else {
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                current == content,
                "{} est périmé : lancer `cargo xtask gen`",
                path.display()
            );
        }
    }
}
