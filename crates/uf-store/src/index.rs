//! Index compact d'une collection (arbre de l'UI) et opérations sur les
//! éléments : créer, renommer, dupliquer, supprimer, déplacer.
//!
//! Les nœuds sont identifiés par leur chemin (unique) ; l'`id` du fichier sert
//! aux liens. Le dossier racine `collection/_folder.yaml` n'est pas un nœud :
//! ses enfants ont `parent: None`.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use uf_model::automation::Automation;
use uf_model::collection::{FORMAT, Folder, GraphqlTransport, Request};
use uf_model::node::{Map, Node};
use uf_model::{CoreError, order, slug};

use crate::collection::{Collection, read_text, save};
use crate::file::{self, Item, ItemFile, Kind, request_stem};
use crate::storage::Storage;

/// Dossier des éléments de la collection.
pub const ROOT_DIR: &str = "collection";
const FOLDER_FILE: &str = "_folder.yaml";
const REQUEST_EXT: &str = ".req.yaml";
/// Dossier des automatisations, à côté de `collection/`.
pub const AUTOMATIONS_DIR: &str = "automations";
const AUTOMATION_EXT: &str = ".auto.yaml";

/// Extension d'un fichier de requête (`.req.yaml`, `.ws.yaml`…).
fn request_ext(path: &str) -> &'static str {
    file::request_kind(path).map_or(REQUEST_EXT, |(_, extension)| extension)
}

/// Type d'un nœud de l'arbre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Folder,
    Request,
    Soap,
    Graphql,
    Ws,
    Sse,
    Sio,
    Grpc,
    Mqtt,
    Llm,
    Mcp,
    Example,
    /// Automatisation (`automations/`), toujours à la racine de l'arbre.
    Automation,
}

impl EntryKind {
    /// Type de fichier d'une requête ; `None` pour les autres nœuds.
    pub fn request_kind(self) -> Option<Kind> {
        Some(match self {
            EntryKind::Request => Kind::Request,
            EntryKind::Soap => Kind::Soap,
            EntryKind::Graphql => Kind::Graphql,
            EntryKind::Ws => Kind::Ws,
            EntryKind::Sse => Kind::Sse,
            EntryKind::Sio => Kind::Sio,
            EntryKind::Grpc => Kind::Grpc,
            EntryKind::Mqtt => Kind::Mqtt,
            EntryKind::Llm => Kind::Llm,
            EntryKind::Mcp => Kind::Mcp,
            EntryKind::Folder | EntryKind::Example | EntryKind::Automation => return None,
        })
    }

    /// Vrai pour une requête, quel que soit son protocole.
    pub fn is_request(self) -> bool {
        self.request_kind().is_some()
    }

    /// Vrai pour une requête qui s'exécute sans interface : runner, watch,
    /// `ufetch send`.
    pub fn is_runnable(self) -> bool {
        self.is_http() || matches!(self, EntryKind::Ws | EntryKind::Sse | EntryKind::Sio)
    }

    /// Vrai pour une requête à réponse unique.
    pub fn is_http(self) -> bool {
        matches!(
            self,
            EntryKind::Request | EntryKind::Soap | EntryKind::Graphql | EntryKind::Llm
        )
    }
}

/// Nœud de l'arbre, sans body ni script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct IndexEntry {
    pub id: String,
    /// Chemin du fichier (`collection/users/_folder.yaml` pour un dossier).
    pub path: String,
    pub kind: EntryKind,
    pub name: String,
    pub order: Option<String>,
    /// Chemin du parent ; `None` à la racine. Calculé par l'index.
    pub parent: Option<String>,
    pub method: Option<String>,
    pub url: Option<String>,
    /// Première ligne de la description. Champ exigé : une entrée de cache écrite
    /// avant lui est relue sur le disque.
    #[serde(deserialize_with = "Option::deserialize")]
    #[cfg_attr(feature = "specta", specta(type = Option<String>))]
    pub docs: Option<String>,
}

/// Au-delà, l'infobulle de l'arbre ne se lit plus d'un coup d'œil.
const SUMMARY_CHARS: usize = 200;

/// Première ligne d'un markdown, sans sa mise en forme.
fn summary(markdown: &str) -> Option<String> {
    let line = markdown
        .lines()
        .map(|line| line.trim().trim_start_matches(['#', '>', '*', '-', ' ']))
        .find(|line| !line.is_empty())?;
    let line = line.replace("**", "").replace('`', "");
    let mut out: String = line.chars().take(SUMMARY_CHARS).collect();
    if out.len() < line.len() {
        out.push('…');
    }
    Some(out)
}

/// Nœud d'après un fichier lu ; `None` pour ce qui n'est pas dans l'arbre.
pub fn entry_of(path: &str, file: &ItemFile) -> Option<IndexEntry> {
    let entry = |kind, id: &str, name: String, order: &Option<String>| IndexEntry {
        id: id.to_owned(),
        path: path.to_owned(),
        kind,
        name,
        order: order.clone(),
        parent: None,
        method: None,
        url: None,
        docs: file
            .item
            .docs()
            .and_then(Option::as_deref)
            .and_then(summary),
    };
    match &file.item {
        Item::Folder(_) if path == root_folder() => None,
        Item::Folder(f) => {
            let name = f
                .name
                .clone()
                .unwrap_or_else(|| last_segment(dir_of(path)).to_owned());
            Some(entry(EntryKind::Folder, &f.id, name, &f.order))
        }
        Item::Request(r) => Some(IndexEntry {
            method: Some(r.method.clone()),
            url: Some(r.url.clone()),
            ..entry(EntryKind::Request, &r.id, r.name.clone(), &r.order)
        }),
        Item::Soap(r) => Some(IndexEntry {
            url: Some(r.url.clone()),
            ..entry(EntryKind::Soap, &r.id, r.name.clone(), &r.order)
        }),
        Item::Graphql(r) => Some(IndexEntry {
            method: Some(
                match r.transport {
                    GraphqlTransport::Get | GraphqlTransport::Ws => "GET",
                    GraphqlTransport::Post
                    | GraphqlTransport::Multipart
                    | GraphqlTransport::Sse => "POST",
                }
                .to_owned(),
            ),
            url: Some(r.url.clone()),
            ..entry(EntryKind::Graphql, &r.id, r.name.clone(), &r.order)
        }),
        Item::Ws(r) => Some(IndexEntry {
            url: Some(r.url.clone()),
            ..entry(EntryKind::Ws, &r.id, r.name.clone(), &r.order)
        }),
        Item::Sse(r) => Some(IndexEntry {
            method: Some(r.method.clone()),
            url: Some(r.url.clone()),
            ..entry(EntryKind::Sse, &r.id, r.name.clone(), &r.order)
        }),
        Item::Sio(r) => Some(IndexEntry {
            url: Some(r.url.clone()),
            ..entry(EntryKind::Sio, &r.id, r.name.clone(), &r.order)
        }),
        Item::Grpc(r) => Some(IndexEntry {
            url: Some(r.url.clone()),
            ..entry(EntryKind::Grpc, &r.id, r.name.clone(), &r.order)
        }),
        Item::Mqtt(r) => Some(IndexEntry {
            url: Some(r.broker.clone()),
            ..entry(EntryKind::Mqtt, &r.id, r.name.clone(), &r.order)
        }),
        Item::Llm(r) => Some(IndexEntry {
            url: r.url.clone(),
            ..entry(EntryKind::Llm, &r.id, r.name.clone(), &r.order)
        }),
        Item::Mcp(r) => Some(IndexEntry {
            url: r.url.clone().or_else(|| r.command.clone()),
            ..entry(EntryKind::Mcp, &r.id, r.name.clone(), &r.order)
        }),
        Item::Example(e) => Some(entry(EntryKind::Example, &e.id, e.name.clone(), &e.order)),
        Item::Automation(a) => Some(entry(EntryKind::Automation, &a.id, a.name.clone(), &None)),
        Item::Manifest(_)
        | Item::Environment(_)
        | Item::Snapshot(_)
        | Item::Mock(_)
        | Item::Load(_)
        | Item::Note(_) => None,
    }
}

fn root_folder() -> String {
    format!("{ROOT_DIR}/{FOLDER_FILE}")
}

/// Dossier contenant `path` (`""` à la racine).
fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn last_segment(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// Dossier qu'un nœud représente (dossier) ou qui le contient (requête, exemple).
fn folder_dir(entry: &IndexEntry) -> &str {
    dir_of(&entry.path)
}

/// Index en mémoire, par chemin.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    entries: BTreeMap<String, IndexEntry>,
}

/// Modification de l'index après une relecture.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Upsert(IndexEntry),
    Remove(String),
}

impl Index {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_collection(collection: &Collection) -> Self {
        let mut index = Self::new();
        index.apply(
            collection
                .entries
                .iter()
                .filter_map(|e| entry_of(&e.path, &e.file))
                .map(Change::Upsert),
        );
        index
    }

    pub fn apply(&mut self, changes: impl IntoIterator<Item = Change>) {
        for change in changes {
            match change {
                Change::Upsert(entry) => {
                    self.entries.insert(entry.path.clone(), entry);
                }
                Change::Remove(path) => {
                    self.entries.remove(&path);
                }
            }
        }
        let parents: Vec<(String, Option<String>)> = self
            .entries
            .values()
            .map(|e| (e.path.clone(), self.resolve_parent(e)))
            .collect();
        for (path, parent) in parents {
            if let Some(e) = self.entries.get_mut(&path) {
                e.parent = parent;
            }
        }
    }

    pub fn get(&self, path: &str) -> Option<&IndexEntry> {
        self.entries.get(path)
    }

    /// Nœud portant l'identifiant `id` (parcours linéaire).
    pub fn by_id(&self, id: &str) -> Option<&IndexEntry> {
        self.entries.values().find(|entry| entry.id == id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Chemins indexés.
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    /// Dossier le plus proche qui contient `dir` ; un dossier sans `_folder.yaml`
    /// est transparent.
    fn folder_containing(&self, mut dir: &str) -> Option<String> {
        while dir != ROOT_DIR && dir.starts_with(ROOT_DIR) {
            let candidate = join(dir, FOLDER_FILE);
            if self.entries.contains_key(&candidate) {
                return Some(candidate);
            }
            dir = dir_of(dir);
        }
        None
    }

    fn resolve_parent(&self, entry: &IndexEntry) -> Option<String> {
        let dir = folder_dir(entry);
        match entry.kind {
            EntryKind::Automation => None,
            EntryKind::Folder => self.folder_containing(dir_of(dir)),
            EntryKind::Example => {
                let request = dir
                    .strip_suffix(".examples")
                    .map(|stem| format!("{stem}{REQUEST_EXT}"));
                match request {
                    Some(r) if self.entries.contains_key(&r) => Some(r),
                    _ => self.folder_containing(dir_of(dir)),
                }
            }
            _ => self.folder_containing(dir),
        }
    }

    /// Enfants de `parent`, triés : ceux qui ont un `order` d'abord (par clé), puis par nom.
    pub fn children(&self, parent: Option<&str>) -> Vec<&IndexEntry> {
        let mut children: Vec<&IndexEntry> = self
            .entries
            .values()
            .filter(|e| e.parent.as_deref() == parent)
            .collect();
        children.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
        children
    }

    /// Tous les nœuds en ordre d'arbre (parcours en profondeur).
    pub fn ordered(&self) -> Vec<IndexEntry> {
        let mut by_parent: HashMap<Option<&str>, Vec<&IndexEntry>> = HashMap::new();
        for e in self.entries.values() {
            by_parent.entry(e.parent.as_deref()).or_default().push(e);
        }
        for list in by_parent.values_mut() {
            list.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
        }
        let mut out = Vec::with_capacity(self.entries.len());
        let mut stack: Vec<&IndexEntry> = by_parent
            .get(&None)
            .map(|l| l.iter().rev().copied().collect())
            .unwrap_or_default();
        while let Some(e) = stack.pop() {
            out.push(e.clone());
            if let Some(children) = by_parent.get(&Some(e.path.as_str())) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }
}

/// Les automatisations viennent après les éléments de la collection.
fn sort_key(e: &IndexEntry) -> (bool, bool, &str, String, &str) {
    (
        e.kind == EntryKind::Automation,
        e.order.is_none(),
        e.order.as_deref().unwrap_or(""),
        e.name.to_lowercase(),
        &e.path,
    )
}

// --- Opérations sur disque ---

fn io(path: &str) -> impl Fn(std::io::Error) -> CoreError + '_ {
    move |e| {
        CoreError::new("io")
            .arg("path", path)
            .arg("message", e.to_string())
    }
}

fn unknown(path: &str) -> CoreError {
    CoreError::new("item-unknown").arg("path", path)
}

fn read(storage: &dyn Storage, path: &str) -> Result<ItemFile, CoreError> {
    let kind = Kind::of(path).ok_or_else(|| unknown(path))?;
    file::read(kind, &read_text(storage, path)?)
}

fn write(storage: &dyn Storage, path: &str, item: Item, header: String) -> Result<(), CoreError> {
    save(
        storage,
        path,
        &ItemFile {
            header,
            item,
            read_only: None,
        },
    )
}

/// Dossier où ranger les enfants de `parent` (un dossier, ou la racine).
fn container(index: &Index, parent: Option<&str>) -> Result<String, CoreError> {
    match parent {
        None => Ok(ROOT_DIR.to_owned()),
        Some(p) => match index.get(p) {
            Some(e) if e.kind == EntryKind::Folder => Ok(folder_dir(e).to_owned()),
            _ => Err(CoreError::new("item-parent-invalid").arg("path", p)),
        },
    }
}

/// Clé d'ordre pour une insertion à la position `position` parmi `siblings`.
/// Une position parmi les éléments sans `order` place l'élément après les ordonnés.
fn order_at(siblings: &[&IndexEntry], position: usize) -> Result<String, CoreError> {
    let ordered: Vec<&str> = siblings.iter().filter_map(|e| e.order.as_deref()).collect();
    let position = position.min(ordered.len());
    let before = position.checked_sub(1).map(|i| ordered[i]);
    let after = ordered.get(position).copied();
    order::between(before, after).map_err(|_| CoreError::new("order-invalid"))
}

/// Chemin libre `dir/<slug><suffix>` pour `name`.
fn free_path(storage: &dyn Storage, dir: &str, name: &str, suffix: &str) -> String {
    let stem = slug::unique(&slug::slugify(name), |s| {
        storage.exists(&join(dir, &format!("{s}{suffix}")))
    });
    join(dir, &format!("{stem}{suffix}"))
}

/// Enveloppe vide d'une nouvelle requête SOAP 1.1.
const SOAP_SKELETON: &str = "<soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\">\n  <soap:Body>\n  </soap:Body>\n</soap:Envelope>\n";

/// Crée un dossier ou une requête à la fin de `parent`. Renvoie le chemin.
pub fn create(
    storage: &dyn Storage,
    index: &Index,
    kind: EntryKind,
    parent: Option<&str>,
    name: &str,
    id: String,
) -> Result<String, CoreError> {
    if kind == EntryKind::Automation {
        if let Some(parent) = parent {
            return Err(CoreError::new("item-parent-invalid").arg("path", parent));
        }
        let path = free_path(storage, AUTOMATIONS_DIR, name, AUTOMATION_EXT);
        let item = Item::Automation(Automation {
            format: FORMAT,
            id,
            name: name.to_owned(),
            docs: None,
            inputs: Vec::new(),
            defaults: None,
            max_duration_ms: None,
            steps: Vec::new(),
            outputs: Vec::new(),
            extra: Map::new(),
        });
        write(storage, &path, item, String::new())?;
        return Ok(path);
    }
    let dir = container(index, parent)?;
    let order = Some(order_at(&index.children(parent), usize::MAX)?);
    match kind {
        EntryKind::Folder => {
            let folder = free_path(storage, &dir, name, "");
            let path = join(&folder, FOLDER_FILE);
            let item = Item::Folder(Folder {
                format: FORMAT,
                id,
                name: Some(name.to_owned()),
                order,
                headers: Vec::new(),
                variables: Vec::new(),
                auth: None,
                scripts: None,
                settings: None,
                docs: None,
                spec: None,
                extra: Map::new(),
            });
            write(storage, &path, item, String::new())?;
            Ok(path)
        }
        kind => {
            let kind = kind
                .request_kind()
                .ok_or_else(|| CoreError::new("item-parent-invalid").arg("path", &*dir))?;
            let mut item = blank(kind)?;
            if let Some(head) = item.head_mut() {
                *head.id = id;
                *head.name = name.to_owned();
                *head.order = order;
            }
            let extension = file::REQUEST_KINDS
                .iter()
                .find(|(known, _)| *known == kind)
                .map_or(REQUEST_EXT, |(_, extension)| extension);
            let path = free_path(storage, &dir, name, extension);
            write(storage, &path, item, String::new())?;
            Ok(path)
        }
    }
}

/// Requête vide d'un protocole, prête à être remplie.
fn blank(kind: Kind) -> Result<Item, CoreError> {
    let envelope = SOAP_SKELETON;
    let own: &[(&str, &str)] = match kind {
        Kind::Request | Kind::Sse => &[("method", "GET"), ("url", "")],
        Kind::Soap => &[("url", ""), ("soapVersion", "1.1"), ("envelope", envelope)],
        Kind::Grpc => &[("url", ""), ("service", ""), ("method", "")],
        Kind::Mqtt => &[("broker", "")],
        Kind::Llm => &[("provider", "openai"), ("model", "")],
        Kind::Mcp => &[("transport", "stdio")],
        _ => &[("url", "")],
    };
    let mut map = Map::new();
    map.push("format", Node::plain(FORMAT.to_string()));
    for (key, value) in [("id", ""), ("name", "")].iter().chain(own) {
        map.push(*key, Node::string(*value));
    }
    if kind == Kind::Graphql {
        let mut body = Map::new();
        body.push("query", Node::string(""));
        map.push("graphql", Node::Map(body));
    }
    Item::from_node(kind, Node::Map(map))
}

/// Fichiers qui accompagnent une requête : exemples et body externalisé.
fn companions(storage: &dyn Storage, path: &str) -> Result<Vec<String>, CoreError> {
    let stem = request_stem(path);
    let dir = dir_of(path);
    let body = format!("{stem}.body.");
    let examples = format!("{stem}.examples/");
    Ok(storage
        .list(dir)
        .map_err(io(dir))?
        .into_iter()
        .filter(|p| p.starts_with(&body) || p.starts_with(&examples))
        .collect())
}

/// Remplace le préfixe `from` par `to` dans le `src` d'un body externalisé.
fn rebase_src(request: &mut Request, from: &str, to: &str) {
    if let Some(src) = request.body.as_mut().and_then(|b| b.src.as_mut())
        && let Some(rest) = src.strip_prefix(&format!("./{from}"))
    {
        *src = format!("./{to}{rest}");
    }
}

/// Réécrit (ou déplace) une requête et ses fichiers compagnons. `edit` reçoit
/// l'id, le nom et l'ordre.
fn relocate_request(
    storage: &dyn Storage,
    from: &str,
    to: &str,
    edit: impl FnOnce(&mut String, &mut String, &mut Option<String>),
) -> Result<(), CoreError> {
    let mut file = read(storage, from)?;
    let head = file.item.head_mut().ok_or_else(|| unknown(from))?;
    edit(head.id, head.name, head.order);
    let (from_stem, to_stem) = (request_stem(from), request_stem(to));
    if from != to {
        if let Item::Request(request) = &mut file.item {
            rebase_src(request, from_stem, to_stem);
        }
        for path in companions(storage, from)? {
            let target = format!("{to_stem}{}", &path[from_stem.len()..]);
            storage.rename(&path, &target).map_err(io(&path))?;
        }
    }
    write(storage, to, file.item, file.header)?;
    if from != to {
        storage.remove(from).map_err(io(from))?;
    }
    Ok(())
}

/// Déplace un dossier et met à jour son `_folder.yaml` et les `src` de ses requêtes.
fn relocate_folder(
    storage: &dyn Storage,
    from_dir: &str,
    to_dir: &str,
    edit: impl FnOnce(&mut Folder),
) -> Result<(), CoreError> {
    if from_dir != to_dir {
        storage.rename(from_dir, to_dir).map_err(io(from_dir))?;
        for path in storage.list(to_dir).map_err(io(to_dir))? {
            if path.ends_with(REQUEST_EXT) {
                let file = read(storage, &path)?;
                if let Item::Request(mut r) = file.item {
                    let before = r.clone();
                    rebase_src(&mut r, from_dir, to_dir);
                    if r != before {
                        write(storage, &path, Item::Request(r), file.header)?;
                    }
                }
            }
        }
    }
    let path = join(to_dir, FOLDER_FILE);
    let file = read(storage, &path)?;
    let Item::Folder(mut folder) = file.item else {
        return Err(unknown(&path));
    };
    edit(&mut folder);
    write(storage, &path, Item::Folder(folder), file.header)
}

fn entry<'a>(index: &'a Index, path: &str) -> Result<&'a IndexEntry, CoreError> {
    index.get(path).ok_or_else(|| unknown(path))
}

/// Renomme (champ `name` et nom de fichier). Renvoie le nouveau chemin.
pub fn rename(
    storage: &dyn Storage,
    index: &Index,
    path: &str,
    name: &str,
) -> Result<String, CoreError> {
    let e = entry(index, path)?;
    let dir = dir_of(folder_dir(e)).to_owned();
    match e.kind {
        EntryKind::Folder => {
            let from = folder_dir(e).to_owned();
            let to = if slug::slugify(name) == last_segment(&from) {
                from.clone()
            } else {
                free_path(storage, &dir, name, "")
            };
            relocate_folder(storage, &from, &to, |f| f.name = Some(name.to_owned()))?;
            Ok(join(&to, FOLDER_FILE))
        }
        EntryKind::Example => {
            let file = read(storage, path)?;
            let Item::Example(mut example) = file.item else {
                return Err(unknown(path));
            };
            example.name = name.to_owned();
            write(storage, path, Item::Example(example), file.header)?;
            Ok(path.to_owned())
        }
        EntryKind::Automation => {
            let to = if path
                == join(
                    AUTOMATIONS_DIR,
                    &format!("{}{AUTOMATION_EXT}", slug::slugify(name)),
                ) {
                path.to_owned()
            } else {
                free_path(storage, AUTOMATIONS_DIR, name, AUTOMATION_EXT)
            };
            write_automation(storage, path, &to, |a| a.name = name.to_owned())?;
            if to != path {
                storage.remove(path).map_err(io(path))?;
            }
            Ok(to)
        }
        // Une requête, quel que soit son protocole.
        _ => {
            let dir = folder_dir(e);
            let to = if slug::slugify(name) == last_segment(request_stem(path)) {
                path.to_owned()
            } else {
                free_path(storage, dir, name, request_ext(path))
            };
            relocate_request(storage, path, &to, |_, n, _| *n = name.to_owned())?;
            Ok(to)
        }
    }
}

/// Écrit dans `to` l'automatisation de `from`, modifiée par `edit`.
fn write_automation(
    storage: &dyn Storage,
    from: &str,
    to: &str,
    edit: impl FnOnce(&mut Automation),
) -> Result<(), CoreError> {
    let file = read(storage, from)?;
    let Item::Automation(mut automation) = file.item else {
        return Err(unknown(from));
    };
    edit(&mut automation);
    write(storage, to, Item::Automation(automation), file.header)
}

/// Supprime un élément ; un dossier est supprimé avec son contenu.
pub fn delete(storage: &dyn Storage, index: &Index, path: &str) -> Result<(), CoreError> {
    let e = entry(index, path)?;
    match e.kind {
        EntryKind::Folder => storage.remove(folder_dir(e)).map_err(io(path)),
        EntryKind::Example | EntryKind::Automation => storage.remove(path).map_err(io(path)),
        // Une requête, quel que soit son protocole.
        _ => {
            for p in companions(storage, path)? {
                storage.remove(&p).map_err(io(&p))?;
            }
            storage.remove(path).map_err(io(path))
        }
    }
}

/// Donne un nouvel id à chaque fichier copié.
fn reidentify(item: &mut Item, id: String) {
    match item {
        Item::Folder(i) => i.id = id,
        Item::Example(i) => i.id = id,
        Item::Environment(i) => i.id = id,
        Item::Manifest(i) => i.id = id,
        Item::Snapshot(i) => i.id = id,
        Item::Automation(i) => i.id = id,
        Item::Mock(i) => i.id = id,
        Item::Load(i) => i.id = id,
        Item::Note(i) => i.id = id,
        request => {
            if let Some(head) = request.head_mut() {
                *head.id = id;
            }
        }
    }
}

/// Copie un élément juste après lui, sous le nom `name`, avec de nouveaux id.
pub fn duplicate(
    storage: &dyn Storage,
    index: &Index,
    path: &str,
    name: &str,
    new_id: &mut dyn FnMut() -> String,
) -> Result<String, CoreError> {
    let e = entry(index, path)?;
    let siblings = index.children(e.parent.as_deref());
    let position = siblings
        .iter()
        .filter(|s| s.order.is_some())
        .position(|s| s.path == e.path)
        .map_or(usize::MAX, |i| i + 1);
    let order = Some(order_at(&siblings, position)?);
    match e.kind {
        EntryKind::Folder => {
            let from = folder_dir(e).to_owned();
            let to = free_path(storage, dir_of(&from), name, "");
            for p in storage.list(&from).map_err(io(&from))? {
                let target = format!("{to}{}", &p[from.len()..]);
                match Kind::of(&p) {
                    Some(kind) => {
                        let mut file = file::read(kind, &read_text(storage, &p)?)?;
                        reidentify(&mut file.item, new_id());
                        if let Item::Request(r) = &mut file.item {
                            rebase_src(r, &from, &to);
                        }
                        write(storage, &target, file.item, file.header)?;
                    }
                    None => {
                        let bytes = storage.read(&p).map_err(io(&p))?;
                        storage.write(&target, &bytes).map_err(io(&target))?;
                    }
                }
            }
            relocate_folder(storage, &to, &to, |f| {
                f.name = Some(name.to_owned());
                f.order = order;
            })?;
            Ok(join(&to, FOLDER_FILE))
        }
        EntryKind::Automation => {
            let to = free_path(storage, AUTOMATIONS_DIR, name, AUTOMATION_EXT);
            write_automation(storage, path, &to, |a| {
                a.id = new_id();
                a.name = name.to_owned();
            })?;
            Ok(to)
        }
        EntryKind::Example => Err(CoreError::new("item-parent-invalid").arg("path", path)),
        // Une requête, quel que soit son protocole.
        _ => {
            let to = free_path(storage, folder_dir(e), name, request_ext(path));
            let mut file = read(storage, path)?;
            let head = file.item.head_mut().ok_or_else(|| unknown(path))?;
            *head.id = new_id();
            *head.name = name.to_owned();
            *head.order = order;
            let (from_stem, to_stem) = (request_stem(path), request_stem(&to).to_owned());
            if let Item::Request(r) = &mut file.item {
                rebase_src(r, from_stem, &to_stem);
            }
            for p in companions(storage, path)?
                .into_iter()
                .filter(|p| p.starts_with(&format!("{from_stem}.body.")))
            {
                let bytes = storage.read(&p).map_err(io(&p))?;
                let target = format!("{to_stem}{}", &p[from_stem.len()..]);
                storage.write(&target, &bytes).map_err(io(&target))?;
            }
            write(storage, &to, file.item, file.header)?;
            Ok(to)
        }
    }
}

/// Place un élément à la position `position` des enfants de `parent`. Dans le
/// même dossier, seul son `order` change (un seul fichier réécrit).
pub fn move_to(
    storage: &dyn Storage,
    index: &Index,
    path: &str,
    parent: Option<&str>,
    position: usize,
) -> Result<String, CoreError> {
    let e = entry(index, path)?;
    if matches!(e.kind, EntryKind::Example | EntryKind::Automation) {
        return Err(CoreError::new("item-move-invalid").arg("path", path));
    }
    let dir = container(index, parent)?;
    if e.kind == EntryKind::Folder {
        let own = folder_dir(e);
        if dir == own || dir.starts_with(&format!("{own}/")) {
            return Err(CoreError::new("item-move-invalid").arg("path", path));
        }
    }
    let siblings: Vec<&IndexEntry> = index
        .children(parent)
        .into_iter()
        .filter(|s| s.path != e.path)
        .collect();
    let order = Some(order_at(&siblings, position)?);
    let same_parent = e.parent.as_deref() == parent;
    match e.kind {
        EntryKind::Folder => {
            let from = folder_dir(e).to_owned();
            let to = if same_parent {
                from.clone()
            } else {
                free_path(storage, &dir, last_segment(&from), "")
            };
            relocate_folder(storage, &from, &to, |f| f.order = order)?;
            Ok(join(&to, FOLDER_FILE))
        }
        _ => {
            let to = if same_parent {
                path.to_owned()
            } else {
                free_path(
                    storage,
                    &dir,
                    last_segment(request_stem(path)),
                    request_ext(path),
                )
            };
            relocate_request(storage, path, &to, |_, _, o| *o = order)?;
            Ok(to)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::load;
    use crate::storage::MemStorage;

    fn request(id: &str, name: &str, order: Option<&str>) -> String {
        let order = order.map(|o| format!("order: {o}\n")).unwrap_or_default();
        format!("format: 1\nid: {id}\nname: {name}\n{order}method: GET\nurl: /{name}\n")
    }

    fn sample() -> MemStorage {
        let s = MemStorage::new();
        let files = [
            ("ufetch.yaml", "format: 1\nid: C\nname: Demo\n".to_owned()),
            (
                "collection/_folder.yaml",
                "format: 1\nid: ROOT\n".to_owned(),
            ),
            (
                "collection/users/_folder.yaml",
                "format: 1\nid: F1\nname: Users\norder: a0\n".to_owned(),
            ),
            (
                "collection/users/get.req.yaml",
                request("R1", "get", Some("a1")),
            ),
            (
                "collection/users/list.req.yaml",
                request("R2", "list", Some("a0")),
            ),
            (
                "collection/users/zeta.req.yaml",
                request("R3", "Zeta", None),
            ),
            (
                "collection/users/alpha.req.yaml",
                request("R4", "alpha", None),
            ),
            (
                "collection/users/get.examples/ok.yaml",
                "format: 1\nid: E1\nname: OK\nresponse:\n  status: 200\n".to_owned(),
            ),
            (
                "collection/health.req.yaml",
                request("R5", "health", Some("a1")),
            ),
            ("collection/loose/x.req.yaml", request("R6", "x", None)),
        ];
        for (p, t) in files {
            s.write(p, t.as_bytes()).unwrap();
        }
        s
    }

    fn index(s: &MemStorage) -> Index {
        let c = load(s).unwrap();
        assert!(c.issues.is_empty(), "{:?}", c.issues);
        Index::from_collection(&c)
    }

    fn names(index: &Index, parent: Option<&str>) -> Vec<String> {
        index
            .children(parent)
            .iter()
            .map(|e| e.name.clone())
            .collect()
    }

    #[test]
    fn orders_by_key_then_name_and_resolves_parents() {
        let s = sample();
        let i = index(&s);
        assert_eq!(names(&i, None), ["Users", "health", "x"]);
        assert_eq!(
            names(&i, Some("collection/users/_folder.yaml")),
            ["list", "get", "alpha", "Zeta"]
        );
        assert_eq!(names(&i, Some("collection/users/get.req.yaml")), ["OK"]);
        let ordered: Vec<_> = i.ordered().into_iter().map(|e| e.name).collect();
        assert_eq!(
            ordered,
            ["Users", "list", "get", "OK", "alpha", "Zeta", "health", "x"]
        );
        let get = i.get("collection/users/get.req.yaml").unwrap();
        assert_eq!(get.method.as_deref(), Some("GET"));
        assert_eq!(get.url.as_deref(), Some("/get"));
    }

    #[test]
    fn moving_within_a_folder_rewrites_one_file() {
        let s = sample();
        let i = index(&s);
        let before = s.snapshot();
        let users = Some("collection/users/_folder.yaml");
        let to = move_to(&s, &i, "collection/users/get.req.yaml", users, 0).unwrap();
        assert_eq!(to, "collection/users/get.req.yaml");
        let after = s.snapshot();
        let changed: Vec<_> = after
            .keys()
            .filter(|k| before.get(*k) != after.get(*k))
            .collect();
        assert_eq!(changed, ["collection/users/get.req.yaml"]);
        assert_eq!(names(&index(&s), users), ["get", "list", "alpha", "Zeta"]);
    }

    #[test]
    fn moving_between_folders_carries_companions() {
        let s = sample();
        s.write("collection/users/get.body.json", b"{}").unwrap();
        let text = String::from_utf8(s.read("collection/users/get.req.yaml").unwrap()).unwrap()
            + "body:\n  type: json\n  src: ./collection/users/get.body.json\n";
        s.write("collection/users/get.req.yaml", text.as_bytes())
            .unwrap();
        let i = index(&s);
        let to = move_to(&s, &i, "collection/users/get.req.yaml", None, 1).unwrap();
        assert_eq!(to, "collection/get.req.yaml");
        assert!(!s.exists("collection/users/get.req.yaml"));
        assert!(s.exists("collection/get.body.json"));
        assert!(s.exists("collection/get.examples/ok.yaml"));
        let moved = String::from_utf8(s.read(&to).unwrap()).unwrap();
        assert!(moved.contains("src: ./collection/get.body.json"), "{moved}");
        let i = index(&s);
        assert_eq!(names(&i, None), ["Users", "get", "health", "x"]);
        assert_eq!(names(&i, Some("collection/get.req.yaml")), ["OK"]);

        let folder = "collection/users/_folder.yaml";
        assert_eq!(
            move_to(&s, &i, folder, Some(folder), 0).unwrap_err().code,
            "item-move-invalid"
        );
    }

    #[test]
    fn creates_renames_duplicates_and_deletes() {
        let s = sample();
        let mut n = 0;
        let mut id = || {
            n += 1;
            format!("NEW{n}")
        };
        let i = index(&s);
        let users = Some("collection/users/_folder.yaml");
        let p = create(&s, &i, EntryKind::Request, users, "Get user", id()).unwrap();
        assert_eq!(p, "collection/users/get-user.req.yaml");
        let f = create(&s, &index(&s), EntryKind::Folder, None, "Users", id()).unwrap();
        assert_eq!(f, "collection/users-2/_folder.yaml");
        let text = String::from_utf8(s.read(&f).unwrap()).unwrap();
        assert!(file::is_formatted(&f, &text).unwrap());
        assert_eq!(names(&index(&s), users)[..2], ["list", "get"]);
        assert_eq!(names(&index(&s), None), ["Users", "health", "Users", "x"]);

        let r = rename(&s, &index(&s), "collection/users/get.req.yaml", "Fetch").unwrap();
        assert_eq!(r, "collection/users/fetch.req.yaml");
        assert!(s.exists("collection/users/fetch.examples/ok.yaml"));
        let r2 = rename(&s, &index(&s), &f, "Admins").unwrap();
        assert_eq!(r2, "collection/admins/_folder.yaml");

        let d = duplicate(
            &s,
            &index(&s),
            "collection/users/fetch.req.yaml",
            "Fetch copy",
            &mut id,
        )
        .unwrap();
        assert_eq!(d, "collection/users/fetch-copy.req.yaml");
        let i = index(&s);
        assert_eq!(i.get(&d).unwrap().id, "NEW3");
        let kids = names(&i, users);
        assert_eq!(kids[..3], ["list", "Fetch", "Fetch copy"]);
        let dup = duplicate(
            &s,
            &i,
            "collection/users/_folder.yaml",
            "Users copy",
            &mut id,
        )
        .unwrap();
        let i = index(&s);
        assert_eq!(names(&i, None)[..2], ["Users", "Users copy"]);
        assert_ne!(i.get(&dup).unwrap().id, "F1");
        assert!(
            i.get("collection/users-copy/fetch.req.yaml")
                .is_some_and(|e| e.id.starts_with("NEW"))
        );

        delete(&s, &i, "collection/users/fetch.req.yaml").unwrap();
        assert!(!s.exists("collection/users/fetch.examples/ok.yaml"));
        delete(&s, &index(&s), "collection/users-copy/_folder.yaml").unwrap();
        assert!(!s.exists("collection/users-copy"));
        assert_eq!(
            delete(&s, &index(&s), "nope").unwrap_err().code,
            "item-unknown"
        );
    }

    #[test]
    fn automations_close_the_tree_and_stay_in_their_folder() {
        let s = sample();
        let index = |s: &MemStorage| Index::from_collection(&load(s).unwrap());
        let kind = EntryKind::Automation;
        let path = create(&s, &index(&s), kind, None, "A first", "A1".into()).unwrap();
        assert_eq!(path, "automations/a-first.auto.yaml");
        let i = index(&s);
        // Après les requêtes, même celles sans `order` et plus loin dans l'alphabet.
        let last = i.ordered().pop().unwrap();
        assert_eq!((last.kind, last.name.as_str()), (kind, "A first"));

        let mut n = 0;
        let copy = duplicate(&s, &i, &path, "Copy", &mut || {
            n += 1;
            format!("N{n}")
        })
        .unwrap();
        let renamed = rename(&s, &index(&s), &copy, "Renamed").unwrap();
        assert_eq!(renamed, "automations/renamed.auto.yaml");
        let i = index(&s);
        assert_eq!(i.get(&renamed).unwrap().id, "N1");
        assert!(i.get(&copy).is_none());
        assert_eq!(
            move_to(&s, &i, &renamed, None, 0).unwrap_err().code,
            "item-move-invalid"
        );
        delete(&s, &i, &path).unwrap();
        assert!(index(&s).get(&path).is_none());
        assert!(
            create(
                &s,
                &i,
                kind,
                Some("collection/users/_folder.yaml"),
                "X",
                "X".into()
            )
            .is_err()
        );
    }

    #[test]
    fn soap_requests_are_nodes_like_http_requests() {
        let s = sample();
        let users = Some("collection/users/_folder.yaml");
        let p = create(&s, &index(&s), EntryKind::Soap, users, "Add", "S1".into()).unwrap();
        assert_eq!(p, "collection/users/add.soap.yaml");
        let text = String::from_utf8(s.read(&p).unwrap()).unwrap();
        assert!(file::is_formatted(&p, &text).unwrap());
        let i = index(&s);
        assert_eq!(i.get(&p).unwrap().kind, EntryKind::Soap);
        assert_eq!(i.get(&p).unwrap().parent.as_deref(), users);

        let r = rename(&s, &i, &p, "Sum").unwrap();
        assert_eq!(r, "collection/users/sum.soap.yaml");
        let d = duplicate(&s, &index(&s), &r, "Sum copy", &mut || "S2".into()).unwrap();
        assert_eq!(d, "collection/users/sum-copy.soap.yaml");
        let m = move_to(&s, &index(&s), &d, None, 0).unwrap();
        assert_eq!(m, "collection/sum-copy.soap.yaml");
        assert_eq!(index(&s).get(&m).unwrap().id, "S2");
        delete(&s, &index(&s), &m).unwrap();
        assert!(!s.exists(&m));
    }
}
