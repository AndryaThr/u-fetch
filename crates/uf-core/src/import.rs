//! Import et export de collections (plans 22 et 35) : `uf-convert` lit et écrit
//! les formats ; ce module écrit l'IR dans une collection (nouvelle ou ouverte) et
//! relit une collection pour l'exporter.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use uf_convert::ir::{Format, Import, ImportItem, Input, Orders};
use uf_convert::live::Live;
use uf_convert::{EXPORTS, Export};
use uf_model::CoreError;
use uf_model::collection::{BodyType, Example, Folder, Manifest, Scripts};
use uf_model::slug;
use uf_store::collection::{read_file, save};
use uf_store::file::{Item, ItemFile};
use uf_store::index::{EntryKind, IndexEntry};
use uf_store::storage::{FsStorage, Storage};

use crate::collections::{self, Inspected, new_id};
use crate::plugins::Target;
use crate::secrets::{SecretStore, secret_key};
use crate::tree::Tree;

pub(crate) const ROOT: &str = "collection";
const FOLDER_FILE: &str = "_folder.yaml";

/// Lit l'entrée et la convertit (format détecté), avec de nouveaux identifiants.
/// Un export de compte Postman (ZIP ou JSON) donne plusieurs collections.
pub fn preview(input: &Input) -> Result<Vec<Import>, CoreError> {
    let opened;
    let input = if input.bytes.starts_with(b"PK\x03\x04") {
        opened = unzip(input)?;
        &opened
    } else {
        input
    };
    match uf_convert::import_all(input, &mut new_id) {
        // Les plugins ne lisent que ce qu'u-fetch ne connaît pas.
        Err(error) if error.code == "import-unknown-format" => {
            match crate::plugins::current().import(input)? {
                Some(import) => Ok(vec![import]),
                None => Err(error),
            }
        }
        result => result,
    }
}

/// Comme [`preview`], pour une entrée qui doit tenir en une collection.
pub fn preview_one(input: &Input) -> Result<Import, CoreError> {
    let mut all = preview(input)?;
    if all.len() != 1 {
        let count = u32::try_from(all.len()).unwrap_or(u32::MAX);
        return Err(CoreError::new("import-several").arg("count", count));
    }
    Ok(all.remove(0))
}

/// Archive → `Input.files`. Rien n'est écrit sur le disque ; la taille ouverte
/// est bornée, quoi qu'annonce l'archive.
fn unzip(input: &Input) -> Result<Input, CoreError> {
    const MAX_FILES: usize = 20_000;
    const MAX_TOTAL: u64 = 256 * 1024 * 1024;
    let invalid = |message: String| {
        CoreError::new("import-invalid")
            .arg("format", "zip")
            .arg("message", message)
    };
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(input.bytes.as_slice()))
        .map_err(|e| invalid(e.to_string()))?;
    if archive.len() > MAX_FILES {
        return Err(CoreError::new("import-too-large").arg("name", input.name.clone()));
    }
    let mut out = Input::new(input.name.clone(), Vec::new());
    let mut left = MAX_TOTAL;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|e| invalid(e.to_string()))?;
        if !entry.is_file() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|e| invalid(e.to_string()))?
            .replace('\\', "/");
        let mut bytes = Vec::new();
        entry
            .take(left + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| invalid(e.to_string()))?;
        left = left
            .checked_sub(bytes.len() as u64)
            .ok_or_else(|| CoreError::new("import-too-large").arg("name", input.name.clone()))?;
        out.files.insert(name, bytes);
    }
    Ok(out)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// `dir/<slug><suffix>` libre pour `name`.
pub(crate) fn free(storage: &dyn Storage, dir: &str, name: &str, suffix: &str) -> String {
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

/// Requête d'un autre protocole que HTTP.
fn write_live(
    storage: &dyn Storage,
    dir: &str,
    live: &Live,
    order: Option<String>,
) -> Result<(), CoreError> {
    macro_rules! ordered {
        ($request:expr, $kind:ident) => {{
            let mut request = $request.clone();
            request.order = order;
            Item::$kind(request)
        }};
    }
    let (item, suffix) = match live {
        Live::Ws(r) => (ordered!(r, Ws), ".ws.yaml"),
        Live::Sse(r) => (ordered!(r, Sse), ".sse.yaml"),
        Live::Sio(r) => (ordered!(r, Sio), ".sio.yaml"),
        Live::Grpc(r) => (ordered!(r, Grpc), ".grpc.yaml"),
        Live::Mqtt(r) => (ordered!(r, Mqtt), ".mqtt.yaml"),
    };
    write(storage, &free(storage, dir, live.name(), suffix), item)
}

/// Exemples de la requête `path`, dans son dossier voisin.
pub(crate) fn write_examples(
    storage: &dyn Storage,
    path: &str,
    examples: &[Example],
) -> Result<(), CoreError> {
    let dir = format!("{}.examples", path.trim_end_matches(".req.yaml"));
    let mut orders = Orders::default();
    for example in examples {
        let mut example = example.clone();
        example.order = orders.next_key();
        let target = free(storage, &dir, &example.name, ".yaml");
        write(storage, &target, Item::Example(example))?;
    }
    Ok(())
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
                write_examples(storage, &path, examples)?;
            }
            ImportItem::Graphql(request) => {
                let path = free(storage, dir, &request.name, ".gql.yaml");
                let mut request = request.clone();
                request.order = order;
                write(storage, &path, Item::Graphql(request))?;
            }
            ImportItem::Live(live) => write_live(storage, dir, live, order)?,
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

/// `specs/<dossier>/` et `protos/<dossier>/` déjà pris dans la collection : ancien
/// préfixe → nouveau. Les fichiers d'un WSDL ou d'un `.proto` se citent entre eux :
/// le dossier change, jamais leurs noms.
fn moved_specs(storage: &dyn Storage, import: &Import) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for (path, _) in &import.files {
        let mut parts = path.splitn(3, '/');
        let (Some(top @ ("specs" | "protos")), Some(dir), Some(_)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let prefix = format!("{top}/{dir}/");
        if out.contains_key(&prefix) {
            continue;
        }
        let own = slug::unique(dir, |s| {
            storage.exists(&format!("{top}/{s}")) || taken.contains(&format!("{top}/{s}"))
        });
        taken.insert(format!("{top}/{own}"));
        out.insert(prefix, format!("{top}/{own}/"));
    }
    out
}

/// Import dont les fichiers et les requêtes suivent [`moved_specs`].
fn relocated<'i>(storage: &dyn Storage, import: &'i Import) -> Cow<'i, Import> {
    let mut moved = moved_specs(storage, import);
    moved.retain(|from, to| from != to);
    if moved.is_empty() {
        return Cow::Borrowed(import);
    }
    fn walk(items: &mut [ImportItem], rename: &dyn Fn(&mut String)) {
        for item in items {
            match item {
                ImportItem::Folder { children, .. } => walk(children, rename),
                ImportItem::Soap(request) => request.wsdl.iter_mut().for_each(rename),
                ImportItem::Live(live) => {
                    if let Live::Grpc(request) = live.as_mut() {
                        request.proto.iter_mut().for_each(rename);
                    }
                }
                _ => {}
            }
        }
    }
    let rename = |path: &mut String| {
        if let Some((from, to)) = moved.iter().find(|(from, _)| path.starts_with(*from)) {
            path.replace_range(..from.len(), to);
        }
    };
    let mut import = import.clone();
    import.files.iter_mut().for_each(|(path, _)| rename(path));
    walk(&mut import.items, &rename);
    for step in import.automations.iter_mut().flat_map(|a| &mut a.steps) {
        if let Some(soap) = &mut step.soap {
            soap.0.wsdl.iter_mut().for_each(rename);
        }
    }
    Cow::Owned(import)
}

/// Environnements, automatisations et fichiers libres (`specs/…`), sans écraser
/// l'existant. Renvoie la place prise par la spécification liée.
fn write_extras(storage: &dyn Storage, import: &Import) -> Result<Option<String>, CoreError> {
    let mut spec = None;
    for automation in &import.automations {
        let path = free(storage, "automations", &automation.name, ".auto.yaml");
        write(storage, &path, Item::Automation(automation.clone()))?;
    }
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
                .arg("path", target.clone())
                .arg("message", e.to_string())
        })?;
        if import.spec.as_deref() == Some(path) {
            spec = Some(target);
        }
    }
    Ok(spec)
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
    let import = &*relocated(&storage, import);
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
    if let Some(spec) = write_extras(&storage, import)?
        && let Item::Manifest(mut manifest) = read_file(&storage, "ufetch.yaml")?.item
        && let Item::Folder(root) = read_file(&storage, &root_path)?.item
    {
        crate::specs::imported(&storage, &root, import, &spec)?;
        manifest.spec = Some(spec);
        write(&storage, "ufetch.yaml", Item::Manifest(manifest))?;
    }
    Ok(())
}

/// Copie de `from` vers `to` les fichiers que les bodies envoient. Un fichier absent
/// ou hors du dossier est laissé : l'envoi le dira.
pub fn copy_body_files(import: &Import, from: &Path, to: &Path) -> Result<(), CoreError> {
    fn sources<'a>(items: &'a [ImportItem], out: &mut Vec<&'a str>) {
        for item in items {
            match item {
                ImportItem::Folder { children, .. } => sources(children, out),
                ImportItem::Request { request, .. } => {
                    let Some(body) = &request.body else { continue };
                    out.extend(body.src.as_deref());
                    out.extend(body.fields.iter().filter_map(|f| f.src.as_deref()));
                }
                ImportItem::Graphql(_) | ImportItem::Soap(_) | ImportItem::Live(_) => {}
            }
        }
    }
    let mut files = Vec::new();
    sources(&import.items, &mut files);
    for file in files {
        let (Ok(source), Ok(target)) = (
            crate::request::collection_file(from, file),
            crate::request::collection_file(to, file),
        ) else {
            continue;
        };
        if !source.is_file() || target.exists() {
            continue;
        }
        let failed = |e: std::io::Error| {
            CoreError::new("io")
                .arg("path", source.display().to_string())
                .arg("message", e.to_string())
        };
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        std::fs::copy(&source, &target).map_err(failed)?;
    }
    Ok(())
}

/// Fichier racine d'une collection Bruno au format YAML.
const BRUNO_ROOT: &str = "opencollection.yml";

/// Lit `path` et ses voisins de moins de 5 Mo : `$ref` externes d'OpenAPI,
/// environnements et scripts d'un `.http`. Une collection Bruno est lue avec ses
/// sous-dossiers ; un dossier vaut pour son `opencollection.yml`.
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
    let inside = path.join(BRUNO_ROOT);
    let path = if inside.is_file() { &inside } else { path };
    let mut input = Input::new(name(path), read(path)?);
    let text = input.text();
    if uf_convert::detect(&input) == Some(Format::Wsdl) {
        read_schemas(path, &text, &mut input);
        return Ok(input);
    }
    if uf_convert::detect(&input) == Some(Format::Proto) {
        read_protos(path, &mut input);
        return Ok(input);
    }
    if input.name == uf_convert::COMPOSITE
        && uf_convert::detect(&input) == Some(Format::Soapui)
        && let Some(dir) = path.parent()
    {
        let wanted = |name: &str| name.ends_with(".xml") || name == uf_convert::COMPOSITE_ORDER;
        read_folder(dir, "", uf_convert::COMPOSITE, &wanted, &mut input);
        return Ok(input);
    }
    if input.name == BRUNO_ROOT
        && let Some(dir) = path.parent()
    {
        let wanted = |name: &str| name.ends_with(".yml") || name.ends_with(".yaml");
        read_folder(dir, "", BRUNO_ROOT, &wanted, &mut input);
        return Ok(input);
    }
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
            && matches!(ext, "json" | "yaml" | "yml" | "js" | "mjs")
            && let Ok(bytes) = read(&file)
        {
            input.files.insert(name(&file), bytes);
        }
    }
    Ok(input)
}

/// Fichiers importés par le `.proto` `path`, cherchés depuis ses dossiers parents
/// (six au plus). Un import absent est dit par la compilation.
fn read_protos(path: &Path, input: &mut Input) {
    const MAX_FILE: u64 = 16 * 1024 * 1024;
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let base = full.ancestors().skip(1).take(6).last().unwrap_or(&full);
    let location = full.strip_prefix(base).unwrap_or(&full);
    input.location = location.to_string_lossy().replace('\\', "/");
    let found = std::cell::RefCell::new(BTreeMap::new());
    let _ = uf_proto::Schema::compile(&input.location, &|wanted| {
        let file = base.join(wanted);
        let small = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
        let bytes = small.then(|| std::fs::read(&file).ok()).flatten()?;
        found.borrow_mut().insert(wanted.to_owned(), bytes.clone());
        Some(bytes)
    });
    input.files = found.into_inner();
}

/// Schémas cités par le WSDL `path`, de proche en proche. Un chemin peut remonter
/// de deux dossiers : au-delà, le schéma est dit manquant.
fn read_schemas(path: &Path, text: &str, input: &mut Input) {
    const MAX_FILES: usize = 1_000;
    const MAX_FILE: u64 = 16 * 1024 * 1024;
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let base = full.ancestors().skip(1).take(3).last().unwrap_or(&full);
    let location = full.strip_prefix(base).unwrap_or(&full);
    input.location = location.to_string_lossy().replace('\\', "/");
    let mut pending = vec![(input.location.clone(), text.to_owned())];
    while let Some((from, text)) = pending.pop() {
        let Ok(root) = uf_soap::xml::parse(&text) else {
            continue;
        };
        for cited in uf_soap::wsdl::imports(&root) {
            let cited = uf_soap::wsdl::resolve(&from, &cited);
            let known = cited == input.location || input.files.contains_key(&cited);
            if known || cited.contains("://") || input.files.len() >= MAX_FILES {
                continue;
            }
            let file = base.join(&cited);
            let small = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
            if let Some(bytes) = small.then(|| std::fs::read(&file).ok()).flatten() {
                pending.push((cited.clone(), uf_soap::xml::decode(&bytes)));
                input.files.insert(cited, bytes);
            }
        }
    }
}

/// Fichiers retenus par `wanted` sous `dir`, sous-dossiers compris, sauf `main`
/// à la racine.
fn read_folder(
    dir: &Path,
    prefix: &str,
    main: &str,
    wanted: &dyn Fn(&str) -> bool,
    input: &mut Input,
) {
    const MAX_FILES: usize = 20_000;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = join(prefix, &name);
        // `file_type` ne suit pas les liens : pas de boucle ni de sortie du dossier.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if input.files.len() >= MAX_FILES {
            return;
        }
        if kind.is_dir() && !name.starts_with('.') && name != "node_modules" {
            read_folder(&entry.path(), &path, main, wanted, input);
        } else if kind.is_file()
            && wanted(&name)
            && path != main
            && let Ok(bytes) = std::fs::read(entry.path())
        {
            input.files.insert(path, bytes);
        }
    }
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
    let import = &*relocated(storage, import);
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
    if let (Some(spec), Some(path)) = (write_extras(storage, import)?, &folder_path)
        && let Item::Folder(mut folder) = read_file(storage, path)?.item
    {
        crate::specs::imported(storage, &folder, import, &spec)?;
        folder.spec = Some(spec);
        write(storage, path, Item::Folder(folder))?;
    }
    tree.reconcile()?;
    Ok(folder_path)
}

pub(crate) fn read_item(storage: &dyn Storage, path: &str) -> Result<Item, CoreError> {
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
            Item::Ws(request) => ImportItem::Live(Box::new(Live::Ws(request))),
            Item::Sse(request) => ImportItem::Live(Box::new(Live::Sse(request))),
            Item::Sio(request) => ImportItem::Live(Box::new(Live::Sio(request))),
            Item::Grpc(request) => ImportItem::Live(Box::new(Live::Grpc(request))),
            Item::Mqtt(request) => ImportItem::Live(Box::new(Live::Mqtt(request))),
            _ => continue,
        });
    }
    Ok(out)
}

/// Scripts avec le dialecte qui s'y applique : le leur, sinon celui du dossier le
/// plus proche qui en déclare un, comme à l'exécution.
pub(crate) fn with_dialect(mut scripts: Scripts, above: &Option<String>) -> Scripts {
    if scripts.dialect.is_none() {
        scripts.dialect.clone_from(above);
    }
    scripts
}

fn spread_dialect(items: &mut [ImportItem], above: &Option<String>) {
    for item in items {
        let slot = match item {
            ImportItem::Folder { folder, .. } => &mut folder.scripts,
            ImportItem::Request { request, .. } => &mut request.scripts,
            ImportItem::Graphql(request) => &mut request.scripts,
            ImportItem::Soap(request) => &mut request.scripts,
            ImportItem::Live(_) => continue,
        };
        *slot = slot.take().map(|s| with_dialect(s, above));
        if let ImportItem::Folder { folder, children } = item {
            let own = folder.scripts.as_ref().and_then(|s| s.dialect.clone());
            spread_dialect(children, &own.or_else(|| above.clone()));
        }
    }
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
    let dialect = root.scripts.as_ref().and_then(|s| s.dialect.clone());
    spread_dialect(&mut out.items, &dialect);
    out.root = root;
    Ok(out)
}

/// Format d'export d'après son code (`postman`, `opencollection`, `http-file`…,
/// ou `plugin:<id>`).
pub fn export_format(code: &str) -> Result<Target, CoreError> {
    if let Some(plugin) = code.strip_prefix(crate::plugins::PREFIX) {
        return Ok(Target::Plugin(plugin.to_owned()));
    }
    EXPORTS
        .iter()
        .copied()
        .find(|format| format.code() == code)
        .map(Target::Format)
        .ok_or_else(|| CoreError::new("export-unknown-format").arg("format", code.to_owned()))
}

/// Écrit un import déjà lu dans un autre format.
pub fn export_import(import: &Import, target: &Target) -> Result<Export, CoreError> {
    write_target(import, target, &[])
}

fn write_target(
    import: &Import,
    target: &Target,
    collection: &[String],
) -> Result<Export, CoreError> {
    match target {
        Target::Plugin(id) => crate::plugins::current().export(id, import, collection),
        Target::Format(format) => uf_convert::export(import, *format)
            .ok_or_else(|| CoreError::new("export-unknown-format").arg("format", format.code())),
    }
}

/// Exporte la collection, ou le dossier `folder`. Les environnements ne suivent
/// que la collection entière ; leurs secrets restent au trousseau. Postman les lit
/// à part : ils s'exportent un par un.
pub fn export(
    tree: &Tree,
    folder: Option<&str>,
    target: impl Into<Target>,
) -> Result<Export, CoreError> {
    let target = target.into();
    let format = match &target {
        Target::Format(format) => *format,
        Target::Plugin(_) => Format::Plugin,
    };
    let mut import = read_collection(tree, folder)?;
    if folder.is_none() && format != Format::Postman {
        import.environments = crate::variables::environment_entries(tree.storage())
            .into_iter()
            .map(|entry| entry.env)
            .collect();
    }
    if folder.is_none() {
        crate::automation_export::append(tree, format, &mut import)?;
    }
    let plugins = crate::plugins::of_collection(tree.storage());
    let mut out = write_target(&import, &target, &plugins)?;
    out.report
        .ignored
        .splice(0..0, import.report.ignored.iter().cloned());
    Ok(out)
}

/// Écrit les fichiers d'un export. Seul `main`, choisi par l'utilisateur, peut
/// remplacer un fichier ; les autres vont à côté, jamais sur un fichier existant.
pub fn write_export(export: &Export, main: &Path) -> Result<Vec<PathBuf>, CoreError> {
    let dir = main.parent().unwrap_or(Path::new(""));
    let mut out = vec![main.to_owned()];
    for (name, _) in export.files.iter().skip(1) {
        let path = dir.join(name);
        if path.exists() || path == main {
            return Err(
                CoreError::new("export-file-exists").arg("path", path.display().to_string())
            );
        }
        out.push(path);
    }
    for (path, (_, text)) in out.iter().zip(&export.files) {
        std::fs::write(path, text).map_err(|e| {
            CoreError::new("io")
                .arg("path", path.display().to_string())
                .arg("message", e.to_string())
        })?;
    }
    Ok(out)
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
    /// Collections créées : plusieurs pour un export de compte.
    pub collections: u32,
    pub requests: u32,
    pub nodes: Vec<ImportNode>,
    pub environments: Vec<String>,
    pub files: Vec<String>,
    pub automations: Vec<String>,
    /// Adresses à télécharger pour compléter l'import, sur demande.
    pub missing: Vec<String>,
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
            ImportItem::Live(live) => {
                let kind = match live.as_ref() {
                    Live::Ws(_) => EntryKind::Ws,
                    Live::Sse(_) => EntryKind::Sse,
                    Live::Sio(_) => EntryKind::Sio,
                    Live::Grpc(_) => EntryKind::Grpc,
                    Live::Mqtt(_) => EntryKind::Mqtt,
                };
                (kind, None)
            }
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

pub fn notes(list: &[uf_convert::Note]) -> Vec<ImportNote> {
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
        collections: 1,
        requests: u32::try_from(import.requests()).unwrap_or(u32::MAX),
        nodes: list,
        environments: import.environments.iter().map(|e| e.name.clone()).collect(),
        files: import.files.iter().map(|(p, _)| p.clone()).collect(),
        automations: import.automations.iter().map(|a| a.name.clone()).collect(),
        missing: import.missing.clone(),
        secrets: u32::try_from(import.secrets.len()).unwrap_or(u32::MAX),
        approximations: notes(&import.report.approximations),
        ignored: notes(&import.report.ignored),
    }
}

/// Résumé de plusieurs collections : chacune devient un dossier de l'aperçu.
pub fn summary_all(imports: &[Import]) -> ImportSummary {
    if let [only] = imports {
        return summary(only);
    }
    let mut out = ImportSummary {
        format: imports
            .first()
            .map_or(String::new(), |i| i.format.code().to_owned()),
        name: String::new(),
        collections: u32::try_from(imports.len()).unwrap_or(u32::MAX),
        requests: 0,
        nodes: Vec::new(),
        environments: Vec::new(),
        files: Vec::new(),
        automations: Vec::new(),
        missing: Vec::new(),
        secrets: 0,
        approximations: Vec::new(),
        ignored: Vec::new(),
    };
    let mut names = Vec::new();
    for import in imports {
        let mut one = summary(import);
        let place = |notes: &mut Vec<ImportNote>| {
            for note in notes {
                note.location = format!("{} — {}", one.name, note.location);
            }
        };
        place(&mut one.approximations);
        place(&mut one.ignored);
        out.requests = out.requests.saturating_add(one.requests);
        out.secrets = out.secrets.saturating_add(one.secrets);
        out.nodes.push(ImportNode {
            depth: 0,
            kind: EntryKind::Folder,
            name: one.name.clone(),
            method: None,
        });
        out.nodes.extend(one.nodes.into_iter().map(|mut node| {
            node.depth += 1;
            node
        }));
        for name in one.environments {
            if !out.environments.contains(&name) {
                out.environments.push(name);
            }
        }
        out.files.extend(one.files);
        out.automations.extend(one.automations);
        out.missing.extend(one.missing);
        out.approximations.append(&mut one.approximations);
        out.ignored.append(&mut one.ignored);
        names.push(one.name);
    }
    out.name = names.join(", ");
    out
}

/// Télécharge `url` pour l'importer ; ses imports relatifs partent de là.
pub fn download_input(engine: &uf_exec::HttpEngine, url: &str) -> Result<Input, CoreError> {
    let bytes = download(engine, url)?;
    let name = url
        .split(['?', '#'])
        .next()
        .and_then(|u| u.rsplit('/').find(|s| !s.is_empty()))
        .unwrap_or("import");
    let mut input = Input::new(name, bytes);
    input.location = url.trim().to_owned();
    Ok(input)
}

/// Télécharge ce que l'aperçu dit manquant, et rien d'autre.
pub fn fetch_missing(
    engine: &uf_exec::HttpEngine,
    input: &mut Input,
    missing: &[String],
) -> Result<(), CoreError> {
    for url in missing {
        let bytes = download(engine, url)?;
        input.files.insert(url.clone(), bytes);
    }
    Ok(())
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
        graphql: None,
        decode: None,
        inspect: None,
        llm: None,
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
