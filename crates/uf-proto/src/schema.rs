//! Schéma compilé : services, méthodes et conversion des messages.

use std::path::Path;

use prost_reflect::{
    DescriptorPool, DeserializeOptions, DynamicMessage, MessageDescriptor, MethodDescriptor,
    SerializeOptions,
};
use protox::file::{File, FileResolver, GoogleFileResolver};
use uf_model::CoreError;

use crate::shape;

/// Définitions fournies quand la collection ne les a pas.
const KNOWN: &[(&str, &str)] = &[
    (
        "google/api/annotations.proto",
        include_str!("../protos/annotations.proto"),
    ),
    (
        "google/api/http.proto",
        include_str!("../protos/http.proto"),
    ),
    (
        "google/rpc/status.proto",
        include_str!("../protos/status.proto"),
    ),
    (
        "google/rpc/error_details.proto",
        include_str!("../protos/error_details.proto"),
    ),
];

/// Fichiers et types connus d'un service.
#[derive(Debug, Clone)]
pub struct Schema {
    pool: DescriptorPool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceInfo {
    pub name: String,
    pub methods: Vec<MethodInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodInfo {
    pub name: String,
    pub client_streaming: bool,
    pub server_streaming: bool,
    /// Commentaire du `.proto`.
    pub doc: Option<String>,
}

/// Fichier trouvé, et son chemin dans la collection ; aucun pour une définition
/// fournie.
struct Source {
    file: File,
    path: Option<String>,
}

fn join(root: &str, name: &str) -> String {
    if root.is_empty() {
        name.to_owned()
    } else {
        format!("{root}/{name}")
    }
}

/// Fichier importé comme `name`, cherché dans `roots`, le premier d'abord.
fn find(
    roots: &[&str],
    name: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Source, protox::Error> {
    // Comme `protoc` : un import ne sort pas des dossiers donnés.
    if name.starts_with('/')
        || name.contains(['\\', ':'])
        || name.split('/').any(|part| part == "..")
    {
        return Err(protox::Error::file_not_found(name));
    }
    let known = |file| Ok(Source { file, path: None });
    // Les types connus viennent toujours du compilateur : une copie dans la
    // collection ne doit pas les définir deux fois.
    if name.starts_with("google/protobuf/")
        && let Ok(file) = GoogleFileResolver::new().open_file(name)
    {
        return known(file);
    }
    let found = roots.iter().find_map(|root| {
        let path = join(root, name);
        Some((read(&path)?, path))
    });
    if let Some((bytes, path)) = found {
        let source = String::from_utf8(bytes)
            .map_err(|_| protox::Error::new(format!("{name}: invalid UTF-8")))?;
        return Ok(Source {
            file: File::from_source(name, source.trim_start_matches('\u{feff}'))?,
            path: Some(path),
        });
    }
    match KNOWN.iter().find(|(known, _)| *known == name) {
        Some((_, source)) => known(File::from_source(name, source)?),
        None => Err(protox::Error::file_not_found(name)),
    }
}

fn invalid(error: impl std::fmt::Display) -> CoreError {
    CoreError::new("grpc-proto-invalid").arg("message", error.to_string())
}

fn compile_under(
    root: &str,
    name: &str,
    roots: &[&str],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<(DescriptorPool, Vec<(String, String)>), protox::Error> {
    // Le dossier retenu d'abord, puis les autres : un import se cherche partout.
    let mut order = vec![root];
    order.extend(roots.iter().filter(|other| **other != root));
    // `Compiler` demande un résolveur `'static` : les fichiers sont lus d'avance.
    let files = collect(&order, name, read)?;
    let sources = files
        .iter()
        .filter_map(|source| Some((source.file.name().to_owned(), source.path.clone()?)))
        .collect();
    let mut compiler = protox::Compiler::with_file_resolver(Loaded(files));
    compiler
        .include_imports(true)
        .include_source_info(true)
        .open_file(Path::new(name))?;
    Ok((compiler.descriptor_pool(), sources))
}

struct Loaded(Vec<Source>);

impl FileResolver for Loaded {
    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        self.0
            .iter()
            .find(|source| source.file.name() == name)
            .map(|source| source.file.clone())
            .ok_or_else(|| protox::Error::file_not_found(name))
    }
}

/// Lit `name` et ses imports, une fois chacun ; un import absent est signalé par
/// la compilation, avec sa ligne.
fn collect(
    roots: &[&str],
    name: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<Source>, protox::Error> {
    let mut out: Vec<Source> = Vec::new();
    let mut queue = vec![name.to_owned()];
    while let Some(name) = queue.pop() {
        if out.iter().any(|source| source.file.name() == name) {
            continue;
        }
        match find(roots, &name, read) {
            Ok(source) => {
                queue.extend(
                    source
                        .file
                        .file_descriptor_proto()
                        .dependency
                        .iter()
                        .cloned(),
                );
                out.push(source);
            }
            Err(error) if error.is_file_not_found() => {}
            Err(error) => return Err(error),
        }
    }
    Ok(out)
}

impl Schema {
    pub(crate) fn new(pool: DescriptorPool) -> Self {
        Self { pool }
    }

    /// Compile `main`, chemin dans la collection. Un import se cherche depuis
    /// chaque dossier parent : `protos/orders/v1/a.proto` importé comme
    /// `orders/v1/a.proto` se trouve depuis `protos`.
    pub fn compile(main: &str, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Self, CoreError> {
        Self::with_sources(main, read).map(|(schema, _)| schema)
    }

    /// Comme [`Schema::compile`], avec les fichiers lus : `(nom d'import, chemin)`,
    /// `main` le premier.
    pub fn with_sources(
        main: &str,
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<(Self, Vec<(String, String)>), CoreError> {
        let missing = || CoreError::new("grpc-proto-missing").arg("path", main);
        let bytes = read(main).ok_or_else(missing)?;
        if !main.to_ascii_lowercase().ends_with(".proto") {
            return Ok((
                Self::decode(&bytes)?,
                vec![(main.to_owned(), main.to_owned())],
            ));
        }
        let mut roots = Vec::new();
        let mut end = main.rfind('/');
        while let Some(at) = end {
            roots.push(&main[..at]);
            end = main[..at].rfind('/');
        }
        roots.push("");
        let mut failure: Option<protox::Error> = None;
        for root in &roots {
            let name = main[root.len()..].trim_start_matches('/');
            match compile_under(root, name, &roots, read) {
                Ok((pool, sources)) => return Ok((Self { pool }, sources)),
                // L'erreur la plus parlante : la première qui n'est pas due au
                // dossier de départ.
                Err(error) => {
                    if failure
                        .as_ref()
                        .is_none_or(|old| old.is_file_not_found() && !error.is_file_not_found())
                    {
                        failure = Some(error);
                    }
                }
            }
        }
        // `Debug` d'une erreur protox : fichier, ligne, colonne et message.
        Err(failure.map_or_else(missing, |error| invalid(format!("{error:?}"))))
    }

    /// Descripteurs déjà compilés (`.protoset`, `FileDescriptorSet`).
    pub fn decode(bytes: &[u8]) -> Result<Self, CoreError> {
        DescriptorPool::decode(bytes)
            .map(|pool| Self { pool })
            .map_err(invalid)
    }

    /// `FileDescriptorSet` de tout le schéma, relu par [`Schema::decode`].
    pub fn encode(&self) -> Vec<u8> {
        self.pool.encode_to_vec()
    }

    pub(crate) fn pool(&self) -> &DescriptorPool {
        &self.pool
    }

    pub fn services(&self) -> Vec<ServiceInfo> {
        let mut docs = shape::Docs::default();
        self.pool
            .services()
            .map(|service| ServiceInfo {
                name: service.full_name().to_owned(),
                methods: service
                    .methods()
                    .map(|method| MethodInfo {
                        name: method.name().to_owned(),
                        client_streaming: method.is_client_streaming(),
                        server_streaming: method.is_server_streaming(),
                        doc: docs.of(&service.parent_file(), method.path()),
                    })
                    .collect(),
            })
            .collect()
    }

    pub fn method(&self, service: &str, method: &str) -> Result<Method, CoreError> {
        let found = self
            .pool
            .get_service_by_name(service)
            .ok_or_else(|| CoreError::new("grpc-service-unknown").arg("service", service))?;
        found
            .methods()
            .find(|known| known.name() == method)
            .map(Method)
            .ok_or_else(|| {
                CoreError::new("grpc-method-unknown")
                    .arg("service", service)
                    .arg("method", method)
            })
    }
}

/// Méthode d'un service, et ses messages.
#[derive(Debug, Clone)]
pub struct Method(MethodDescriptor);

fn to_json(message: &DynamicMessage) -> Result<String, serde_json::Error> {
    let mut out = Vec::new();
    // Les champs vides sont montrés : `{}` ne dirait rien de la réponse.
    let options = SerializeOptions::new().skip_default_fields(false);
    message.serialize_with_options(&mut serde_json::Serializer::pretty(&mut out), &options)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub(crate) fn decode_json(
    message: MessageDescriptor,
    bytes: &[u8],
) -> Result<serde_json::Value, String> {
    let message = DynamicMessage::decode(message, bytes).map_err(|e| e.to_string())?;
    let text = to_json(&message).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

impl Method {
    pub fn is_client_streaming(&self) -> bool {
        self.0.is_client_streaming()
    }

    pub fn is_server_streaming(&self) -> bool {
        self.0.is_server_streaming()
    }

    /// Message JSON → protobuf ; un texte vide est un message vide.
    pub fn encode(&self, json: &str) -> Result<Vec<u8>, CoreError> {
        let text = if json.trim().is_empty() { "{}" } else { json };
        let failed = |error: serde_json::Error| {
            CoreError::new("grpc-message-invalid")
                .arg("message", error.to_string())
                .arg("line", error.line())
                .arg("column", error.column())
        };
        let mut reader = serde_json::Deserializer::from_str(text);
        let message = DynamicMessage::deserialize_with_options(
            self.0.input(),
            &mut reader,
            &DeserializeOptions::new(),
        )
        .map_err(failed)?;
        reader.end().map_err(failed)?;
        Ok(prost::Message::encode_to_vec(&message))
    }

    /// Réponse protobuf → JSON indenté.
    pub fn decode(&self, bytes: &[u8]) -> Result<String, CoreError> {
        let invalid = |error: String| CoreError::new("grpc-response-invalid").arg("message", error);
        let message = DynamicMessage::decode(self.0.output(), bytes)
            .map_err(|error| invalid(error.to_string()))?;
        to_json(&message).map_err(|error| invalid(error.to_string()))
    }

    /// Message envoyé, relu tel que le serveur le verra.
    pub fn decode_input(&self, bytes: &[u8]) -> Result<String, CoreError> {
        DynamicMessage::decode(self.0.input(), bytes)
            .map_err(|error| error.to_string())
            .and_then(|message| to_json(&message).map_err(|error| error.to_string()))
            .map_err(|error| CoreError::new("grpc-message-invalid").arg("message", error))
    }

    /// Exemple de message à envoyer, tous champs remplis.
    pub fn sample(&self) -> String {
        serde_json::to_string_pretty(&shape::sample(&self.0.input())).unwrap_or_default()
    }

    /// Schéma JSON du message à envoyer, pour la complétion.
    pub fn json_schema(&self) -> serde_json::Value {
        shape::json_schema(&self.0.input())
    }
}
