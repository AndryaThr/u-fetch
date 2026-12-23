//! Requêtes des autres protocoles (plans 41 à 48) dans l'IR : WebSocket, SSE,
//! Socket.IO, gRPC et MQTT. Les importeurs décrivent la requête en JSON, avec les
//! clés du fichier ; les formats exportables n'ont rien d'équivalent.

use serde_json::{Value, json};
use uf_model::collection::GraphqlTransport;
use uf_model::collection::{AuthConfig, KeyValue};
use uf_model::protocol::{GrpcRequest, MqttRequest, SioRequest, SseRequest, WsRequest};
use uf_model::record::{FromNode, ToNode};

use crate::common::compact;
use crate::ir::{Ids, Import, ImportItem, Note, json_to_node, node_to_json};

/// Requête d'un autre protocole que HTTP.
#[derive(Debug, Clone, PartialEq)]
pub enum Live {
    Ws(WsRequest),
    Sse(SseRequest),
    Sio(SioRequest),
    Grpc(GrpcRequest),
    Mqtt(MqttRequest),
}

/// Protocole d'une requête à construire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Ws,
    Sse,
    Sio,
    Grpc,
    Mqtt,
}

impl Live {
    pub fn name(&self) -> &str {
        match self {
            Live::Ws(r) => &r.name,
            Live::Sse(r) => &r.name,
            Live::Sio(r) => &r.name,
            Live::Grpc(r) => &r.name,
            Live::Mqtt(r) => &r.name,
        }
    }
}

/// Requête décrite par `fields` (clés du fichier ; `null` et
/// listes vides : absents). Une description invalide est dite au rapport.
pub fn item(
    protocol: Protocol,
    name: &str,
    location: &str,
    mut fields: Value,
    ids: Ids<'_>,
    import: &mut Import,
) -> Option<ImportItem> {
    fields["format"] = json!(uf_model::collection::FORMAT);
    fields["id"] = json!(ids());
    fields["name"] = json!(name);
    let node = json_to_node(&compact(fields));
    let item = match protocol {
        Protocol::Ws => WsRequest::from_node(node, "").map(Live::Ws),
        Protocol::Sse => SseRequest::from_node(node, "").map(Live::Sse),
        Protocol::Sio => SioRequest::from_node(node, "").map(Live::Sio),
        Protocol::Grpc => GrpcRequest::from_node(node, "").map(Live::Grpc),
        Protocol::Mqtt => MqttRequest::from_node(node, "").map(Live::Mqtt),
    };
    match item {
        Ok(item) => {
            import.report.imported += 1;
            Some(ImportItem::Live(Box::new(item)))
        }
        Err(error) => {
            import
                .report
                .ignored
                .push(Note::new(location, "item-unsupported").arg("type", error.code));
            None
        }
    }
}

/// Lignes nom/valeur, telles que le fichier les écrit.
pub fn rows(pairs: &[KeyValue]) -> Value {
    pairs.iter().map(|p| node_to_json(&p.to_node())).collect()
}

pub fn auth(auth: Option<&AuthConfig>) -> Value {
    auth.map_or(Value::Null, |a| node_to_json(&a.to_node()))
}

/// Message enregistré : JSON s'il en est un.
pub fn message(name: &str, text: &str) -> Value {
    let structured = serde_json::from_str::<Value>(text)
        .is_ok_and(|value| value.is_object() || value.is_array());
    json!({
        "name": name,
        "type": if structured { "json" } else { "text" },
        "content": text,
    })
}

/// `paquet.Service/Methode` (barre initiale facultative) → service et méthode.
pub fn grpc_method(path: &str) -> (String, String) {
    let path = path.trim_matches('/');
    let (service, method) = path.rsplit_once('/').unwrap_or((path, ""));
    (service.to_owned(), method.to_owned())
}

/// Éléments sans les requêtes [`Live`], chacune dite au rapport : aucun format
/// d'export n'en a l'équivalent.
pub(crate) fn without(items: &[ImportItem], path: &str, lost: &mut Vec<Note>) -> Vec<ImportItem> {
    items
        .iter()
        .filter_map(|item| {
            let location = format!("{path}/{}", item.name());
            match item {
                ImportItem::Live(live) => {
                    let kind = match live.as_ref() {
                        Live::Ws(_) => "WebSocket",
                        Live::Sse(_) => "SSE",
                        Live::Sio(_) => "Socket.IO",
                        Live::Grpc(_) => "gRPC",
                        Live::Mqtt(_) => "MQTT",
                    };
                    lost.push(Note::new(location, "item-unsupported").arg("type", kind));
                    None
                }
                ImportItem::Graphql(gql)
                    if matches!(gql.transport, GraphqlTransport::Ws | GraphqlTransport::Sse) =>
                {
                    lost.push(
                        Note::new(location, "item-unsupported").arg("type", "GraphQL subscription"),
                    );
                    None
                }
                ImportItem::Folder { folder, children } => Some(ImportItem::Folder {
                    folder: folder.clone(),
                    children: without(children, &location, lost),
                }),
                ImportItem::Soap(soap) => {
                    let kept = soap.soap.as_ref().is_none_or(|o| {
                        o.security.is_none() && o.addressing.is_none() && o.attachments.is_empty()
                    });
                    if !kept {
                        lost.push(Note::new(location, "lost-soap"));
                    }
                    Some(item.clone())
                }
                other => Some(other.clone()),
            }
        })
        .collect()
}
