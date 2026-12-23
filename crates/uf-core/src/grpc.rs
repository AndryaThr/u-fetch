//! gRPC (plan 47) : adresse d'un appel, schéma lu dans la collection ou demandé au
//! serveur, description pour l'interface. L'appel lui-même est une session
//! ([`crate::realtime`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use uf_model::CoreError;
pub use uf_model::protocol::GrpcRequest;
use uf_proto::Schema;
use uf_store::file::Item;
use uf_store::storage::Storage;

use crate::runner::{Pipeline, SendContext};
use crate::settings::JsonValue;

/// Préfixe d'une adresse dont le schéma n'est connu qu'après rendu des variables.
const AUTO: &str = "grpc+auto://";
const TLS: &str = "grpc+tls://";
const PLAIN: &str = "grpc+plain://";

/// Adresse de l'appel, variables non rendues ; lue par [`http_url`].
pub(crate) fn address(request: &GrpcRequest) -> String {
    let marker = match request.settings.as_ref().and_then(|s| s.tls) {
        None => AUTO,
        Some(true) => TLS,
        Some(false) => PLAIN,
    };
    format!(
        "{marker}{}/{}/{}",
        request.url.trim().trim_end_matches('/'),
        request.service.trim(),
        request.method.trim()
    )
}

/// `http(s)://` d'une adresse gRPC rendue ; `None` si ce n'en est pas une.
/// TLS : réglage, sinon schéma de l'URL, sinon port 443.
pub(crate) fn http_url(url: &str) -> Option<String> {
    let (marker, rest) = [AUTO, TLS, PLAIN]
        .into_iter()
        .find_map(|marker| Some((marker, url.strip_prefix(marker)?)))?;
    let (scheme, rest) = match rest.split_once("://") {
        // Un `://` plus loin appartient au chemin.
        Some((scheme, after)) if !scheme.contains('/') => (scheme.to_ascii_lowercase(), after),
        _ => (String::new(), rest),
    };
    let host = rest.split('/').next().unwrap_or_default();
    let tls = match (marker, &*scheme) {
        (TLS, _) => true,
        (PLAIN, _) => false,
        (_, "grpcs" | "https") => true,
        (_, "grpc" | "http") => false,
        _ => host.ends_with(":443"),
    };
    Some(format!("{}://{rest}", if tls { "https" } else { "http" }))
}

/// Compile un `.proto` de la collection, ou lit des descripteurs compilés.
pub fn schema(storage: &dyn Storage, path: &str) -> Result<Schema, CoreError> {
    let path = path.trim().replace('\\', "/");
    let path = path.trim_start_matches("./");
    Schema::compile(path, &|path| storage.read(path).ok())
}

/// Schémas donnés par les serveurs pendant la session de l'application, par
/// requête : ils servent à écrire les messages, jamais à l'appel lui-même.
#[derive(Debug, Default)]
pub struct Reflected(Mutex<HashMap<String, Arc<Schema>>>);

impl Reflected {
    fn get(&self, id: &str) -> Option<Arc<Schema>> {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.get(id).cloned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GrpcService {
    pub name: String,
    pub methods: Vec<GrpcMethod>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GrpcMethod {
    pub name: String,
    pub doc: Option<String>,
    pub client_streaming: bool,
    pub server_streaming: bool,
}

/// Message d'une méthode : exemple et schéma JSON pour la complétion.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GrpcMessage {
    pub sample: String,
    pub schema: JsonValue,
}

/// Schéma d'une requête sans réseau : son `.proto`, sinon le dernier donné par le
/// serveur.
fn known(
    storage: &dyn Storage,
    request: &GrpcRequest,
    reflected: &Reflected,
) -> Result<Option<Arc<Schema>>, CoreError> {
    match request.proto.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(proto) => schema(storage, proto).map(|schema| Some(Arc::new(schema))),
        None => Ok(reflected.get(&request.id)),
    }
}

/// Services connus ; `None` : le schéma reste à demander au serveur ([`reflect`]).
pub fn describe(
    storage: &dyn Storage,
    request: &GrpcRequest,
    reflected: &Reflected,
) -> Result<Option<Vec<GrpcService>>, CoreError> {
    let Some(schema) = known(storage, request, reflected)? else {
        return Ok(None);
    };
    let services = schema.services().into_iter().map(|service| GrpcService {
        name: service.name,
        methods: service
            .methods
            .into_iter()
            .map(|method| GrpcMethod {
                name: method.name,
                doc: method.doc,
                client_streaming: method.client_streaming,
                server_streaming: method.server_streaming,
            })
            .collect(),
    });
    Ok(Some(services.collect()))
}

/// Exemple et schéma du message de la méthode choisie ; `None` si le schéma n'est
/// pas connu.
pub fn message(
    storage: &dyn Storage,
    request: &GrpcRequest,
    reflected: &Reflected,
) -> Result<Option<GrpcMessage>, CoreError> {
    let Some(schema) = known(storage, request, reflected)? else {
        return Ok(None);
    };
    let method = schema.method(request.service.trim(), request.method.trim())?;
    Ok(Some(GrpcMessage {
        sample: method.sample(),
        schema: JsonValue(method.json_schema()),
    }))
}

/// Demande son schéma au serveur, avec les métadonnées et l'auth de la requête.
pub fn reflect(
    pipeline: &Pipeline<'_>,
    path: &str,
    request: &GrpcRequest,
    context: &SendContext<'_>,
    reflected: &Reflected,
) -> Result<(), CoreError> {
    let realtime = pipeline
        .realtime
        .as_ref()
        .ok_or_else(|| CoreError::new("realtime-not-open"))?;
    // Aucun script : ce n'est pas l'appel.
    let context = SendContext {
        scripts: false,
        ..context.clone()
    };
    let item = Item::Grpc(request.clone());
    let prepared = pipeline.prepare(path, &item, &context, &mut |_| {})?;
    let schema = realtime.engine.reflect(&prepared.resolved)?;
    let mut known = reflected.0.lock().unwrap_or_else(PoisonError::into_inner);
    known.insert(request.id.clone(), Arc::new(schema));
    Ok(())
}

/// Copie hors ligne du schéma donné par le serveur, dans `protos/` ; rend son
/// chemin.
pub fn save_schema(
    storage: &dyn Storage,
    request: &GrpcRequest,
    reflected: &Reflected,
) -> Result<String, CoreError> {
    let schema = reflected
        .get(&request.id)
        .ok_or_else(|| CoreError::new("grpc-reflection-none"))?;
    let name: String = request
        .service
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches(['.', '-']);
    let path = format!(
        "protos/{}.protoset",
        if name.is_empty() { "services" } else { name }
    );
    storage.write(&path, &schema.encode()).map_err(|error| {
        CoreError::new("grpc-schema-write")
            .arg("path", path.as_str())
            .arg("message", error.to_string())
    })?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::http_url;

    #[test]
    fn tls_follows_the_setting_the_scheme_then_the_port() {
        let url = |text: &str| http_url(text).unwrap();
        assert_eq!(url("grpc+auto://api:443/a.B/C"), "https://api:443/a.B/C");
        assert_eq!(url("grpc+auto://api:50051/a.B/C"), "http://api:50051/a.B/C");
        assert_eq!(url("grpc+auto://grpcs://api/a.B/C"), "https://api/a.B/C");
        assert_eq!(url("grpc+plain://grpcs://api/a.B/C"), "http://api/a.B/C");
        assert_eq!(url("grpc+tls://[::1]:9/a.B/C"), "https://[::1]:9/a.B/C");
        assert_eq!(http_url("https://api"), None);
    }
}
