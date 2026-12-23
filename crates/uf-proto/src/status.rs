//! Statut d'un appel et ses détails (`google.rpc.Status`).

use std::sync::OnceLock;

use base64::Engine as _;
use prost::Message;
use serde_json::{Map, Value, json};

use crate::schema::{Schema, decode_json};

/// Statut final d'un appel.
#[derive(Debug, Clone, PartialEq)]
pub struct RpcStatus {
    pub code: u32,
    pub message: String,
    /// Détails décodés, avec leur `@type`.
    pub details: Vec<Value>,
}

impl RpcStatus {
    pub fn new(code: u32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: Vec::new(),
        }
    }

    pub fn is_ok(&self) -> bool {
        self.code == 0
    }

    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "name": code_name(self.code),
            "message": self.message,
            "details": self.details,
        })
    }
}

/// Nom d'un code, comme dans la spécification.
pub fn code_name(code: u32) -> &'static str {
    const NAMES: [&str; 17] = [
        "OK",
        "CANCELLED",
        "UNKNOWN",
        "INVALID_ARGUMENT",
        "DEADLINE_EXCEEDED",
        "NOT_FOUND",
        "ALREADY_EXISTS",
        "PERMISSION_DENIED",
        "RESOURCE_EXHAUSTED",
        "FAILED_PRECONDITION",
        "ABORTED",
        "OUT_OF_RANGE",
        "UNIMPLEMENTED",
        "INTERNAL",
        "UNAVAILABLE",
        "DATA_LOSS",
        "UNAUTHENTICATED",
    ];
    NAMES.get(code as usize).copied().unwrap_or("UNKNOWN")
}

/// Statut HTTP équivalent (`google.rpc.Code`) : tests, historique et bilans
/// parlent la même langue que les autres requêtes.
pub fn http_status(code: u32) -> u16 {
    match code {
        0 => 200,
        1 => 499,
        3 | 9 | 11 => 400,
        4 => 504,
        5 => 404,
        6 | 10 => 409,
        7 => 403,
        8 => 429,
        12 => 501,
        14 => 503,
        16 => 401,
        _ => 500,
    }
}

#[derive(Clone, PartialEq, Message)]
struct Wire {
    #[prost(int32, tag = "1")]
    code: i32,
    #[prost(string, tag = "2")]
    message: String,
    #[prost(message, repeated, tag = "3")]
    details: Vec<prost_types::Any>,
}

fn common() -> &'static Schema {
    static COMMON: OnceLock<Schema> = OnceLock::new();
    COMMON.get_or_init(|| {
        Schema::compile("google/rpc/error_details.proto", &|path| {
            (path == "google/rpc/error_details.proto")
                .then(|| include_bytes!("../protos/error_details.proto").to_vec())
        })
        .expect("définitions fournies")
    })
}

/// Statut à partir des trailers : `details` est `grpc-status-details-bin` décodé.
pub fn status(code: u32, message: String, details: Option<&[u8]>, schema: &Schema) -> RpcStatus {
    let details = details
        .and_then(|bytes| Wire::decode(bytes).ok())
        .map(|wire| wire.details.iter().map(|any| detail(any, schema)).collect())
        .unwrap_or_default();
    RpcStatus {
        code,
        message,
        details,
    }
}

fn detail(any: &prost_types::Any, schema: &Schema) -> Value {
    let name = any.type_url.rsplit('/').next().unwrap_or_default();
    let mut out = Map::new();
    out.insert("@type".into(), json!(any.type_url));
    let decoded = [schema, common()]
        .into_iter()
        .find_map(|schema| schema.pool().get_message_by_name(name))
        .and_then(|message| decode_json(message, &any.value).ok());
    match decoded {
        Some(Value::Object(fields)) => out.extend(fields),
        Some(value) => {
            out.insert("value".into(), value);
        }
        // Type inconnu : ses octets, plutôt que rien.
        None => {
            let bytes = base64::engine::general_purpose::STANDARD.encode(&any.value);
            out.insert("value".into(), json!(bytes));
        }
    }
    Value::Object(out)
}
