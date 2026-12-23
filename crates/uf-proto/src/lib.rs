//! Schémas protobuf et messages gRPC dynamiques (plan 47), sans disque ni réseau :
//! compilation des `.proto`, descripteurs, server reflection, JSON ↔ protobuf,
//! exemples, schéma JSON et détails d'erreur.

mod reflection;
mod schema;
mod shape;
mod status;

pub use reflection::{Answer, REFLECTION_SERVICES, Reflection};
pub use schema::{Method, MethodInfo, Schema, ServiceInfo};
pub use status::{RpcStatus, code_name, http_status, status};
