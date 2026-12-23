//! `.proto` → IR (plan 47) : un dossier par service, une requête gRPC par méthode,
//! et les fichiers dans `protos/<nom>/`.

use uf_model::CoreError;
use uf_model::protocol::GrpcRequest;
use uf_model::slug::slugify;
use uf_proto::Schema;

use crate::ir::{Format, Ids, Import, ImportItem, Input, Note, folder, kv};
use crate::live::Live;

/// Variable de l'adresse du serveur : un `.proto` ne la connaît pas.
const URL: &str = "grpcUrl";
const DEFAULT_URL: &str = "localhost:50051";

/// Descripteurs compilés compris (`protoc --descriptor_set_out`).
pub(crate) fn detect(name: &str) -> bool {
    name.ends_with(".proto") || name.ends_with(".protoset")
}

pub(crate) fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let location = if input.location.is_empty() {
        &input.name
    } else {
        &input.location
    };
    let read = |path: &str| {
        if path == location {
            Some(input.bytes.clone())
        } else {
            input.files.get(path).cloned()
        }
    };
    let (schema, sources) = Schema::with_sources(location, &read)?;
    let stem = input.name.rsplit('/').next().unwrap_or(&input.name);
    let stem = stem.split('.').next().unwrap_or(stem);
    let mut out = Import::new(Format::Proto, stem, ids());
    let dir = slugify(stem);
    let mut main = None;
    for (name, path) in &sources {
        // Un descripteur porte son chemin d'origine : son nom suffit.
        let name = if name.ends_with(".proto") {
            name
        } else {
            name.rsplit('/').next().unwrap_or(name)
        };
        let target = format!("protos/{dir}/{name}");
        main.get_or_insert_with(|| target.clone());
        out.files.push((target, read(path).unwrap_or_default()));
    }
    let services = schema.services();
    if services.is_empty() {
        out.report.ignored.push(Note::new(stem, "proto-no-service"));
    } else {
        out.root.variables.push(kv(URL, DEFAULT_URL));
    }
    for service in services {
        let short = service.name.rsplit('.').next().unwrap_or(&service.name);
        let group = folder(ids(), Some(short.to_owned()));
        let mut children = Vec::new();
        for info in &service.methods {
            let method = schema.method(&service.name, &info.name)?;
            children.push(ImportItem::Live(Box::new(Live::Grpc(GrpcRequest {
                format: uf_model::collection::FORMAT,
                id: ids(),
                name: info.name.clone(),
                order: None,
                url: format!("{{{{{URL}}}}}"),
                proto: main.clone(),
                service: service.name.clone(),
                method: info.name.clone(),
                metadata: Vec::new(),
                auth: None,
                settings: None,
                message: Some(method.sample()),
                messages: Vec::new(),
                scripts: None,
                docs: info.doc.clone(),
                extra: uf_model::node::Map::new(),
            }))));
        }
        out.items.push(ImportItem::Folder {
            folder: group,
            children,
        });
    }
    out.report.imported = u32::try_from(out.requests()).unwrap_or(u32::MAX);
    Ok(out)
}
