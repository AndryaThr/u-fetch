//! Paramètres en couches (plan 09) : fusion profonde, provenance de chaque
//! valeur, écriture d'une seule couche en forme canonique, rechargement à chaud.
//!
//! Une couche est un [`Node`] partiel. Les listes remplacent, les tables se
//! fusionnent clé par clé. Une valeur invalide est ignorée avec un
//! avertissement (`settings-invalid`) : elle ne bloque jamais les autres.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode};
use uf_model::settings::{AppSettings, COLLECTION_KEYS, builtin};
use uf_store::yaml::{self, Document};

/// Surveillance active d'un fichier : s'arrête quand elle est détruite.
pub use crate::watch::Watcher;

/// JSON Schema des paramètres, généré depuis `uf-model` (`cargo xtask gen`).
pub const SCHEMA: &str = include_str!("../../../schemas/settings.schema.json");

/// Niveaux, du plus faible au plus fort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Layer {
    Builtin,
    Install,
    User,
    Collection,
    Folder,
    Request,
    Cli,
}

impl Layer {
    pub fn as_str(self) -> &'static str {
        match self {
            Layer::Builtin => "builtin",
            Layer::Install => "install",
            Layer::User => "user",
            Layer::Collection => "collection",
            Layer::Folder => "folder",
            Layer::Request => "request",
            Layer::Cli => "cli",
        }
    }

    /// Couches portées par une collection : jamais l'apparence.
    fn is_collection_scoped(self) -> bool {
        matches!(self, Layer::Collection | Layer::Folder | Layer::Request)
    }
}

/// Valeur JSON libre échangée avec l'UI (`unknown` côté TypeScript).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(transparent)]
pub struct JsonValue(
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Unknown))] pub serde_json::Value,
);

/// Paramètres effectifs, prêts pour l'UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Effective {
    /// Tous les paramètres, en JSON (même forme que `settings.yaml`).
    pub value: JsonValue,
    /// Couche qui fournit chaque valeur, par chemin (`requestDefaults.timeoutMs`).
    pub origin: BTreeMap<String, Layer>,
    /// Valeurs ignorées : `settings-invalid`, `settings-scope-forbidden`, `settings-file-invalid`.
    pub warnings: Vec<CoreError>,
}

/// Résultat typé de [`resolve`].
#[derive(Debug, Clone)]
pub struct Resolved {
    pub settings: AppSettings,
    pub origin: BTreeMap<String, Layer>,
    pub warnings: Vec<CoreError>,
}

impl Resolved {
    pub fn effective(&self) -> Effective {
        Effective {
            value: JsonValue(to_json(&self.settings.to_node())),
            origin: self.origin.clone(),
            warnings: self.warnings.clone(),
        }
    }
}

/// Fusionne les couches (dans l'ordre donné, la dernière gagne) au-dessus des défauts.
pub fn resolve(layers: &[(Layer, Node)]) -> Resolved {
    let mut warnings = Vec::new();
    let defaults = builtin(env!("CARGO_PKG_VERSION")).to_node();
    let mut merged = Node::Map(Map::new());
    let mut origin = BTreeMap::new();
    merge(&mut merged, defaults, Layer::Builtin, "", &mut origin);
    for (layer, node) in layers {
        let node = sanitize(*layer, node.clone(), &mut warnings);
        merge(&mut merged, node, *layer, "", &mut origin);
    }
    let settings =
        AppSettings::from_node(merged, "").unwrap_or_else(|_| builtin(env!("CARGO_PKG_VERSION")));
    Resolved {
        settings,
        origin,
        warnings,
    }
}

/// `general.colorScheme` nommait un fichier par mode (`light`, `dark`) avant le plan 78 :
/// garde le schéma du premier qui n'est pas celui d'u-fetch. Fait à la lecture de chaque
/// couche, pour que le texte réécrit ou exporté soit déjà dans la forme actuelle.
fn one_scheme(settings: &mut Node) {
    let Node::Map(settings) = settings else {
        return;
    };
    let general = settings.0.iter_mut().find(|(key, _)| key == "general");
    let Some((_, Node::Map(general))) = general else {
        return;
    };
    let Some((_, scheme)) = general.0.iter_mut().find(|(key, _)| key == "colorScheme") else {
        return;
    };
    let Node::Map(modes) = scheme else { return };
    let mut names = ["dark", "light"]
        .into_iter()
        .filter_map(|mode| match modes.get(mode) {
            Some(Node::Scalar(id)) => Some(crate::theme::scheme_of(&id.text).to_owned()),
            _ => None,
        });
    let first = names.next();
    let chosen = first
        .clone()
        .into_iter()
        .chain(names)
        .find(|name| name != "u-fetch")
        .or(first);
    *scheme = Node::string(chosen.unwrap_or_else(|| "u-fetch".to_owned()));
}

/// Retire d'une couche ce qui n'y est pas permis ou pas valide.
fn sanitize(layer: Layer, node: Node, warnings: &mut Vec<CoreError>) -> Node {
    let mut map = match node {
        Node::Map(map) => map,
        other => {
            warnings.push(invalid_warning(layer, "", &other));
            return Node::Map(Map::new());
        }
    };
    if layer.is_collection_scoped() {
        map.0.retain(|(key, _)| {
            let allowed = COLLECTION_KEYS.contains(&key.as_str());
            if !allowed {
                warnings.push(
                    CoreError::new("settings-scope-forbidden")
                        .arg("path", key.as_str())
                        .arg("layer", layer.as_str()),
                );
            }
            allowed
        });
    }
    let mut node = Node::Map(map);
    // Chaque erreur désigne un champ : on le retire et on recommence.
    for _ in 0..256 {
        let Err(err) = AppSettings::from_node(node.clone(), "") else {
            break;
        };
        let Some(field) = field_of(&err) else { break };
        // Champ obligatoire manquant (raccourci sans `keys`) : on retire l'élément parent.
        let path = if err.code == "format-missing-field" {
            parent(&field).to_owned()
        } else {
            field
        };
        let value = get(&node, &path).cloned().unwrap_or(Node::string(""));
        warnings.push(invalid_warning(layer, &path, &value));
        if path.is_empty() || !remove(&mut node, &path) {
            return Node::Map(Map::new());
        }
    }
    node
}

fn invalid_warning(layer: Layer, path: &str, value: &Node) -> CoreError {
    let shown = match value {
        Node::Scalar(s) => s.text.clone(),
        other => other.kind().to_owned(),
    };
    CoreError::new("settings-invalid")
        .arg("path", path)
        .arg("layer", layer.as_str())
        .arg("value", shown)
}

fn field_of(err: &CoreError) -> Option<String> {
    match err.args.get("field") {
        Some(uf_model::ErrorArg::Text(f)) => Some(f.trim_start_matches('.').to_owned()),
        _ => None,
    }
}

/// `a.b[2].c` → `a.b[2]` ; `a` → ``.
fn parent(path: &str) -> &str {
    match path.rfind(['.', '[']) {
        Some(i) => &path[..i],
        None => "",
    }
}

/// Segments d'un chemin : clés et index (`shortcuts[1].keys`).
enum Segment<'a> {
    Key(&'a str),
    Index(usize),
}

fn segments(path: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    for part in path.split('.').filter(|p| !p.is_empty()) {
        let (key, rest) = part.split_once('[').unwrap_or((part, ""));
        if !key.is_empty() {
            out.push(Segment::Key(key));
        }
        for index in rest.split('[') {
            if let Ok(i) = index.trim_end_matches(']').parse() {
                out.push(Segment::Index(i));
            }
        }
    }
    out
}

fn get<'a>(node: &'a Node, path: &str) -> Option<&'a Node> {
    segments(path)
        .into_iter()
        .try_fold(node, |node, segment| match (segment, node) {
            (Segment::Key(k), Node::Map(m)) => m.get(k),
            (Segment::Index(i), Node::Seq(s)) => s.get(i),
            _ => None,
        })
}

/// Retire la valeur au chemin ; faux si le chemin n'existe pas.
fn remove(node: &mut Node, path: &str) -> bool {
    let mut segments = segments(path);
    let Some(last) = segments.pop() else {
        return false;
    };
    let mut current = node;
    for segment in segments {
        current = match (segment, current) {
            (Segment::Key(k), Node::Map(m)) => match m.0.iter_mut().find(|(key, _)| key == k) {
                Some((_, v)) => v,
                None => return false,
            },
            (Segment::Index(i), Node::Seq(s)) => match s.get_mut(i) {
                Some(v) => v,
                None => return false,
            },
            _ => return false,
        };
    }
    match (last, current) {
        (Segment::Key(k), Node::Map(m)) => m.take(k).is_some(),
        (Segment::Index(i), Node::Seq(s)) if i < s.len() => {
            s.remove(i);
            true
        }
        _ => false,
    }
}

fn join(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_owned()
    } else {
        format!("{prefix}.{key}")
    }
}

/// Fusion profonde de `top` dans `base`, en notant la couche de chaque feuille.
fn merge(
    base: &mut Node,
    top: Node,
    layer: Layer,
    prefix: &str,
    origin: &mut BTreeMap<String, Layer>,
) {
    match (base, top) {
        (Node::Map(base), Node::Map(top)) => {
            for (key, value) in top.0 {
                let path = join(prefix, &key);
                match base.0.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, existing)) if matches!(value, Node::Map(_)) => {
                        if !matches!(existing, Node::Map(_)) {
                            *existing = Node::Map(Map::new());
                            forget(origin, &path);
                        }
                        merge(existing, value, layer, &path, origin);
                    }
                    Some((_, existing)) => {
                        forget(origin, &path);
                        *existing = value;
                        origin.insert(path, layer);
                    }
                    None => {
                        let mut fresh = Node::Map(Map::new());
                        if matches!(value, Node::Map(_)) {
                            merge(&mut fresh, value, layer, &path, origin);
                        } else {
                            fresh = value;
                            origin.insert(path, layer);
                        }
                        base.push(key, fresh);
                    }
                }
            }
        }
        (base, top) => {
            forget(origin, prefix);
            *base = top;
            origin.insert(prefix.to_owned(), layer);
        }
    }
}

/// Oublie la provenance de `path` et de tout ce qui est en dessous.
fn forget(origin: &mut BTreeMap<String, Layer>, path: &str) {
    origin.retain(|k, _| {
        !(k == path || k.starts_with(&format!("{path}.")) || k.starts_with(&format!("{path}[")))
    });
}

/// Écrit `value` au chemin `path` (clés séparées par `.`), en créant les tables.
pub fn set_path(node: &mut Node, path: &str, value: Node) {
    if !matches!(node, Node::Map(_)) {
        *node = Node::Map(Map::new());
    }
    let mut current = node;
    let keys: Vec<&str> = path.split('.').collect();
    for (i, key) in keys.iter().enumerate() {
        let Node::Map(map) = current else {
            unreachable!("une table est créée à chaque niveau")
        };
        let last = i == keys.len() - 1;
        let position = match map.0.iter().position(|(k, _)| k == key) {
            Some(p) => p,
            None => {
                map.push(*key, Node::Map(Map::new()));
                map.0.len() - 1
            }
        };
        let slot = &mut map.0[position].1;
        if last {
            *slot = value;
            return;
        }
        if !matches!(slot, Node::Map(_)) {
            *slot = Node::Map(Map::new());
        }
        current = slot;
    }
}

/// Retire `path` et les tables devenues vides au-dessus.
pub fn reset_path(node: &mut Node, path: &str) {
    remove(node, path);
    let mut current = path;
    while !current.is_empty() {
        current = parent(current);
        if !current.is_empty() && matches!(get(node, current), Some(Node::Map(m)) if m.is_empty()) {
            remove(node, current);
        }
    }
}

/// Arbre → JSON. Les scalaires nus (`true`, `30000`) deviennent booléens ou
/// nombres, les chaînes restent des chaînes : passer d'abord par le type pour
/// que la forme soit celle du schéma.
pub fn to_json(node: &Node) -> serde_json::Value {
    use serde_json::Value;
    match node {
        Node::Scalar(s) if s.plain => match s.text.as_str() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            text => text
                .parse::<i64>()
                .map(Value::from)
                .or_else(|_| text.parse::<f64>().map(Value::from))
                .unwrap_or_else(|_| Value::String(text.to_owned())),
        },
        Node::Scalar(s) => Value::String(s.text.clone()),
        Node::Seq(items) => Value::Array(items.iter().map(to_json).collect()),
        Node::Map(map) => {
            Value::Object(map.0.iter().map(|(k, v)| (k.clone(), to_json(v))).collect())
        }
    }
}

/// JSON → arbre (valeur envoyée par l'UI).
pub fn from_json(value: &serde_json::Value) -> Node {
    use serde_json::Value;
    match value {
        Value::Null => Node::string(""),
        Value::Bool(b) => Node::plain(b.to_string()),
        Value::Number(n) => Node::plain(n.to_string()),
        Value::String(s) => Node::string(s.clone()),
        Value::Array(items) => Node::Seq(items.iter().map(from_json).collect()),
        Value::Object(map) => Node::Map(Map(map
            .iter()
            .map(|(k, v)| (k.clone(), from_json(v)))
            .collect())),
    }
}

/// Emplacements des fichiers de paramètres.
#[derive(Debug, Clone)]
pub struct SettingsFiles {
    /// Défauts de l'installation (proxy d'entreprise, CA…), lecture seule.
    pub install: Option<PathBuf>,
    pub user: PathBuf,
}

impl SettingsFiles {
    /// Windows : `<dossier de l'exécutable>\config\settings.default.yaml` et
    /// `%APPDATA%\u-fetch\settings.yaml` ; Linux : `/etc/u-fetch/settings.yaml` et
    /// `~/.config/u-fetch/settings.yaml` (copie portable : `data/settings.yaml`).
    pub fn system() -> Self {
        let install = if cfg!(windows) {
            std::env::current_exe().ok().and_then(|exe| {
                exe.parent()
                    .map(|dir| dir.join("config").join("settings.default.yaml"))
            })
        } else {
            Some(PathBuf::from("/etc/u-fetch/settings.yaml"))
        };
        let user = crate::paths::config_dir().join("settings.yaml");
        Self { install, user }
    }
}

/// Lit une couche ; fichier absent ou vide = couche vide, illisible = avertissement.
fn read_layer(path: &Path, warnings: &mut Vec<CoreError>) -> Document {
    let empty = Document {
        header: String::new(),
        root: Node::Map(Map::new()),
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return empty;
    };
    if text.trim().is_empty() {
        return Document {
            header: text,
            ..empty
        };
    }
    match yaml::parse(&text) {
        Ok(doc) => doc,
        Err(err) => {
            warnings.push(
                CoreError::new("settings-file-invalid")
                    .arg("path", path.display().to_string())
                    .arg("message", err.to_string()),
            );
            empty
        }
    }
}

fn io_error(path: &Path, e: std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", e.to_string())
}

/// Écriture atomique (fichier temporaire puis renommage).
fn write_atomic(path: &Path, text: &str) -> Result<(), CoreError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        uf_model::platform::process_id()
    ));
    std::fs::write(&tmp, text).map_err(|e| io_error(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_error(path, e)
    })
}

/// Paramètres de l'application : fichiers d'installation et utilisateur, puis
/// la collection ouverte (`ufetch.yaml > settings`) et la couche CLI.
#[derive(Debug)]
pub struct SettingsStore {
    files: SettingsFiles,
    collection: Mutex<Option<PathBuf>>,
    cli: Node,
}

impl SettingsStore {
    pub fn new(files: SettingsFiles) -> Self {
        Self {
            files,
            collection: Mutex::new(None),
            cli: Node::Map(Map::new()),
        }
    }

    /// Ajoute la couche CLI (options et profils, plan 34).
    pub fn with_cli(mut self, cli: Node) -> Self {
        self.cli = cli;
        self
    }

    pub fn user_file(&self) -> &Path {
        &self.files.user
    }

    /// Collection dont `ufetch.yaml > settings` forme la couche `collection`.
    pub fn set_collection(&self, root: Option<PathBuf>) {
        *self.collection.lock().expect("verrou") = root;
    }

    fn collection_manifest(&self) -> Option<PathBuf> {
        self.collection
            .lock()
            .expect("verrou")
            .as_ref()
            .map(|root| root.join("ufetch.yaml"))
    }

    fn layer_document(
        &self,
        layer: Layer,
        manifest: Option<&Path>,
        warnings: &mut Vec<CoreError>,
    ) -> Option<Document> {
        let mut document = match layer {
            Layer::Install => Some(read_layer(self.files.install.as_deref()?, warnings)),
            Layer::User => Some(read_layer(&self.files.user, warnings)),
            Layer::Collection => {
                let manifest = read_layer(manifest?, warnings);
                let settings = match &manifest.root {
                    Node::Map(m) => m.get("settings").cloned(),
                    _ => None,
                };
                Some(Document {
                    header: String::new(),
                    root: settings.unwrap_or(Node::Map(Map::new())),
                })
            }
            Layer::Cli => Some(Document {
                header: String::new(),
                root: self.cli.clone(),
            }),
            Layer::Builtin | Layer::Folder | Layer::Request => None,
        }?;
        one_scheme(&mut document.root);
        Some(document)
    }

    /// Couches installation, utilisateur, collection (`manifest`) et CLI.
    fn layers(&self, manifest: Option<&Path>, warnings: &mut Vec<CoreError>) -> Vec<(Layer, Node)> {
        [Layer::Install, Layer::User, Layer::Collection, Layer::Cli]
            .into_iter()
            .filter_map(|layer| {
                self.layer_document(layer, manifest, warnings)
                    .map(|doc| (layer, doc.root))
            })
            .collect()
    }

    /// Paramètres effectifs.
    pub fn resolve(&self) -> Resolved {
        self.resolve_with(self.collection_manifest().as_deref(), Vec::new())
    }

    /// Paramètres effectifs pour la collection de `root`, avec des couches dossier
    /// et requête au-dessus de la couche collection (la couche CLI reste au-dessus).
    pub fn resolve_for(&self, root: &Path, extra: Vec<(Layer, Node)>) -> Resolved {
        self.resolve_with(Some(&root.join("ufetch.yaml")), extra)
    }

    fn resolve_with(&self, manifest: Option<&Path>, extra: Vec<(Layer, Node)>) -> Resolved {
        let mut warnings = Vec::new();
        let mut layers = self.layers(manifest, &mut warnings);
        let cli = layers.pop_if(|(layer, _)| *layer == Layer::Cli);
        layers.extend(extra);
        layers.extend(cli);
        let mut resolved = resolve(&layers);
        warnings.append(&mut resolved.warnings);
        resolved.warnings = warnings;
        resolved
    }

    /// Écrit `value` au chemin `path` de la couche `scope`, puis renvoie l'effectif.
    pub fn set(&self, scope: Layer, path: &str, value: Node) -> Result<Resolved, CoreError> {
        crate::setting_lists::check(path, &value)?;
        self.update(scope, |node| {
            set_path(node, path, value);
            Ok(())
        })
    }

    /// Retire `path` de la couche `scope` (tout si `None`) : la valeur héritée revient.
    pub fn reset(&self, scope: Layer, path: Option<&str>) -> Result<Resolved, CoreError> {
        self.update(scope, |node| {
            match path {
                Some(path) => reset_path(node, path),
                None => *node = Node::Map(Map::new()),
            }
            Ok(())
        })
    }

    /// Remplace la couche utilisateur par un fichier importé, après validation.
    pub fn import(&self, text: &str) -> Result<Resolved, CoreError> {
        let mut doc = yaml::parse(text)?;
        one_scheme(&mut doc.root);
        AppSettings::from_node(doc.root.clone(), "")?;
        self.update(Layer::User, |node| {
            *node = doc.root;
            Ok(())
        })
    }

    /// Texte de la couche `scope`, en forme canonique.
    pub fn export(&self, scope: Layer) -> Result<String, CoreError> {
        let mut warnings = Vec::new();
        let manifest = self.collection_manifest();
        let doc = self
            .layer_document(scope, manifest.as_deref(), &mut warnings)
            .ok_or_else(|| readonly(scope))?;
        let canonical = AppSettings::from_node(doc.root, "")?.to_node();
        Ok(yaml::emit(&Document {
            header: doc.header,
            root: canonical,
        }))
    }

    /// Modifie une couche : refuse une valeur invalide ou interdite ; réécrit
    /// seulement le fichier de cette couche, en forme canonique.
    fn update(
        &self,
        scope: Layer,
        edit: impl FnOnce(&mut Node) -> Result<(), CoreError>,
    ) -> Result<Resolved, CoreError> {
        let mut warnings = Vec::new();
        let manifest = self.collection_manifest();
        let mut doc = self
            .layer_document(scope, manifest.as_deref(), &mut warnings)
            .filter(|_| matches!(scope, Layer::User | Layer::Collection))
            .ok_or_else(|| readonly(scope))?;
        edit(&mut doc.root)?;
        if scope.is_collection_scoped()
            && let Node::Map(map) = &doc.root
            && let Some((key, _)) = map
                .0
                .iter()
                .find(|(k, _)| !COLLECTION_KEYS.contains(&k.as_str()))
        {
            return Err(CoreError::new("settings-scope-forbidden")
                .arg("path", key.as_str())
                .arg("layer", scope.as_str()));
        }
        let mut check = Vec::new();
        sanitize(scope, doc.root.clone(), &mut check);
        if let Some(err) = check.into_iter().next() {
            return Err(err);
        }
        let canonical = AppSettings::from_node(doc.root, "")?.to_node();
        match scope {
            Layer::User => write_atomic(
                &self.files.user,
                &yaml::emit(&Document {
                    header: doc.header,
                    root: canonical,
                }),
            )?,
            Layer::Collection => {
                let path = self.collection_manifest().ok_or_else(|| readonly(scope))?;
                let text = std::fs::read_to_string(&path).map_err(|e| io_error(&path, e))?;
                let mut manifest = yaml::parse(&text)?;
                let empty = matches!(&canonical, Node::Map(m) if m.is_empty());
                if let Node::Map(map) = &mut manifest.root {
                    map.take("settings");
                    if !empty {
                        map.push("settings", canonical);
                    }
                }
                // Réécriture canonique du manifeste (ordre des clés du type).
                let manifest = uf_model::collection::Manifest::from_node(manifest.root, "")?;
                let text = yaml::emit(&Document {
                    header: String::new(),
                    root: manifest.to_node(),
                });
                write_atomic(&path, &text)?;
            }
            _ => return Err(readonly(scope)),
        }
        Ok(self.resolve())
    }
}

fn readonly(scope: Layer) -> CoreError {
    CoreError::new("settings-scope-readonly").arg("layer", scope.as_str())
}

/// Surveille un fichier (créé, modifié, remplacé atomiquement) et appelle
/// `on_change` après 50 ms sans nouvel événement. Garder la valeur renvoyée.
pub fn watch(path: &Path, on_change: impl Fn() + Send + 'static) -> notify::Result<Watcher> {
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let name = path.file_name().map(|n| n.to_os_string());
    crate::watch::watch(
        &dir,
        false,
        move |p| p.file_name().map(|n| n.to_os_string()) == name,
        move |_| on_change(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(text: &str) -> Node {
        yaml::parse(text).unwrap().root
    }

    #[test]
    fn merges_layers_and_tracks_origin_on_every_level() {
        // (couche, YAML, chemin attendu de cette couche)
        let cases = [
            (
                Layer::Install,
                "requestDefaults:\n  proxy: http://proxy:3128\n  timeoutMs: 1\n",
            ),
            (
                Layer::User,
                "general:\n  language: fr\nrequestDefaults:\n  timeoutMs: 2\n  maxRedirects: 3\n",
            ),
            (
                Layer::Collection,
                "requestDefaults:\n  timeoutMs: 3\n  verifyTls: false\n",
            ),
            (
                Layer::Folder,
                "requestDefaults:\n  timeoutMs: 4\n  decompress: false\n",
            ),
            (
                Layer::Request,
                "requestDefaults:\n  timeoutMs: 5\n  cookieJar: false\n",
            ),
            (Layer::Cli, "requestDefaults:\n  timeoutMs: 6\n"),
        ];
        let layers: Vec<_> = cases.iter().map(|(l, t)| (*l, layer(t))).collect();
        let r = resolve(&layers);
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let o = |p: &str| r.origin[p];
        assert_eq!(o("requestDefaults.proxy"), Layer::Install);
        assert_eq!(o("general.language"), Layer::User);
        assert_eq!(o("requestDefaults.maxRedirects"), Layer::User);
        assert_eq!(o("requestDefaults.verifyTls"), Layer::Collection);
        assert_eq!(o("requestDefaults.decompress"), Layer::Folder);
        assert_eq!(o("requestDefaults.cookieJar"), Layer::Request);
        assert_eq!(o("requestDefaults.timeoutMs"), Layer::Cli);
        assert_eq!(o("requestDefaults.followRedirects"), Layer::Builtin);
        let rd = r.settings.request_defaults.clone().unwrap();
        assert_eq!(rd.timeout_ms, Some(6));
        assert_eq!(rd.proxy.as_deref(), Some("http://proxy:3128"));
        let json = r.effective().value.0;
        assert_eq!(json["requestDefaults"]["timeoutMs"], 6);
        assert_eq!(
            json["requestDefaults"]["userAgent"],
            format!("u-fetch/{}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(json["fonts"]["ui"]["lineHeight"], 1.4);
    }

    #[test]
    fn lists_replace_instead_of_merging() {
        let r = resolve(&[
            (
                Layer::User,
                layer(
                    "shortcuts:\n  - action: tab.new\n    keys: Ctrl+N\n  - action: tab.close\n    keys: Ctrl+Q\n",
                ),
            ),
            (
                Layer::Cli,
                layer("shortcuts:\n  - action: palette.open\n    keys: Ctrl+P\n"),
            ),
        ]);
        assert_eq!(r.settings.shortcuts.len(), 1);
        assert_eq!(r.origin["shortcuts"], Layer::Cli);
        assert!(!r.origin.keys().any(|k| k.starts_with("shortcuts[")));
    }

    #[test]
    fn ignores_invalid_values_and_keeps_the_others() {
        let r = resolve(&[(
            Layer::User,
            layer(
                "general:\n  language: klingon\n  density: compact\nrequestDefaults:\n  timeoutMs: soon\n  maxRedirects: 4\nshortcuts:\n  - action: tab.new\n",
            ),
        )]);
        let paths: Vec<_> = r
            .warnings
            .iter()
            .map(|w| match &w.args["path"] {
                uf_model::ErrorArg::Text(path) => (w.code.as_str(), path.clone()),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            paths,
            [
                ("settings-invalid", "general.language".to_owned()),
                ("settings-invalid", "requestDefaults.timeoutMs".to_owned()),
                ("settings-invalid", "shortcuts[0]".to_owned()),
            ]
        );
        let s = r.settings;
        assert_eq!(
            s.general.as_ref().unwrap().density,
            Some(uf_model::settings::Density::Compact)
        );
        assert_eq!(s.request_defaults.as_ref().unwrap().max_redirects, Some(4));
        assert_eq!(s.request_defaults.unwrap().timeout_ms, Some(30_000));
        assert_eq!(r.origin["general.language"], Layer::Builtin);
    }

    #[test]
    fn collection_layer_refuses_appearance() {
        let r = resolve(&[(
            Layer::Collection,
            layer("general:\n  density: compact\nrequestDefaults:\n  timeoutMs: 5\n"),
        )]);
        assert_eq!(r.warnings[0].code, "settings-scope-forbidden");
        assert_eq!(r.origin["general.density"], Layer::Builtin);
        assert_eq!(r.origin["requestDefaults.timeoutMs"], Layer::Collection);
    }

    #[test]
    fn set_and_reset_paths() {
        let mut node = Node::Map(Map::new());
        set_path(&mut node, "requestDefaults.timeoutMs", Node::plain("5"));
        set_path(&mut node, "general.language", Node::string("es"));
        reset_path(&mut node, "requestDefaults.timeoutMs");
        assert_eq!(
            to_json(&node),
            serde_json::json!({ "general": { "language": "es" } })
        );
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("uf-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_only_the_layer_file_in_canonical_form() {
        let dir = temp("write");
        let install = dir.join("install.yaml");
        std::fs::write(&install, "requestDefaults:\n  timeoutMs: 1\n").unwrap();
        let collection = dir.join("api");
        std::fs::create_dir_all(&collection).unwrap();
        let manifest =
            "format: 1\nid: C\nname: API\nsettings:\n  requestDefaults:\n    timeoutMs: 3\n";
        std::fs::write(collection.join("ufetch.yaml"), manifest).unwrap();
        let store = SettingsStore::new(SettingsFiles {
            install: Some(install.clone()),
            user: dir.join("user/settings.yaml"),
        });
        store.set_collection(Some(collection.clone()));

        let r = store
            .set(
                Layer::User,
                "requestDefaults.maxRedirects",
                Node::plain("2"),
            )
            .unwrap();
        store
            .set(Layer::User, "general.language", Node::string("fr"))
            .unwrap();
        assert_eq!(r.origin["requestDefaults.maxRedirects"], Layer::User);
        assert_eq!(
            std::fs::read_to_string(dir.join("user/settings.yaml")).unwrap(),
            "general:\n  language: fr\nrequestDefaults:\n  maxRedirects: 2\n"
        );
        assert_eq!(
            std::fs::read_to_string(&install).unwrap(),
            "requestDefaults:\n  timeoutMs: 1\n"
        );
        assert_eq!(
            std::fs::read_to_string(collection.join("ufetch.yaml")).unwrap(),
            manifest
        );

        let r = store
            .reset(Layer::Collection, Some("requestDefaults.timeoutMs"))
            .unwrap();
        assert_eq!(r.origin["requestDefaults.timeoutMs"], Layer::Install);
        assert_eq!(
            std::fs::read_to_string(collection.join("ufetch.yaml")).unwrap(),
            "format: 1\nid: C\nname: API\n"
        );

        let err = store
            .set(Layer::User, "requestDefaults.timeoutMs", Node::string("x"))
            .unwrap_err();
        assert_eq!(err.code, "settings-invalid");
        let err = store
            .set(
                Layer::Collection,
                "general.density",
                Node::string("compact"),
            )
            .unwrap_err();
        assert_eq!(err.code, "settings-scope-forbidden");
        assert_eq!(
            store
                .set(Layer::Install, "x", Node::plain("1"))
                .unwrap_err()
                .code,
            "settings-scope-readonly"
        );

        assert!(store.export(Layer::User).unwrap().starts_with("general:\n"));
        store.import("security:\n  maskSecrets: false\n").unwrap();
        assert_eq!(
            store.export(Layer::User).unwrap(),
            "security:\n  maskSecrets: false\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn watches_the_user_file() {
        let dir = temp("watch");
        let file = dir.join("settings.yaml");
        let (tx, rx) = std::sync::mpsc::channel();
        let _watcher = watch(&file, move || {
            let _ = tx.send(());
        })
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        write_atomic(&file, "general:\n  language: es\n").unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_two_schemes_of_older_files_become_one() {
        for (scheme, wanted) in [
            (
                "\n    light: catppuccin-latte\n    dark: u-fetch-dark",
                "catppuccin",
            ),
            ("\n    light: github-light\n    dark: nord", "nord"),
            ("\n    light: u-fetch-light", "u-fetch"),
            ("\n    dark: mon-theme", "mon-theme"),
            (" solarized", "solarized"),
        ] {
            let text = format!("general:\n  colorScheme:{scheme}\n");
            let mut root = layer(&text);
            one_scheme(&mut root);
            let resolved = resolve(&[(Layer::User, root)]);
            assert!(resolved.warnings.is_empty(), "{:?}", resolved.warnings);
            let general = resolved.settings.general.unwrap();
            assert_eq!(general.color_scheme.as_deref(), Some(wanted), "{text}");
        }
    }

    /// Un fichier d'avant le plan 78 reste modifiable : la forme convertie est écrite.
    #[test]
    fn an_older_file_can_be_changed_reset_exported_and_imported() {
        const OLD: &str =
            "general:\n  colorScheme:\n    light: github-light\n    dark: nord\n  language: fr\n";
        let dir = temp("older");
        let user = dir.join("settings.yaml");
        let store = SettingsStore::new(SettingsFiles {
            install: None,
            user: user.clone(),
        });
        let old = || std::fs::write(&user, OLD).unwrap();
        let written = || std::fs::read_to_string(&user).unwrap();
        let scheme = |r: &Resolved| r.settings.general.clone().unwrap().color_scheme;

        old();
        assert!(store.resolve().warnings.is_empty());
        for (path, value) in [
            ("general.mode", Node::string("dark")),
            ("requestDefaults.timeoutMs", Node::plain("5")),
        ] {
            old();
            let r = store.set(Layer::User, path, value).unwrap();
            assert_eq!(scheme(&r).as_deref(), Some("nord"), "{path}");
            assert!(written().contains("colorScheme: nord\n"), "{}", written());
        }

        old();
        let r = store.reset(Layer::User, Some("general.language")).unwrap();
        assert_eq!(scheme(&r).as_deref(), Some("nord"));
        old();
        store.reset(Layer::User, None).unwrap();
        assert!(!written().contains("nord"));

        old();
        let exported = store.export(Layer::User).unwrap();
        assert!(exported.contains("colorScheme: nord\n"), "{exported}");
        store.reset(Layer::User, None).unwrap();
        let r = store.import(OLD).unwrap();
        assert_eq!(scheme(&r).as_deref(), Some("nord"));
        assert_eq!(written(), exported);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
