//! Server reflection (`v1`, puis `v1alpha`) : messages du protocole et descripteurs
//! reçus. Le réseau est à l'appelant.

use std::collections::{BTreeMap, HashMap};

use prost::Message;
use prost_reflect::DescriptorPool;
use prost_types::{DescriptorProto, FileDescriptorProto};
use uf_model::CoreError;

use crate::schema::Schema;

/// Services à essayer, dans l'ordre : les messages sont les mêmes.
pub const REFLECTION_SERVICES: [&str; 2] = [
    "grpc.reflection.v1.ServerReflection",
    "grpc.reflection.v1alpha.ServerReflection",
];

/// Fichiers décrits par un serveur au-delà desquels on renonce.
const MAX_FILES: usize = 20_000;

#[derive(Clone, PartialEq, Message)]
struct Request {
    #[prost(string, tag = "1")]
    host: String,
    #[prost(oneof = "Ask", tags = "3, 4, 7")]
    ask: Option<Ask>,
}

#[derive(Clone, PartialEq, prost::Oneof)]
enum Ask {
    #[prost(string, tag = "3")]
    FileByName(String),
    #[prost(string, tag = "4")]
    FileOfSymbol(String),
    #[prost(string, tag = "7")]
    ListServices(String),
}

#[derive(Clone, PartialEq, Message)]
struct Response {
    #[prost(oneof = "Reply", tags = "4, 6, 7")]
    reply: Option<Reply>,
}

#[derive(Clone, PartialEq, prost::Oneof)]
enum Reply {
    #[prost(message, tag = "4")]
    Files(Files),
    #[prost(message, tag = "6")]
    Services(Services),
    #[prost(message, tag = "7")]
    Error(ErrorReply),
}

#[derive(Clone, PartialEq, Message)]
struct Files {
    #[prost(bytes = "vec", repeated, tag = "1")]
    files: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
struct Services {
    #[prost(message, repeated, tag = "1")]
    services: Vec<Service>,
}

#[derive(Clone, PartialEq, Message)]
struct Service {
    #[prost(string, tag = "1")]
    name: String,
}

#[derive(Clone, PartialEq, Message)]
struct ErrorReply {
    #[prost(int32, tag = "1")]
    code: i32,
    #[prost(string, tag = "2")]
    message: String,
}

/// Réponse du serveur à une question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Services(Vec<String>),
    /// Descripteurs gardés par [`Reflection`].
    Files,
}

/// Descripteurs rassemblés au fil des réponses.
#[derive(Debug, Default)]
pub struct Reflection {
    files: BTreeMap<String, FileDescriptorProto>,
}

fn refused(message: impl std::fmt::Display) -> CoreError {
    CoreError::new("grpc-reflection-failed").arg("message", message.to_string())
}

fn ask(ask: Ask) -> Vec<u8> {
    Request {
        host: String::new(),
        ask: Some(ask),
    }
    .encode_to_vec()
}

impl Reflection {
    pub fn list_services() -> Vec<u8> {
        ask(Ask::ListServices("*".into()))
    }

    /// Fichier qui déclare `symbol` (un service).
    pub fn file_of(symbol: &str) -> Vec<u8> {
        ask(Ask::FileOfSymbol(symbol.to_owned()))
    }

    pub fn file(name: &str) -> Vec<u8> {
        ask(Ask::FileByName(name.to_owned()))
    }

    pub fn read(&mut self, bytes: &[u8]) -> Result<Answer, CoreError> {
        match Response::decode(bytes).map_err(refused)?.reply {
            Some(Reply::Services(list)) => Ok(Answer::Services(
                list.services.into_iter().map(|s| s.name).collect(),
            )),
            Some(Reply::Files(list)) => {
                for bytes in &list.files {
                    let file = FileDescriptorProto::decode(&bytes[..]).map_err(refused)?;
                    self.files.insert(file.name().to_owned(), file);
                }
                if self.files.len() > MAX_FILES {
                    return Err(refused("too many files"));
                }
                Ok(Answer::Files)
            }
            Some(Reply::Error(error)) => {
                Err(refused(format!("{} ({})", error.message, error.code)))
            }
            None => Err(refused("empty response")),
        }
    }

    /// Imports à demander encore. Les types connus de Google sont fournis :
    /// certains serveurs ne savent pas les décrire.
    pub fn missing(&mut self) -> Vec<String> {
        loop {
            let absent: Vec<String> = self
                .files
                .values()
                .flat_map(|file| &file.dependency)
                .filter(|name| !self.files.contains_key(*name))
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let global = DescriptorPool::global();
            let known: Vec<FileDescriptorProto> = absent
                .iter()
                .filter_map(|name| global.get_file_by_name(name))
                .map(|file| file.file_descriptor_proto().clone())
                .collect();
            if known.is_empty() {
                return absent;
            }
            for file in known {
                self.files.insert(file.name().to_owned(), file);
            }
        }
    }

    pub fn finish(mut self) -> Result<Schema, CoreError> {
        self.link();
        let mut pool = DescriptorPool::new();
        pool.add_file_descriptor_protos(self.files.into_values())
            .map_err(|error| refused(format!("{error:?}")))?;
        Ok(Schema::new(pool))
    }

    /// Rétablit les imports que des serveurs omettent (`@grpc/reflection` de Node :
    /// grpc-node#2595), d'après les types que chaque fichier utilise.
    fn link(&mut self) {
        let mut homes: HashMap<String, String> = HashMap::new();
        for file in self.files.values() {
            for name in declared(file) {
                homes.insert(name, file.name().to_owned());
            }
        }
        for file in self.files.values_mut() {
            for (scope, reference) in references(file) {
                if let Some(home) = resolve(&homes, &scope, &reference)
                    && home != file.name()
                    && !file.dependency.contains(home)
                {
                    file.dependency.push(home.clone());
                }
            }
        }
    }
}

fn dotted(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_owned()
    } else {
        format!("{scope}.{name}")
    }
}

/// Messages d'un fichier, imbriqués compris, avec leur nom complet.
fn messages(file: &FileDescriptorProto) -> Vec<(String, &DescriptorProto)> {
    let mut queue: Vec<(String, &DescriptorProto)> = file
        .message_type
        .iter()
        .map(|message| (dotted(file.package(), message.name()), message))
        .collect();
    let mut at = 0;
    while at < queue.len() {
        let (name, message) = queue[at].clone();
        queue.extend(
            message
                .nested_type
                .iter()
                .map(|inner| (dotted(&name, inner.name()), inner)),
        );
        at += 1;
    }
    queue
}

/// Messages et énumérations déclarés, noms complets.
fn declared(file: &FileDescriptorProto) -> Vec<String> {
    let mut out: Vec<String> = file
        .enum_type
        .iter()
        .map(|kind| dotted(file.package(), kind.name()))
        .collect();
    for (name, message) in messages(file) {
        out.extend(
            message
                .enum_type
                .iter()
                .map(|kind| dotted(&name, kind.name())),
        );
        out.push(name);
    }
    out
}

/// Types utilisés : `(portée, nom écrit)`.
fn references(file: &FileDescriptorProto) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |scope: &str, name: Option<&String>| {
        if let Some(name) = name {
            out.push((scope.to_owned(), name.clone()));
        }
    };
    for (scope, message) in messages(file) {
        for field in message.field.iter().chain(&message.extension) {
            add(&scope, field.type_name.as_ref());
            add(&scope, field.extendee.as_ref());
        }
    }
    for field in &file.extension {
        add(file.package(), field.type_name.as_ref());
        add(file.package(), field.extendee.as_ref());
    }
    for method in file.service.iter().flat_map(|service| &service.method) {
        add(file.package(), method.input_type.as_ref());
        add(file.package(), method.output_type.as_ref());
    }
    out
}

/// Fichier d'un type : `.nom.complet`, ou nom relatif cherché de la portée vers la
/// racine.
fn resolve<'a>(
    homes: &'a HashMap<String, String>,
    scope: &str,
    reference: &str,
) -> Option<&'a String> {
    if let Some(full) = reference.strip_prefix('.') {
        return homes.get(full);
    }
    let mut scope = scope;
    loop {
        if let Some(home) = homes.get(&dotted(scope, reference)) {
            return Some(home);
        }
        if scope.is_empty() {
            return None;
        }
        scope = scope.rsplit_once('.').map_or("", |(parent, _)| parent);
    }
}
