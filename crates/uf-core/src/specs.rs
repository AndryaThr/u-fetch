//! Spécifications liées à une collection (plan 53) : relecture, édition,
//! synchronisation dans les deux sens. Les calculs sont dans `uf_convert::openapi`.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use uf_convert::ir::{Import, Input, Orders};
use uf_convert::openapi::check::{self, Checked};
use uf_convert::openapi::sync::{self, Local, Operation, SyncChange};
use uf_convert::openapi::{self};
use uf_model::CoreError;
use uf_model::collection::{Folder, LintLevel, Manifest, Request};
use uf_model::node::Node;
use uf_model::record::{FromNode, ToNode};
use uf_model::slug::slugify;
use uf_store::collection::read_file;
use uf_store::file::Item;
use uf_store::index::{EntryKind, IndexEntry};
use uf_store::semantic::{self, Change, ChangeKind};
use uf_store::storage::Storage;

use crate::collections::new_id;
use crate::import::{self, ImportNote};
use crate::tree::Tree;

const MANIFEST: &str = "ufetch.yaml";
const ROOT_FOLDER: &str = "collection/_folder.yaml";

/// Lien entre un dossier (absent : la collection) et sa spécification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpecLink {
    pub folder: Option<String>,
    pub name: String,
    pub path: String,
    /// Fichier absent de la collection.
    pub missing: bool,
}

/// Spécification trouvée dans `specs/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpecFile {
    pub path: String,
    /// `openapi`, `asyncapi` ou `swagger`.
    pub format: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Specs {
    pub links: Vec<SpecLink>,
    pub files: Vec<SpecFile>,
}

/// Remarque sur une spécification (`spec-<code>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpecDiagnostic {
    pub code: String,
    pub args: BTreeMap<String, String>,
    /// `error`, `warning` ou `info`.
    pub level: String,
    pub pointer: String,
    pub line: u32,
    pub column: u32,
}

/// Opération, schéma, canal ou message d'un document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpecEntry {
    pub kind: String,
    pub name: String,
    pub method: Option<String>,
    pub detail: Option<String>,
    pub pointer: String,
    pub line: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpecReport {
    pub diagnostics: Vec<SpecDiagnostic>,
    pub outline: Vec<SpecEntry>,
}

/// Clé proposée par l'éditeur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecKey {
    pub name: String,
    pub required: bool,
}

/// Changement proposé pour une opération.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpecChange {
    pub key: String,
    pub kind: ChangeKind,
    pub name: String,
    pub method: String,
    pub route: String,
    /// Fichier de la requête ; absent pour un ajout.
    pub path: Option<String>,
    pub fields: Vec<Change>,
    /// Champs changés des deux côtés : la valeur d'ici reste.
    pub kept: Vec<Change>,
    /// À cocher d'office.
    pub suggested: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecSynced {
    pub added: u32,
    pub modified: u32,
    pub removed: u32,
}

/// Spécification réécrite d'après la collection, avant enregistrement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpecUpdate {
    pub path: String,
    pub text: String,
    /// Faux : le fichier est à créer, puis à lier.
    pub exists: bool,
    pub changes: Vec<Change>,
    /// Ce qu'OpenAPI ne sait pas dire.
    pub ignored: Vec<ImportNote>,
}

fn io(path: &str, error: &std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path)
        .arg("message", error.to_string())
}

fn manifest(storage: &dyn Storage) -> Result<Manifest, CoreError> {
    match read_file(storage, MANIFEST)?.item {
        Item::Manifest(manifest) => Ok(manifest),
        _ => Err(CoreError::new("item-unknown").arg("path", MANIFEST)),
    }
}

fn folder(storage: &dyn Storage, path: &str) -> Result<Folder, CoreError> {
    match read_file(storage, path)?.item {
        Item::Folder(folder) => Ok(folder),
        _ => Err(CoreError::new("item-parent-invalid").arg("path", path)),
    }
}

/// Chemin d'une spécification de la collection : un YAML ou un JSON, dedans.
fn checked_path(tree: &Tree, path: &str) -> Result<std::path::PathBuf, CoreError> {
    let known = [".yaml", ".yml", ".json"];
    let ours =
        uf_store::file::Kind::of(path).is_some() || path.split('/').any(|p| p.starts_with('.'));
    if ours || !known.iter().any(|ext| path.ends_with(ext)) {
        return Err(CoreError::new("spec-path").arg("path", path));
    }
    crate::request::collection_file(tree.root(), path)
}

/// Texte d'une spécification de la collection.
pub fn read(tree: &Tree, path: &str) -> Result<String, CoreError> {
    let file = checked_path(tree, path)?;
    let bytes = std::fs::read(file).map_err(|e| io(path, &e))?;
    String::from_utf8(bytes).map_err(|_| CoreError::new("file-not-utf8").arg("path", path))
}

/// Enregistre une spécification, même en cours d'écriture : c'est un éditeur.
pub fn save(tree: &Tree, path: &str, text: &str) -> Result<(), CoreError> {
    checked_path(tree, path)?;
    tree.storage()
        .write(path, text.as_bytes())
        .map_err(|e| io(path, &e))
}

/// Liens de la collection et spécifications de `specs/`.
pub fn list(tree: &Tree) -> Result<Specs, CoreError> {
    let storage = tree.storage();
    let mut out = Specs::default();
    let mut push = |folder: Option<&str>, name: String, path: Option<String>| {
        if let Some(path) = path {
            out.links.push(SpecLink {
                folder: folder.map(str::to_owned),
                name,
                missing: !storage.exists(&path),
                path,
            });
        }
    };
    let manifest = manifest(storage)?;
    push(None, manifest.name, manifest.spec);
    for entry in &tree.snapshot().entries {
        if entry.kind == EntryKind::Folder
            && let Ok(found) = folder(storage, &entry.path)
        {
            push(Some(&entry.path), entry.name.clone(), found.spec);
        }
    }
    let mut files = storage.list("specs").unwrap_or_default();
    files.sort();
    for path in files {
        let Ok(text) = read(tree, &path) else {
            continue;
        };
        let Ok(root) = openapi::parse_document(&text) else {
            // Un document lié et cassé reste dans la liste : l'éditeur le répare.
            if out.links.iter().any(|link| link.path == path) {
                out.files.push(SpecFile {
                    path,
                    format: String::new(),
                    version: String::new(),
                });
            }
            continue;
        };
        if let Some((format, version)) = check::declared(&root) {
            out.files.push(SpecFile {
                path,
                format: format.to_owned(),
                version,
            });
        }
    }
    Ok(out)
}

/// Spécification liée à une requête (plan 54) : le dossier ancêtre le plus
/// proche, sinon la collection.
pub fn linked_for(tree: &Tree, path: &str) -> Option<String> {
    let links = list(tree).ok()?.links;
    let mut dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    loop {
        let wanted = if dir.is_empty() { None } else { Some(dir) };
        if let Some(link) = links.iter().find(|link| link.folder.as_deref() == wanted) {
            return Some(link.path.clone());
        }
        if dir.is_empty() {
            return None;
        }
        dir = dir.rsplit_once('/').map_or("", |(dir, _)| dir);
    }
}

/// Lie `spec` à un dossier (absent : la collection) ; `None` retire le lien.
pub fn link(tree: &Tree, path: Option<&str>, spec: Option<&str>) -> Result<(), CoreError> {
    if let Some(spec) = spec {
        read(tree, spec)?;
    }
    let storage = tree.storage();
    let spec = spec.map(str::to_owned);
    match path {
        None => {
            let mut manifest = manifest(storage)?;
            manifest.spec = spec;
            tree.save_item(MANIFEST, Item::Manifest(manifest))
        }
        Some(path) => {
            let mut folder = folder(storage, path)?;
            folder.spec = spec;
            tree.save_item(path, Item::Folder(folder))
        }
    }
}

/// Relit `text`, ou le fichier `path`, avec les règles de la collection.
pub fn check(tree: &Tree, path: &str, text: Option<&str>) -> Result<SpecReport, CoreError> {
    let own;
    let text = match text {
        Some(text) => text,
        None => {
            own = read(tree, path)?;
            &own
        }
    };
    let rules = manifest(tree.storage())?.spec_lint;
    let level = |rule: &str| rules.0.iter().find(|(name, _)| name == rule).map(|r| r.1);
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let exists = |file: &str| {
        let path = if dir.is_empty() {
            file.to_owned()
        } else {
            format!("{dir}/{file}")
        };
        crate::request::collection_file(tree.root(), &path).is_ok_and(|p| p.is_file())
    };
    Ok(report(check::check(text, &level, &exists)))
}

fn number(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn report(found: Checked) -> SpecReport {
    let level = |level: LintLevel| match level {
        LintLevel::Error => "error",
        LintLevel::Warning => "warning",
        LintLevel::Info | LintLevel::Off => "info",
    };
    SpecReport {
        diagnostics: found
            .diagnostics
            .into_iter()
            .map(|d| SpecDiagnostic {
                code: d.code,
                args: d.args,
                level: level(d.level).to_owned(),
                pointer: d.pointer,
                line: number(d.line),
                column: number(d.column),
            })
            .collect(),
        outline: found
            .outline
            .into_iter()
            .map(|o| SpecEntry {
                kind: o.kind.to_owned(),
                name: o.name,
                method: o.method,
                detail: o.detail,
                pointer: o.pointer,
                line: number(o.line),
            })
            .collect(),
    }
}

/// Clés à proposer à l'endroit `path` du document `text`.
pub fn complete(text: &str, path: &[String]) -> Vec<SpecKey> {
    let keys = check::complete(text, path).into_iter();
    keys.map(|(name, required)| SpecKey {
        name: name.to_owned(),
        required,
    })
    .collect()
}

// ---------------------------------------------------------------- synchronisation

fn base_path(folder: &Folder) -> String {
    format!(".ufetch/spec-base/{}.yaml", slugify(&folder.id))
}

/// Requêtes de la dernière spec synchronisée ; vide si elle est inconnue ici (clone
/// frais, autre spec).
fn read_base(storage: &dyn Storage, folder: &Folder, spec: &str) -> Vec<Request> {
    let read = || {
        let bytes = storage.read(&base_path(folder)).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        let Node::Map(mut map) = uf_store::yaml::parse(&text).ok()?.root else {
            return None;
        };
        let known = map.take("spec").as_ref().map(semantic::shown);
        if known.as_deref() != Some(spec) {
            return None;
        }
        match map.take("requests") {
            Some(Node::Seq(items)) => Some(
                items
                    .into_iter()
                    .filter_map(|node| Request::from_node(node, "").ok())
                    .collect(),
            ),
            _ => None,
        }
    };
    read().unwrap_or_default()
}

fn write_base(
    storage: &dyn Storage,
    folder: &Folder,
    spec: &str,
    base: &[Request],
) -> Result<(), CoreError> {
    let mut map = uf_model::node::Map::new();
    map.push("spec", Node::string(spec));
    let requests = base.iter().map(ToNode::to_node).collect();
    map.push("requests", Node::Seq(requests));
    let text = uf_store::yaml::emit(&uf_store::yaml::Document {
        header: String::new(),
        root: Node::Map(map),
    });
    let path = base_path(folder);
    storage
        .write(&path, text.as_bytes())
        .map_err(|e| io(&path, &e))
}

/// Après l'import d'une spec : elle devient la base de `folder`, à l'adresse `spec`.
pub(crate) fn imported(
    storage: &dyn Storage,
    folder: &Folder,
    import: &Import,
    spec: &str,
) -> Result<(), CoreError> {
    let base: Vec<Request> = sync::operations(&import.items)
        .into_iter()
        .map(|op| op.request)
        .collect();
    write_base(storage, folder, spec, &base)
}

/// Tout ce qu'il faut pour comparer un dossier et sa spec.
struct State {
    folder: Folder,
    spec: String,
    operations: Vec<Operation>,
    locals: Vec<Local>,
    base: Vec<Request>,
}

/// Dossiers liés à leur propre spec : ils ne comptent pas pour celle du dessus.
fn entries_of(tree: &Tree, path: Option<&str>) -> Vec<IndexEntry> {
    let entries = tree.snapshot().entries;
    let mut inside: BTreeSet<Option<&str>> = BTreeSet::from([path]);
    let mut out = Vec::new();
    // Les nœuds sont en ordre d'affichage : un dossier précède son contenu.
    for entry in &entries {
        if !inside.contains(&entry.parent.as_deref()) {
            continue;
        }
        if entry.kind == EntryKind::Folder {
            let own = folder(tree.storage(), &entry.path).is_ok_and(|f| f.spec.is_some());
            if own {
                continue;
            }
            inside.insert(Some(&entry.path));
        }
        out.push(entry.clone());
    }
    out
}

fn linked(tree: &Tree, path: Option<&str>) -> Result<(Folder, Option<String>), CoreError> {
    let storage = tree.storage();
    let found = folder(storage, path.unwrap_or(ROOT_FOLDER))?;
    let spec = match path {
        None => manifest(storage)?.spec,
        Some(_) => found.spec.clone(),
    };
    Ok((found, spec))
}

fn state(tree: &Tree, path: Option<&str>) -> Result<State, CoreError> {
    tree.reconcile()?;
    let (folder, spec) = linked(tree, path)?;
    let spec = spec.ok_or_else(|| CoreError::new("spec-not-linked"))?;
    let input = import::read_input(&checked_path(tree, &spec)?)?;
    let root = openapi::parse_document(&input.text())?;
    if !openapi::detect(&root) {
        return Err(CoreError::new("spec-not-openapi").arg("path", spec));
    }
    let import = openapi::import(&input, &mut new_id)?;
    let mut locals = Vec::new();
    for entry in entries_of(tree, path) {
        if entry.kind == EntryKind::Request
            && let Item::Request(request) = import::read_item(tree.storage(), &entry.path)?
        {
            locals.push(Local {
                path: entry.path,
                request,
            });
        }
    }
    let base = read_base(tree.storage(), &folder, &spec);
    Ok(State {
        operations: sync::operations(&import.items),
        folder,
        spec,
        locals,
        base,
    })
}

fn changes(state: &State) -> Vec<SyncChange> {
    sync::sync(&state.operations, &state.locals, &state.base)
}

/// Ce que la spec du dossier `path` (absent : la collection) changerait.
pub fn preview(tree: &Tree, path: Option<&str>) -> Result<Vec<SpecChange>, CoreError> {
    let state = state(tree, path)?;
    Ok(changes(&state)
        .into_iter()
        .map(|c| SpecChange {
            key: c.key,
            kind: c.kind,
            name: c.name,
            method: c.method,
            route: c.route,
            path: c.path,
            fields: c.fields,
            kept: c.kept,
            suggested: c.suggested,
        })
        .collect())
}

/// Applique les changements choisis par leur `key` ; les autres seront reproposés.
pub fn apply(tree: &Tree, path: Option<&str>, keys: &[String]) -> Result<SpecSynced, CoreError> {
    let state = state(tree, path)?;
    let changes = changes(&state);
    let chosen = |change: &SyncChange| keys.contains(&change.key);
    let mut done = SpecSynced::default();
    for change in changes.iter().filter(|c| chosen(c)) {
        match (&change.path, &change.result) {
            (Some(file), Some(operation)) => {
                tree.save_item(file, Item::Request(operation.request.clone()))?;
                done.modified += 1;
            }
            (Some(file), None) => {
                tree.delete(file)?;
                done.removed += 1;
            }
            (None, Some(operation)) => {
                add(tree, path, operation)?;
                done.added += 1;
            }
            (None, None) => {}
        }
    }
    let declined: BTreeSet<&str> = changes
        .iter()
        .filter(|c| !chosen(c))
        .map(|c| c.key.as_str())
        .collect();
    let base = sync::next_base(&state.operations, &state.base, &|key| {
        declined.contains(key)
    });
    write_base(tree.storage(), &state.folder, &state.spec, &base)?;
    Ok(done)
}

/// Écrit une opération nouvelle dans le dossier de son tag.
fn add(tree: &Tree, path: Option<&str>, operation: &Operation) -> Result<(), CoreError> {
    let parent = match &operation.tag {
        None => path.map(str::to_owned),
        Some(tag) => {
            let known = tree.snapshot().entries.into_iter().find(|entry| {
                entry.kind == EntryKind::Folder
                    && entry.parent.as_deref() == path
                    && entry.name == *tag
            });
            Some(match known {
                Some(entry) => entry.path,
                None => tree.create(EntryKind::Folder, path, tag)?,
            })
        }
    };
    let name = &operation.request.name;
    let file = tree.create(EntryKind::Request, parent.as_deref(), name)?;
    let Item::Request(blank) = tree.read_request(&file)? else {
        return Err(CoreError::new("item-unknown").arg("path", file));
    };
    let mut request = operation.request.clone();
    request.id = blank.id;
    request.order = blank.order;
    tree.save_item(&file, Item::Request(request))?;
    let mut examples = operation.examples.clone();
    let mut orders = Orders::default();
    for example in &mut examples {
        example.id = new_id();
        example.order = orders.next_key();
    }
    import::write_examples(tree.storage(), &file, &examples)?;
    tree.reconcile().map(drop)
}

/// Spécification du dossier réécrite d'après ses requêtes ; rien n'est enregistré.
pub fn update(tree: &Tree, path: Option<&str>) -> Result<SpecUpdate, CoreError> {
    let (_, spec) = linked(tree, path)?;
    let import = import::read_collection(tree, path)?;
    let (target, old, files) = match &spec {
        Some(spec) => {
            let input: Input = import::read_input(&checked_path(tree, spec)?)?;
            (spec.clone(), input.text(), input.files)
        }
        None => {
            let storage = tree.storage();
            let target = import::free(storage, "specs", &import.name, ".yaml");
            (target, String::new(), BTreeMap::new())
        }
    };
    let known = match spec {
        Some(_) => Some(openapi::parse_document(&old)?),
        None => None,
    };
    if known.as_ref().is_some_and(|k| k.get("openapi").is_none()) {
        return Err(CoreError::new("spec-not-openapi").arg("path", target));
    }
    let (value, report) = openapi::update(known.as_ref(), &files, &import);
    let text = openapi::write_like(&value, &old);
    let node = |text: &str| {
        let empty = Node::Map(uf_model::node::Map::new());
        uf_store::yaml::parse(text).map_or(empty, |doc| doc.root)
    };
    Ok(SpecUpdate {
        changes: semantic::diff(&node(&old), &node(&text)),
        exists: spec.is_some(),
        path: target,
        text,
        ignored: import::notes(&report.ignored),
    })
}
