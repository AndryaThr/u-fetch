//! Plugins WebAssembly installés (plan 64) : installation, activation, et leur
//! branchement sur l'auth, l'import, l'export, la génération de code et les
//! gabarits.
//!
//! Un plugin sert s'il est activé partout (`<config>/plugins/<id>/installed.json`)
//! ou cité par la collection (`ufetch.yaml > plugins`). Il est compilé au premier
//! appel, jamais pour être listé.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use uf_convert::codegen::{self, CodegenBody, CodegenOptions, CodegenRequest};
use uf_convert::ir::{Import, Input};
use uf_convert::plain::{self, PlainRequest};
use uf_convert::{Export, Format};
use uf_exec::auth::AuthContext;
use uf_exec::{Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_model::CoreError;
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_plugin::{
    HttpRequest, HttpResponse, Installed, Limits, Network, Package, Permission, Plugin, PluginKind,
    Store,
};
use uf_store::collection::read_file;
use uf_store::file::Item;
use uf_store::storage::Storage;

use crate::tree::Tree;

const MANIFEST: &str = "ufetch.yaml";
/// Préfixe d'un format d'export ou d'un générateur fourni par un plugin.
pub const PREFIX: &str = "plugin:";
/// Durée d'une requête faite par un plugin, sous celle d'un appel.
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// Plugin installé, tel que l'affiche l'UI.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    /// `auth`, `importer`, `exporter`, `codegen` ou `template-fn`.
    pub kind: String,
    pub permissions: Vec<String>,
    /// Actif dans toutes les collections.
    pub enabled: bool,
    /// Cité par la collection demandée.
    pub in_collection: bool,
    /// Fonction de gabarit (nom, description) ou générateur (id, libellé).
    pub provides: Option<Provided>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Provided {
    pub name: String,
    pub description: String,
}

/// Paquet lu mais pas installé : ce que l'utilisateur doit accorder.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PluginOffer {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    pub permissions: Vec<String>,
    /// Version déjà installée, que celle-ci remplacerait.
    pub replaces: Option<String>,
}

/// Choix offert par un plugin : format d'export ou générateur de code.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PluginChoice {
    /// `plugin:<id>`.
    pub code: String,
    pub label: String,
}

fn info(installed: &Installed, collection: &[String]) -> PluginInfo {
    let manifest = &installed.manifest;
    PluginInfo {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        kind: manifest.kind.as_str().to_owned(),
        permissions: manifest
            .permissions
            .iter()
            .map(ToString::to_string)
            .collect(),
        enabled: installed.enabled,
        in_collection: collection.contains(&manifest.id),
        provides: installed
            .provides
            .clone()
            .map(|(name, description)| Provided { name, description }),
    }
}

#[derive(Debug)]
struct Entry {
    installed: Installed,
    plugin: OnceLock<Result<Plugin, CoreError>>,
}

/// Instantané du dossier des plugins ; [`reload`] le refait.
#[derive(Debug)]
pub struct Plugins {
    store: Store,
    host: OnceLock<Result<uf_plugin::Host, CoreError>>,
    entries: Vec<Entry>,
}

impl Plugins {
    pub fn open(dir: impl Into<PathBuf>) -> Self {
        let store = Store::new(dir);
        let entries = store
            .list()
            .into_iter()
            .map(|installed| Entry {
                installed,
                plugin: OnceLock::new(),
            })
            .collect();
        Self {
            store,
            host: OnceLock::new(),
            entries,
        }
    }

    fn host(&self) -> Result<&uf_plugin::Host, CoreError> {
        self.host
            .get_or_init(|| {
                uf_plugin::Host::new(Limits::default(), Arc::new(EngineNetwork::default()))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn compiled<'a>(&'a self, entry: &'a Entry) -> Result<&'a Plugin, CoreError> {
        entry
            .plugin
            .get_or_init(|| {
                let installed = &entry.installed;
                self.host()?.load(
                    &installed.manifest,
                    &installed.wasm()?,
                    &installed.granted,
                    installed.data(),
                )
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn active<'a>(
        &'a self,
        kind: PluginKind,
        collection: &'a [String],
    ) -> impl Iterator<Item = &'a Entry> {
        self.entries.iter().filter(move |entry| {
            let manifest = &entry.installed.manifest;
            manifest.kind == kind && (entry.installed.enabled || collection.contains(&manifest.id))
        })
    }

    fn require<'a>(
        &'a self,
        kind: PluginKind,
        id: &str,
        collection: &'a [String],
    ) -> Result<&'a Plugin, CoreError> {
        if let Some(entry) = self
            .active(kind, collection)
            .find(|entry| entry.installed.manifest.id == id)
        {
            return self.compiled(entry);
        }
        let known = self.entries.iter().any(|entry| {
            entry.installed.manifest.id == id && entry.installed.manifest.kind == kind
        });
        let code = if known {
            "plugin-disabled"
        } else {
            "plugin-not-found"
        };
        Err(CoreError::new(code).arg("plugin", id))
    }

    pub fn list(&self, collection: &[String]) -> Vec<PluginInfo> {
        self.entries
            .iter()
            .map(|entry| info(&entry.installed, collection))
            .collect()
    }

    /// Plugins actifs qui exportent ou génèrent du code.
    fn choices(&self, kind: PluginKind, collection: &[String]) -> Vec<PluginChoice> {
        self.active(kind, collection)
            .map(|entry| {
                let manifest = &entry.installed.manifest;
                PluginChoice {
                    code: format!("{PREFIX}{}", manifest.id),
                    label: match &entry.installed.provides {
                        Some((_, label)) if !label.trim().is_empty() => label.clone(),
                        _ => manifest.name.clone(),
                    },
                }
            })
            .collect()
    }

    pub fn exporters(&self, collection: &[String]) -> Vec<PluginChoice> {
        self.choices(PluginKind::Exporter, collection)
    }

    pub fn generators(&self, collection: &[String]) -> Vec<PluginChoice> {
        self.choices(PluginKind::Codegen, collection)
    }

    /// Lit un paquet : dossier, `plugin.yaml` ou archive ZIP.
    pub fn inspect(&self, source: &Path) -> Result<PluginOffer, CoreError> {
        let manifest = Package::read(source)?.manifest;
        let replaces = self.store.get(&manifest.id).ok();
        Ok(PluginOffer {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            kind: manifest.kind.as_str().to_owned(),
            permissions: manifest
                .permissions
                .iter()
                .map(ToString::to_string)
                .collect(),
            replaces: replaces.map(|installed| installed.manifest.version),
        })
    }

    /// Installe avec les permissions accordées ; refusé s'il en manque une, ou si
    /// le composant n'est pas du type annoncé.
    pub fn install(&self, source: &Path, granted: &[String]) -> Result<PluginInfo, CoreError> {
        let package = Package::read(source)?;
        let granted = granted
            .iter()
            .map(|text| Permission::parse(text))
            .collect::<Result<Vec<_>, _>>()?;
        let manifest = &package.manifest;
        let host = self.host()?;
        let data = self.store.data(&manifest.id);
        let plugin = host.load(manifest, &package.wasm, &granted, data)?;
        let provides = host.probe(&plugin, manifest.kind)?;
        if manifest.kind == PluginKind::TemplateFn {
            let name = provides.as_ref().map_or("", |(name, _)| name.as_str());
            self.check_function(&manifest.id, name)?;
        }
        let installed = self.store.install(&package, &granted, provides)?;
        Ok(info(&installed, &[]))
    }

    /// Un nom de fonction s'écrit dans un gabarit et n'appartient qu'à un plugin.
    fn check_function(&self, id: &str, name: &str) -> Result<(), CoreError> {
        let invalid = |message: String| {
            Err(CoreError::new("plugin-manifest-invalid").arg("message", message))
        };
        let clean = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.');
        if name.is_empty() || !name.chars().all(clean) {
            return invalid(format!("invalid function name: {name:?}"));
        }
        let taken = self.store.list().into_iter().find(|other| {
            other.manifest.id != id
                && other.manifest.kind == PluginKind::TemplateFn
                && other.provides.as_ref().is_some_and(|(n, _)| n == name)
        });
        match taken {
            Some(other) => invalid(format!(
                "the function {name} already belongs to {}",
                other.manifest.id
            )),
            None => Ok(()),
        }
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), CoreError> {
        self.store.set_enabled(id, enabled)
    }

    pub fn uninstall(&self, id: &str) -> Result<(), CoreError> {
        self.store.uninstall(id)
    }

    /// Applique l'authentification du plugin `id` à une requête prête à partir.
    pub fn auth(
        &self,
        id: &str,
        config: &Map,
        collection: &[String],
        request: &mut ResolvedRequest,
        context: &AuthContext,
    ) -> Result<(), CoreError> {
        let plugin = self.require(PluginKind::Auth, id, collection)?;
        let input = uf_plugin::AuthRequest {
            method: request.method.clone(),
            url: request.url.clone(),
            headers: request
                .headers
                .iter()
                .map(|header| uf_plugin::Header {
                    name: header.name.clone(),
                    value: header.value.clone(),
                })
                .collect(),
            body: match &request.body {
                RequestBody::Bytes(bytes) => Some(bytes.clone()),
                _ => None,
            },
        };
        let context = uf_plugin::AuthContext {
            item_id: context.item_id.clone(),
            path: context.path.clone(),
            config: crate::settings::to_json(&Node::Map(config.clone())).to_string(),
        };
        let out = self.host()?.auth(plugin, input, context)?;
        request.method = out.method;
        request.url = out.url;
        request.headers = out
            .headers
            .into_iter()
            .map(|header| Header::new(header.name, header.value))
            .collect();
        Ok(())
    }

    /// Import par le plugin actif le plus sûr de lui ; `None` si aucun ne
    /// reconnaît l'entrée. Un plugin qui échoue à reconnaître ne gêne pas les autres.
    pub fn import(&self, input: &Input) -> Result<Option<Import>, CoreError> {
        let entry = uf_plugin::ImportInput {
            name: input.name.clone(),
            text: input.text(),
            files: input
                .files
                .iter()
                .map(|(name, bytes)| (name.clone(), String::from_utf8_lossy(bytes).into_owned()))
                .collect(),
        };
        let mut best: Option<(u32, &Entry, &Plugin)> = None;
        let mut failure = None;
        for candidate in self.active(PluginKind::Importer, &[]) {
            let found = self
                .compiled(candidate)
                .and_then(|plugin| Ok((self.host()?.detect(plugin, entry.clone())?, plugin)));
            match found {
                Ok((score, plugin)) => {
                    if score > best.as_ref().map_or(0, |(score, ..)| *score) {
                        best = Some((score, candidate, plugin));
                    }
                }
                Err(error) => failure = Some(error),
            }
        }
        let Some((_, found, plugin)) = best else {
            return failure.map_or(Ok(None), Err);
        };
        let result = self.host()?.import(plugin, entry)?;
        let name = if result.name.trim().is_empty() {
            input.name.clone()
        } else {
            result.name
        };
        let requests = result
            .requests
            .into_iter()
            .map(|request| PlainRequest {
                folder: request.folder,
                name: request.name,
                method: request.method,
                url: request.url,
                headers: request
                    .headers
                    .into_iter()
                    .map(|header| (header.name, header.value))
                    .collect(),
                body: request.body,
            })
            .collect();
        Ok(Some(plain::read(
            &found.installed.manifest.name,
            name,
            requests,
            result.warnings,
            &mut crate::collections::new_id,
        )))
    }

    pub fn export(
        &self,
        id: &str,
        import: &Import,
        collection: &[String],
    ) -> Result<Export, CoreError> {
        let plugin = self.require(PluginKind::Exporter, id, collection)?;
        let (requests, mut report) = plain::write(import);
        let requests = requests
            .into_iter()
            .map(|request| uf_plugin::ImportedRequest {
                folder: request.folder,
                name: request.name,
                method: request.method,
                url: request.url,
                headers: request
                    .headers
                    .into_iter()
                    .map(|(name, value)| uf_plugin::Header { name, value })
                    .collect(),
                body: request.body,
            })
            .collect();
        let result = self.host()?.export(plugin, import.name.clone(), requests)?;
        for message in result.warnings {
            report.approximations.push(plain::warning(id, message));
        }
        let mut files = vec![(result.filename, result.text)];
        files.extend(result.files);
        // Ces noms viennent du plugin : un nom de fichier, jamais un chemin.
        for (name, _) in &files {
            if !is_file_name(name) {
                return Err(CoreError::new("plugin-failed")
                    .arg("plugin", id)
                    .arg("message", format!("invalid file name: {name:?}")));
            }
        }
        Ok(Export { files, report })
    }

    /// Code généré ; les secrets sont masqués avant l'appel et dans la sortie.
    pub fn generate(
        &self,
        id: &str,
        request: &CodegenRequest,
        options: &CodegenOptions,
        collection: &[String],
    ) -> Result<String, CoreError> {
        let plugin = self.require(PluginKind::Codegen, id, collection)?;
        let host = self.host()?;
        codegen::masked(request, options, |request| {
            let (kind, body) = match &request.body {
                CodegenBody::None => ("none", None),
                CodegenBody::Text(text) => ("text", Some(text.clone())),
                CodegenBody::File(path) => ("file", Some(path.clone())),
                CodegenBody::Form(parts) => {
                    let parts: Vec<_> = parts
                        .iter()
                        .map(|part| {
                            serde_json::json!({
                                "name": part.name,
                                "value": part.value,
                                "file": part.file,
                                "contentType": part.content_type,
                            })
                        })
                        .collect();
                    ("form", Some(serde_json::Value::Array(parts).to_string()))
                }
            };
            let mut secret_names: Vec<String> = options
                .secrets
                .iter()
                .map(|(name, _)| name.clone())
                .collect();
            secret_names.dedup();
            host.generate(
                plugin,
                uf_plugin::CodegenRequest {
                    method: request.method.clone(),
                    url: request.url.clone(),
                    headers: request
                        .headers
                        .iter()
                        .map(|header| uf_plugin::Header {
                            name: header.name.clone(),
                            value: header.value.clone(),
                        })
                        .collect(),
                    body_kind: kind.to_owned(),
                    body,
                },
                uf_plugin::CodegenOptions {
                    indent: u32::try_from(options.indent).unwrap_or(u32::MAX),
                    keep_variables: options.keep_variables,
                    secret_names,
                },
            )
        })
    }

    /// Fonctions de gabarit actives, pour un résolveur ; `None` s'il n'y en a pas.
    pub fn functions(
        self: &Arc<Self>,
        collection: &[String],
    ) -> Option<Arc<dyn uf_vars::TemplateFunctions>> {
        self.active(PluginKind::TemplateFn, collection).next()?;
        Some(Arc::new(Functions {
            plugins: self.clone(),
            collection: collection.to_vec(),
        }))
    }
}

fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(|c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c))
}

#[derive(Debug)]
struct Functions {
    plugins: Arc<Plugins>,
    collection: Vec<String>,
}

impl uf_vars::TemplateFunctions for Functions {
    fn evaluate(&self, name: &str, args: &[String]) -> Option<Result<String, CoreError>> {
        let entry = self
            .plugins
            .active(PluginKind::TemplateFn, &self.collection)
            .find(|entry| {
                let provides = entry.installed.provides.as_ref();
                provides.is_some_and(|(provided, _)| provided == name)
            })?;
        Some(
            self.plugins
                .compiled(entry)
                .and_then(|plugin| self.plugins.host()?.evaluate(plugin, args.to_vec())),
        )
    }
}

/// Requêtes des plugins : le moteur HTTP d'u-fetch, démarré au premier besoin.
#[derive(Default)]
struct EngineNetwork(OnceLock<HttpEngine>);

impl Network for EngineNetwork {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, String> {
        let text = |error: CoreError| format!("{} {:?}", error.code, error.args);
        let mut settings = RequestDefaults::from_node(Node::Map(Map::new()), "").map_err(text)?;
        // Suivre une redirection sortirait des hôtes accordés.
        settings.follow_redirects = Some(false);
        settings.cookie_jar = Some(false);
        settings.timeout_ms = Some(HTTP_TIMEOUT.as_millis() as u64);
        let request = ResolvedRequest {
            method: request.method,
            url: request.url,
            headers: request
                .headers
                .into_iter()
                .map(|header| Header::new(header.name, header.value))
                .collect(),
            body: request.body.map_or(RequestBody::None, RequestBody::Bytes),
            settings,
            ca_files: Vec::new(),
            digest: None,
            client_cert: None,
            proxy: None,
            graphql: None,
            decode: None,
            inspect: None,
            llm: None,
            reception: uf_exec::Reception::default(),
        };
        let engine = self.0.get_or_init(HttpEngine::start);
        let exchange = crate::send::wait(engine, request).map_err(text)?;
        Ok(HttpResponse {
            status: exchange.meta.status,
            headers: exchange
                .meta
                .headers
                .into_iter()
                .map(|header| uf_plugin::Header {
                    name: header.name,
                    value: header.value,
                })
                .collect(),
            body: exchange.body,
        })
    }
}

// ---------------------------------------------------------------- registre

static DIR: OnceLock<PathBuf> = OnceLock::new();
static CURRENT: RwLock<Option<Arc<Plugins>>> = RwLock::new(None);

/// Dossier des plugins de ce processus, à la place de `<config>/plugins` (tests).
/// Sans effet après le premier appel.
pub fn use_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// Plugins de l'utilisateur, lus au premier appel.
pub fn current() -> Arc<Plugins> {
    if let Some(plugins) = CURRENT.read().expect("verrou").as_ref() {
        return plugins.clone();
    }
    reload()
}

/// Relit le dossier : après une installation, un retrait ou une (dés)activation.
pub fn reload() -> Arc<Plugins> {
    let dir = DIR.get_or_init(|| crate::paths::config_dir().join("plugins"));
    let plugins = Arc::new(Plugins::open(dir));
    *CURRENT.write().expect("verrou") = Some(plugins.clone());
    plugins
}

/// `ufetch.yaml > plugins` ; vide s'il est illisible.
pub fn of_collection(storage: &dyn Storage) -> Vec<String> {
    match read_file(storage, MANIFEST).map(|file| file.item) {
        Ok(Item::Manifest(manifest)) => manifest.plugins,
        _ => Vec::new(),
    }
}

/// Active ou non le plugin `id` pour cette collection (`ufetch.yaml > plugins`).
pub fn set_in_collection(tree: &Tree, id: &str, active: bool) -> Result<(), CoreError> {
    let Item::Manifest(mut manifest) = read_file(tree.storage(), MANIFEST)?.item else {
        return Err(CoreError::new("item-unknown").arg("path", MANIFEST));
    };
    let listed = manifest.plugins.iter().any(|known| known == id);
    match (active, listed) {
        (true, false) => {
            if !current().list(&[]).iter().any(|plugin| plugin.id == id) {
                return Err(CoreError::new("plugin-not-found").arg("plugin", id));
            }
            manifest.plugins.push(id.to_owned());
        }
        (false, true) => manifest.plugins.retain(|known| known != id),
        _ => return Ok(()),
    }
    tree.save_item(MANIFEST, Item::Manifest(manifest))
}

/// Génère du code avec un générateur interne ou `plugin:<id>`.
pub fn generate(
    generator: &str,
    request: &CodegenRequest,
    options: &CodegenOptions,
    collection: &[String],
) -> Result<String, CoreError> {
    match generator.strip_prefix(PREFIX) {
        Some(id) => current().generate(id, request, options, collection),
        None => codegen::generate(generator, request, options),
    }
}

/// Format d'export : interne, ou plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Format(Format),
    Plugin(String),
}

impl Target {
    pub fn code(&self) -> String {
        match self {
            Self::Format(format) => format.code().to_owned(),
            Self::Plugin(id) => format!("{PREFIX}{id}"),
        }
    }
}

impl From<Format> for Target {
    fn from(format: Format) -> Self {
        Self::Format(format)
    }
}
