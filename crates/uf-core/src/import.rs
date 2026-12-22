//! Import et export de collections (plan 22) : `uf-convert` lit et écrit les
//! formats ; ce module écrit l'IR dans une collection (nouvelle ou ouverte) et
//! relit une collection pour l'exporter.

use std::path::Path;

use uf_convert::ir::{Format, Import, ImportItem, Input, Orders};
use uf_model::CoreError;
use uf_model::collection::{BodyType, Folder, Manifest};
use uf_model::slug;
use uf_store::collection::{read_file, save};
use uf_store::file::{Item, ItemFile};
use uf_store::index::{EntryKind, IndexEntry};
use uf_store::storage::{FsStorage, Storage};

use crate::collections::{self, Inspected, new_id};
use crate::secrets::{SecretStore, secret_key};
use crate::tree::Tree;

const ROOT: &str = "collection";
const FOLDER_FILE: &str = "_folder.yaml";

/// Lit l'entrée et la convertit (format détecté), avec de nouveaux identifiants.
pub fn preview(input: &Input) -> Result<Import, CoreError> {
    uf_convert::import(input, &mut new_id)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// `dir/<slug><suffix>` libre pour `name`.
fn free(storage: &dyn Storage, dir: &str, name: &str, suffix: &str) -> String {
    let stem = slug::unique(&slug::slugify(name), |s| {
        storage.exists(&join(dir, &format!("{s}{suffix}")))
    });
    join(dir, &format!("{stem}{suffix}"))
}

fn write(storage: &dyn Storage, path: &str, item: Item) -> Result<(), CoreError> {
    save(
        storage,
        path,
        &ItemFile {
            header: String::new(),
            item,
            read_only: None,
        },
    )
}

fn write_items(storage: &dyn Storage, dir: &str, items: &[ImportItem]) -> Result<(), CoreError> {
    let mut orders = Orders::default();
    for item in items {
        let order = orders.next_key();
        match item {
            ImportItem::Folder { folder, children } => {
                let sub = free(storage, dir, item.name(), "");
                let mut folder = folder.clone();
                folder.order = order;
                write(storage, &join(&sub, FOLDER_FILE), Item::Folder(folder))?;
                write_items(storage, &sub, children)?;
            }
            ImportItem::Request { request, examples } => {
                let path = free(storage, dir, &request.name, ".req.yaml");
                let mut request = request.clone();
                request.order = order;
                write(storage, &path, Item::Request(request))?;
                let examples_dir = format!("{}.examples", path.trim_end_matches(".req.yaml"));
                let mut example_orders = Orders::default();
                for example in examples {
                    let mut example = example.clone();
                    example.order = example_orders.next_key();
                    let target = free(storage, &examples_dir, &example.name, ".yaml");
                    write(storage, &target, Item::Example(example))?;
                }
            }
            ImportItem::Graphql(request) => {
                let path = free(storage, dir, &request.name, ".gql.yaml");
                let mut request = request.clone();
                request.order = order;
                write(storage, &path, Item::Graphql(request))?;
            }
            ImportItem::Soap(request) => {
                let path = free(storage, dir, &request.name, ".soap.yaml");
                let mut request = request.clone();
                request.order = order;
                write(storage, &path, Item::Soap(request))?;
            }
        }
    }
    Ok(())
}

/// Environnements et fichiers libres (`specs/…`), sans écraser l'existant.
fn write_extras(storage: &dyn Storage, import: &Import) -> Result<(), CoreError> {
    for environment in &import.environments {
        let path = free(storage, "environments", &environment.name, ".yaml");
        write(storage, &path, Item::Environment(environment.clone()))?;
    }
    for (path, bytes) in &import.files {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let (stem, ext) = name.split_once('.').unwrap_or((name, ""));
        let target = free(storage, dir, stem, &format!(".{ext}"));
        storage.write(&target, bytes).map_err(|e| {
            CoreError::new("io")
                .arg("path", target)
                .arg("message", e.to_string())
        })?;
    }
    Ok(())
}

/// Range les valeurs secrètes de l'import au trousseau de la collection.
pub fn store_secrets(
    store: &dyn SecretStore,
    collection_id: &str,
    import: &Import,
) -> Result<(), CoreError> {
    for secret in &import.secrets {
        store.set(
            &secret_key(collection_id, &secret.scope, &secret.name),
            &secret.value,
        )?;
    }
    Ok(())
}

/// Garde l'identité du dossier existant et prend les réglages importés.
fn merged_folder(current: Folder, imported: &Folder, name: Option<String>) -> Folder {
    Folder {
        id: current.id,
        name: name.or(current.name),
        order: current.order,
        headers: imported.headers.clone(),
        variables: imported.variables.clone(),
        auth: imported.auth.clone(),
        scripts: imported.scripts.clone(),
        settings: imported.settings.clone(),
        docs: imported.docs.clone(),
        extra: imported.extra.clone(),
        ..current
    }
}

/// Crée une collection dans `dir` (absent ou vide) avec le contenu importé,
/// puis la valide dans git.
pub fn apply_new(import: &Import, dir: &Path) -> Result<Inspected, CoreError> {
    materialize(import, dir)?;
    uf_git::init(dir)?;
    uf_git::commit_all(dir, &format!("chore: import from {}", import.format.code()))?;
    collections::inspect(dir)
}

/// Fichiers de l'import dans `dir` (absent ou vide), sans dépôt git : exécution
/// directe d'une collection Postman (plan 34).
pub fn materialize(import: &Import, dir: &Path) -> Result<(), CoreError> {
    collections::scaffold(dir, &import.name)?;
    let storage = FsStorage::new(dir);
    let root_path = join(ROOT, FOLDER_FILE);
    let Item::Folder(current) = read_file(&storage, &root_path)?.item else {
        return Err(CoreError::new("item-unknown").arg("path", root_path));
    };
    write(
        &storage,
        &root_path,
        Item::Folder(merged_folder(current, &import.root, None)),
    )?;
    write_items(&storage, ROOT, &import.items)?;
    write_extras(&storage, import)
}

/// Lit `path` et ses voisins JSON/YAML de moins de 5 Mo (`$ref` externes d'OpenAPI).
pub fn read_input(path: &Path) -> Result<Input, CoreError> {
    const MAX_FILE: u64 = 5 * 1024 * 1024;
    let read = |path: &Path| {
        std::fs::read(path).map_err(|e| {
            CoreError::new("io")
                .arg("path", path.display().to_string())
                .arg("message", e.to_string())
        })
    };
    let name = |path: &Path| {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let mut input = Input::new(name(path), read(path)?);
    let neighbours = path.parent().and_then(|dir| {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        std::fs::read_dir(dir).ok()
    });
    for entry in neighbours.into_iter().flatten().flatten().take(256) {
        let file = entry.path();
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
        let small = entry
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
        if name(&file) != input.name
            && small
            && matches!(ext, "json" | "yaml" | "yml")
            && let Ok(bytes) = read(&file)
        {
            input.files.insert(name(&file), bytes);
        }
    }
    Ok(input)
}

/// Ajoute l'import à une collection ouverte : un nouveau dossier sous `parent`
/// (chemin d'un `_folder.yaml`, `None` = racine) qui porte les réglages de la
/// racine importée. Un import sans éléments (environnement, schéma) n'ajoute
/// que ses fichiers. Renvoie le chemin du dossier créé.
pub fn apply_into(
    tree: &Tree,
    import: &Import,
    parent: Option<&str>,
) -> Result<Option<String>, CoreError> {
    let storage = tree.storage();
    let folder_path = if import.items.is_empty() {
        None
    } else {
        let path = tree.create(EntryKind::Folder, parent, &import.name)?;
        let Item::Folder(current) = read_file(storage, &path)?.item else {
            return Err(CoreError::new("item-unknown").arg("path", path));
        };
        write(
            storage,
            &path,
            Item::Folder(merged_folder(
                current,
                &import.root,
                Some(import.name.clone()),
            )),
        )?;
        let dir = path.trim_end_matches(FOLDER_FILE).trim_end_matches('/');
        write_items(storage, dir, &import.items)?;
        Some(path)
    };
    write_extras(storage, import)?;
    tree.reconcile()?;
    Ok(folder_path)
}

fn read_item(storage: &dyn Storage, path: &str) -> Result<Item, CoreError> {
    let mut item = read_file(storage, path)?.item;
    // Body volumineux externalisé dans un fichier voisin : réintégré pour l'export.
    if let Item::Request(request) = &mut item
        && let Some(body) = &mut request.body
        && body.kind != BodyType::Binary
        && body.content.is_none()
        && let Some(src) = &body.src
    {
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        if let Ok(bytes) = storage.read(&join(dir, src)) {
            body.content = Some(String::from_utf8_lossy(&bytes).into_owned());
            body.src = None;
        }
    }
    Ok(item)
}

fn collect(
    storage: &dyn Storage,
    entries: &[IndexEntry],
    parent: Option<&str>,
) -> Result<Vec<ImportItem>, CoreError> {
    let mut out = Vec::new();
    for entry in entries.iter().filter(|e| e.parent.as_deref() == parent) {
        let item = read_item(storage, &entry.path)?;
        out.push(match item {
            Item::Folder(folder) => ImportItem::Folder {
                folder,
                children: collect(storage, entries, Some(&entry.path))?,
            },
            Item::Request(request) => {
                let mut examples = Vec::new();
                for example in entries.iter().filter(|e| {
                    e.kind == EntryKind::Example && e.parent.as_deref() == Some(&entry.path)
                }) {
                    if let Item::Example(example) = read_item(storage, &example.path)? {
                        examples.push(example);
                    }
                }
                ImportItem::Request { request, examples }
            }
            Item::Graphql(request) => ImportItem::Graphql(request),
            Item::Soap(request) => ImportItem::Soap(request),
            _ => continue,
        });
    }
    Ok(out)
}

/// Relit la collection (ou le dossier `folder`) sous forme d'IR, pour l'export.
pub fn read_collection(tree: &Tree, folder: Option<&str>) -> Result<Import, CoreError> {
    let storage = tree.storage();
    tree.reconcile()?;
    let entries = tree.snapshot().entries;
    let Item::Manifest(Manifest { name, .. }) = read_file(storage, "ufetch.yaml")?.item else {
        return Err(CoreError::new("item-unknown").arg("path", "ufetch.yaml"));
    };
    let root_path = folder.map_or_else(|| join(ROOT, FOLDER_FILE), str::to_owned);
    let Item::Folder(root) = read_file(storage, &root_path)?.item else {
        return Err(CoreError::new("item-parent-invalid").arg("path", root_path));
    };
    let name = match folder {
        Some(_) => root.name.clone().unwrap_or(name),
        None => name,
    };
    let mut out = Import::new(Format::Postman, name, root.id.clone());
    out.items = collect(storage, &entries, folder)?;
    out.root = root;
    Ok(out)
}

/// Nom de fichier proposé pour l'export Postman de `name`.
pub fn postman_file_name(name: &str) -> String {
    format!("{}.postman_collection.json", slug::slugify(name))
}

/// Exporte la collection (ou un dossier) au format Postman v2.1.
pub fn export_postman(tree: &Tree, folder: Option<&str>) -> Result<String, CoreError> {
    Ok(uf_convert::postman::export(&read_collection(tree, folder)?))
}

/// Remarque du rapport, telle que l'affiche l'UI (`convert-<code>`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ImportNote {
    pub location: String,
    pub code: String,
    pub args: std::collections::BTreeMap<String, String>,
}

/// Nœud de l'aperçu, à plat (profondeur).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ImportNode {
    pub depth: u32,
    pub kind: EntryKind,
    pub name: String,
    pub method: Option<String>,
}

/// Aperçu d'un import : format, arbre, environnements, fichiers et rapport.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub format: String,
    pub name: String,
    pub requests: u32,
    pub nodes: Vec<ImportNode>,
    pub environments: Vec<String>,
    pub files: Vec<String>,
    /// Nombre de valeurs secrètes rangées au trousseau.
    pub secrets: u32,
    pub approximations: Vec<ImportNote>,
    pub ignored: Vec<ImportNote>,
}

fn nodes(items: &[ImportItem], depth: u32, out: &mut Vec<ImportNode>) {
    for item in items {
        let (kind, method) = match item {
            ImportItem::Folder { .. } => (EntryKind::Folder, None),
            ImportItem::Request { request, .. } => {
                (EntryKind::Request, Some(request.method.clone()))
            }
            ImportItem::Graphql(_) => (EntryKind::Graphql, None),
            ImportItem::Soap(_) => (EntryKind::Soap, None),
        };
        out.push(ImportNode {
            depth,
            kind,
            name: item.name().to_owned(),
            method,
        });
        if let ImportItem::Folder { children, .. } = item {
            nodes(children, depth + 1, out);
        }
    }
}

fn notes(list: &[uf_convert::Note]) -> Vec<ImportNote> {
    list.iter()
        .map(|n| ImportNote {
            location: n.location.clone(),
            code: n.code.clone(),
            args: n.args.clone(),
        })
        .collect()
}

pub fn summary(import: &Import) -> ImportSummary {
    let mut list = Vec::new();
    nodes(&import.items, 0, &mut list);
    ImportSummary {
        format: import.format.code().to_owned(),
        name: import.name.clone(),
        requests: u32::try_from(import.requests()).unwrap_or(u32::MAX),
        nodes: list,
        environments: import.environments.iter().map(|e| e.name.clone()).collect(),
        files: import.files.iter().map(|(p, _)| p.clone()).collect(),
        secrets: u32::try_from(import.secrets.len()).unwrap_or(u32::MAX),
        approximations: notes(&import.report.approximations),
        ignored: notes(&import.report.ignored),
    }
}

/// Télécharge `url` (action explicite de l'utilisateur) par le moteur HTTP.
pub fn download(engine: &uf_exec::HttpEngine, url: &str) -> Result<Vec<u8>, CoreError> {
    use uf_exec::{RequestBody, ResolvedRequest};
    let request = ResolvedRequest {
        method: "GET".to_owned(),
        url: url.trim().to_owned(),
        headers: Vec::new(),
        body: RequestBody::None,
        settings: {
            use uf_model::record::FromNode;
            let empty = uf_model::node::Node::Map(uf_model::node::Map::new());
            uf_model::settings::RequestDefaults::from_node(empty, "")?
        },
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
    };
    let exchange = crate::send::wait(engine, request)?;
    if exchange.meta.status >= 400 {
        return Err(CoreError::new("import-download-status")
            .arg("url", url.to_owned())
            .arg("status", u32::from(exchange.meta.status)));
    }
    Ok(exchange.body)
}

/// Requête (JSON du brouillon) d'une commande cURL collée dans la barre d'URL.
pub fn curl_request(text: &str) -> Result<serde_json::Value, CoreError> {
    let parsed = uf_convert::curl::parse(text)?;
    let request = uf_convert::curl::to_request(&parsed, new_id());
    Ok(crate::request::item_to_json(&Item::Request(request)))
}
