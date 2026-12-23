//! Compilation, messages et reflection, sur le `.proto` du backend de test.

use std::path::{Path, PathBuf};

use prost::Message;
use serde_json::{Value, json};
use uf_proto::{Answer, Reflection, Schema, http_status, status};

fn protos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/server/protos")
}

/// Collection dont `protos/` contient les fichiers du backend.
fn read(path: &str) -> Option<Vec<u8>> {
    std::fs::read(protos().join(path.strip_prefix("protos/")?)).ok()
}

fn orders() -> Schema {
    Schema::compile("protos/orders.proto", &read).unwrap()
}

#[test]
fn compiles_with_imports_and_describes_methods() {
    let services = orders().services();
    assert_eq!(services.len(), 1);
    assert_eq!(services[0].name, "orders.v1.OrderService");
    let modes: Vec<_> = services[0]
        .methods
        .iter()
        .map(|m| (&*m.name, m.client_streaming, m.server_streaming))
        .collect();
    assert_eq!(
        modes,
        [
            ("GetOrder", false, false),
            ("WatchOrders", false, true),
            ("RecordLines", true, false),
            ("Chat", true, true),
            ("Inspect", false, false),
        ]
    );
    assert!(
        services[0].methods[0]
            .doc
            .as_deref()
            .unwrap()
            .starts_with("Rend une commande")
    );
}

#[test]
fn finds_imports_from_any_parent_directory() {
    let files = [
        (
            "protos/shop/v1/api.proto",
            "syntax=\"proto3\"; package shop; import \"shop/v1/item.proto\"; import \"google/api/annotations.proto\";\
             service S { rpc Get(Item) returns (Item) { option (google.api.http) = { get: \"/x\" }; } }",
        ),
        (
            "protos/shop/v1/item.proto",
            "syntax=\"proto3\"; package shop; import \"base.proto\"; message Item { Base base = 1; }",
        ),
        (
            "protos/base.proto",
            "syntax=\"proto3\"; message Base { bool ok = 1; }",
        ),
    ];
    let read = |path: &str| {
        files
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| text.as_bytes().to_vec())
    };
    let schema = Schema::compile("protos/shop/v1/api.proto", &read).unwrap();
    assert_eq!(
        schema.method("shop.S", "Get").unwrap().sample(),
        "{\n  \"base\": {\n    \"ok\": false\n  }\n}"
    );
    // Relu depuis la copie hors ligne.
    let copy = Schema::decode(&schema.encode()).unwrap();
    assert_eq!(copy.services(), schema.services());
}

#[test]
fn reports_where_a_proto_is_wrong() {
    let one = |text: &'static str| {
        Schema::compile("a.proto", &move |path| {
            (path == "a.proto").then(|| text.as_bytes().to_vec())
        })
        .unwrap_err()
    };
    let message = |error: uf_model::CoreError| format!("{:?}", error.args["message"]);
    let error = one("syntax = \"proto3\";\nmessage A { strin x = 1; }");
    assert_eq!(error.code, "grpc-proto-invalid");
    assert!(message(error).contains("a.proto:2:13"));
    let error = one("syntax = \"proto3\";\nimport \"b.proto\";");
    assert!(message(error).contains("import 'b.proto' not found"));
    assert_eq!(
        Schema::compile("no.proto", &|_| None).unwrap_err().code,
        "grpc-proto-missing"
    );
    let deep = "message A {".repeat(100_000);
    let deep: &'static str = Box::leak(deep.into_boxed_str());
    assert_eq!(one(deep).code, "grpc-proto-invalid");
}

#[test]
fn converts_messages_both_ways() {
    let schema = orders();
    let get = schema.method("orders.v1.OrderService", "GetOrder").unwrap();
    assert_eq!(get.encode(r#"{ "id": "a1" }"#).unwrap(), b"\x0a\x02a1");
    assert_eq!(get.encode("").unwrap(), b"");
    let error = get.encode("{\n  \"idd\": 1\n}").unwrap_err();
    assert_eq!(error.code, "grpc-message-invalid");
    assert_eq!(error.args["line"], 2.into());
    assert_eq!(get.encode("{} x").unwrap_err().code, "grpc-message-invalid");
    let order: Value = serde_json::from_str(&get.decode(b"\x0a\x02a1\x38\x05").unwrap()).unwrap();
    assert_eq!(order["id"], "a1");
    assert_eq!(order["sequence"], "5");
    assert_eq!(order["state"], "ORDER_STATE_UNSPECIFIED");
    assert_eq!(
        get.decode(b"\x0a\xff").unwrap_err().code,
        "grpc-response-invalid"
    );
    assert_eq!(
        schema
            .method("orders.v1.OrderService", "No")
            .unwrap_err()
            .code,
        "grpc-method-unknown"
    );
}

#[test]
fn a_sample_is_a_valid_message() {
    let schema = orders();
    for service in schema.services() {
        for info in service.methods {
            let method = schema.method(&service.name, &info.name).unwrap();
            method.encode(&method.sample()).unwrap();
        }
    }
    let recursive = "syntax=\"proto3\"; import \"google/protobuf/struct.proto\"; import \"google/protobuf/any.proto\";\
        import \"google/protobuf/duration.proto\"; import \"google/protobuf/wrappers.proto\"; import \"google/protobuf/field_mask.proto\";\
        message Node { Node next = 1; repeated Node children = 2; map<int64, Node> named = 3; google.protobuf.Value any = 4;\
          google.protobuf.Struct s = 5; google.protobuf.Any a = 6; google.protobuf.Duration d = 7; google.protobuf.Int64Value w = 8;\
          google.protobuf.FieldMask m = 9; bytes b = 10; double f = 11; map<bool, uint64> flags = 12; google.protobuf.BoolValue v = 13; }\
        service S { rpc M(Node) returns (Node); }";
    let schema = Schema::compile("a.proto", &|path| {
        (path == "a.proto").then(|| recursive.as_bytes().to_vec())
    })
    .unwrap();
    let method = schema.method("S", "M").unwrap();
    method.encode(&method.sample()).unwrap();
}

#[test]
fn json_schema_follows_references() {
    let schema = orders();
    let method = schema.method("orders.v1.OrderService", "GetOrder").unwrap();
    assert_eq!(
        method.json_schema(),
        json!({
            "$ref": "#/$defs/orders.v1.GetOrderRequest",
            "$defs": { "orders.v1.GetOrderRequest": {
                "type": "object",
                "properties": { "id": { "type": "string", "description": "Identifiant de la commande." } },
                "additionalProperties": false,
            } },
        })
    );
}

#[test]
fn decodes_known_and_unknown_error_details() {
    // google.rpc.Status { details: [ErrorInfo { reason: "R" }, inconnu.X] }
    let any = |url: &str, value: &[u8]| {
        prost_types::Any {
            type_url: url.into(),
            value: value.to_vec(),
        }
        .encode_to_vec()
    };
    let mut bytes = vec![0x08, 5];
    for detail in [
        any("type.googleapis.com/google.rpc.ErrorInfo", b"\x0a\x01R"),
        any("type.googleapis.com/x.Unknown", b"\x01"),
    ] {
        bytes.extend([0x1a, detail.len() as u8]);
        bytes.extend(detail);
    }
    let found = status(5, "absent".into(), Some(&bytes), &orders()).to_json();
    assert_eq!(found["name"], "NOT_FOUND");
    assert_eq!(found["details"][0]["reason"], "R");
    assert_eq!(
        found["details"][1],
        json!({ "@type": "type.googleapis.com/x.Unknown", "value": "AQ==" })
    );
    assert_eq!(http_status(5), 404);
}

#[test]
fn gathers_the_files_of_a_server() {
    let set = prost_types::FileDescriptorSet::decode(&orders().encode()[..]).unwrap();
    let file = |name: &str| {
        let file = set.file.iter().find(|f| f.name() == name).unwrap();
        let bytes = file.encode_to_vec();
        // ServerReflectionResponse { file_descriptor_response: { file: [bytes] } }
        let mut inner = vec![0x0a];
        prost::encode_length_delimiter(bytes.len(), &mut inner).unwrap();
        inner.extend(bytes);
        let mut out = vec![0x22];
        prost::encode_length_delimiter(inner.len(), &mut out).unwrap();
        out.extend(inner);
        out
    };
    let mut reflection = Reflection::default();
    assert_eq!(
        reflection.read(&file("orders.proto")).unwrap(),
        Answer::Files
    );
    assert_eq!(reflection.missing(), ["common/money.proto"]);
    reflection.read(&file("common/money.proto")).unwrap();
    assert!(reflection.missing().is_empty());
    let schema = reflection.finish().unwrap();
    assert_eq!(schema.services(), orders().services());
    // { list_services_response: { service: [{ name: "a.B" }] } }
    assert_eq!(
        Reflection::default()
            .read(b"\x32\x07\x0a\x05\x0a\x03a.B")
            .unwrap(),
        Answer::Services(vec!["a.B".into()])
    );
    assert_eq!(
        Reflection::default()
            .read(b"\x3a\x02\x08\x05")
            .unwrap_err()
            .code,
        "grpc-reflection-failed"
    );
}
