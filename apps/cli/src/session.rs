//! Collection visée par une commande, et de quoi y envoyer des requêtes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use uf_core::CoreError;
use uf_core::collections::{Collections, expand_home};
use uf_core::db::CollectionRow;
use uf_core::exec::HttpEngine;
use uf_core::realtime::Realtime;
use uf_core::runner::{Overrides, Pipeline};
use uf_core::script::ScriptPool;
use uf_core::secrets::{KeyringStore, SecretStore};
use uf_core::settings::{SettingsFiles, SettingsStore, set_path};
use uf_core::tree::Tree;
use uf_model::node::{Map, Node};

use crate::args::ContextArgs;
use crate::profile::closest;

/// Base de l'utilisateur ; illisible, elle ne doit pas empêcher un envoi.
pub fn collections() -> Result<Collections, CoreError> {
    Collections::open_global().or_else(|_| Collections::in_memory())
}

/// Dossier d'une collection et chemin visé à l'intérieur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub root: PathBuf,
    /// Chemin relatif, avec `/` ; `None` : la collection entière.
    pub inside: Option<String>,
}

/// Collection qui contient `path`, en remontant les dossiers.
pub fn containing(path: &Path) -> Option<Place> {
    let path = std::path::absolute(path).ok()?;
    let root = path
        .ancestors()
        .find(|dir| dir.join("ufetch.yaml").is_file())?;
    let inside = path
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Some(Place {
        root: root.to_path_buf(),
        inside: Some(inside).filter(|inside| !inside.is_empty() && inside != "ufetch.yaml"),
    })
}

fn by_name(name: &str, rows: &[CollectionRow]) -> Result<Option<CollectionRow>, CoreError> {
    let same = |row: &&CollectionRow| row.id == name || row.name.eq_ignore_ascii_case(name);
    let mut found = rows.iter().filter(same);
    match (found.next(), found.next()) {
        (Some(_), Some(_)) => Err(CoreError::new("cli-collection-ambiguous").arg("name", name)),
        (row, _) => Ok(row.cloned()),
    }
}

/// `target` : un chemin (collection, dossier, fichier), ou le nom d'une
/// collection connue, suivi au besoin d'un chemin (`Mon API/collection/users`).
pub fn locate(target: &str, collections: &Collections) -> Result<Place, CoreError> {
    let path = expand_home(target);
    if path.exists() {
        return containing(&path)
            .ok_or_else(|| CoreError::new("cli-not-a-collection").arg("path", target));
    }
    let rows = collections.rows()?;
    let mut parts = target.splitn(2, '/');
    let name = parts.next().unwrap_or_default();
    let rest = parts.next().filter(|rest| !rest.is_empty());
    let row = match by_name(target, &rows)? {
        Some(row) => Some((row, None)),
        None => by_name(name, &rows)?.map(|row| (row, rest.map(str::to_owned))),
    };
    if let Some((row, inside)) = row {
        return Ok(Place {
            root: PathBuf::from(row.path),
            inside,
        });
    }
    let near = closest(target, rows.iter().map(|row| row.name.as_str()));
    Err(CoreError::new("cli-target-unknown")
        .arg("target", target)
        .arg("suggestion", near.unwrap_or("none")))
}

/// Collection visée par `target`, sans chemin à l'intérieur.
pub fn root(target: &str, collections: &Collections) -> Result<PathBuf, CoreError> {
    locate(target, collections).map(|place| place.root)
}

pub fn collection_id(root: &Path) -> Result<String, CoreError> {
    uf_core::collections::inspect(root).map(|found| found.id)
}

/// Ctrl+C : demande l'arrêt ; un second arrête tout de suite.
pub fn interruption() -> Arc<AtomicBool> {
    let asked = Arc::new(AtomicBool::new(false));
    let flag = asked.clone();
    // Un seul gestionnaire par processus : le premier installé reste.
    let _ = ctrlc::set_handler(move || {
        if flag.swap(true, Ordering::SeqCst) {
            std::process::exit(i32::from(crate::INTERRUPTED));
        }
    });
    asked
}

/// Collection ouverte, moteur HTTP et scripts.
pub struct Session {
    pub tree: Tree,
    pub id: String,
    pub settings: SettingsStore,
    pub collections: Collections,
    pub secrets: Arc<dyn SecretStore>,
    pub engine: Arc<HttpEngine>,
    realtime: Realtime,
    pub pool: ScriptPool,
    pub overrides: Overrides,
    pub cancel: Arc<AtomicBool>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("root", &self.tree.root())
            .finish_non_exhaustive()
    }
}

/// Couche de paramètres de la ligne de commande : au-dessus de toutes les autres.
fn settings_layer(context: &ContextArgs) -> Node {
    let mut layer = Node::Map(Map::new());
    if let Some(ms) = context.timeout_request {
        set_path(
            &mut layer,
            "requestDefaults.timeoutMs",
            Node::plain(ms.to_string()),
        );
    }
    if context.insecure {
        set_path(
            &mut layer,
            "requestDefaults.verifyTls",
            Node::plain("false"),
        );
    }
    layer
}

impl Session {
    pub fn open(
        root: &Path,
        context: &ContextArgs,
        collections: Collections,
        secrets: Option<Arc<dyn SecretStore>>,
    ) -> Result<Self, CoreError> {
        let tree = Tree::open(root);
        tree.reconcile()?;
        let engine = Arc::new(HttpEngine::start());
        Ok(Self {
            id: collection_id(root)?,
            tree,
            settings: SettingsStore::new(SettingsFiles::system()).with_cli(settings_layer(context)),
            collections,
            secrets: secrets.unwrap_or_else(|| Arc::new(KeyringStore::new())),
            realtime: Realtime {
                engine: Arc::new(uf_core::exec::realtime::RealtimeEngine::start()),
                http: engine.clone(),
            },
            engine,
            pool: ScriptPool::new(None),
            overrides: overrides(context, root)?,
            cancel: interruption(),
        })
    }

    pub fn pipeline(&self) -> Pipeline<'_> {
        let (engine, cancel) = (self.engine.clone(), self.cancel.clone());
        Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: self.secrets.as_ref(),
            send: Arc::new(move |request| {
                uf_core::send::wait_unless(&engine, request, &|| cancel.load(Ordering::SeqCst))
            }),
            realtime: Some(self.realtime.clone()),
            collection_id: self.id.clone(),
            overrides: self.overrides.clone(),
        }
    }

    /// Collection prête à être exposée aux agents.
    pub fn into_workspace(self) -> uf_mcp::Workspace {
        uf_mcp::Workspace {
            id: self.id,
            tree: Arc::new(self.tree),
            settings: Arc::new(self.settings),
            collections: Arc::new(self.collections),
            secrets: self.secrets,
            engine: self.engine,
            realtime: self.realtime,
            pool: Arc::new(self.pool),
            overrides: self.overrides,
        }
    }

    pub fn interrupted(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Environnement de la collection demandé par `-e` : identifiant, nom, ou
    /// son fichier. `None` si `-e` désigne un fichier d'ailleurs (Postman).
    pub fn environment(&self, context: &ContextArgs) -> Option<String> {
        let wanted = context.environment.as_ref()?;
        if !expand_home(wanted).is_file() {
            return Some(wanted.clone());
        }
        let inside = own_file(wanted, self.tree.root())?;
        uf_core::variables::environment_entries(self.tree.storage())
            .into_iter()
            .find(|entry| entry.path == inside)
            .map(|entry| entry.env.id)
    }
}

/// Chemin de `file` dans la collection `root`, s'il en fait partie.
fn own_file(file: &str, root: &Path) -> Option<String> {
    let place = containing(&expand_home(file))?;
    (std::path::absolute(root).ok()? == place.root)
        .then_some(place.inside)
        .flatten()
}

/// Valeur lue dans la variable d'environnement `variable`.
pub fn from_env(variable: &str) -> Result<String, CoreError> {
    std::env::var(variable)
        .map_err(|_| CoreError::new("cli-variable-missing").arg("name", variable))
}

/// Variables et autorisations d'une exécution.
fn overrides(context: &ContextArgs, root: &Path) -> Result<Overrides, CoreError> {
    use uf_core::vars::{Scope, ScopeKind, Value, cli_scope};
    let mut scopes = Vec::new();
    if let Some(file) = &context.globals {
        let path = expand_home(&file.to_string_lossy());
        scopes.push(uf_core::variables::scope_from_file(
            ScopeKind::Global,
            &path,
        )?);
    }
    scopes.extend(cli_scope(
        ScopeKind::Global,
        context.global_var.iter().map(crate::args::Pair::text),
    )?);
    if let Some(wanted) = &context.environment {
        let path = expand_home(wanted);
        // Un environnement de la collection est chargé par son identifiant.
        if path.is_file() && own_file(wanted, root).is_none() {
            scopes.push(uf_core::variables::scope_from_file(
                ScopeKind::Environment,
                &path,
            )?);
        }
    }
    scopes.extend(cli_scope(
        ScopeKind::Environment,
        context.env_var.iter().map(crate::args::Pair::text),
    )?);
    let mut secret = Scope::new(ScopeKind::Environment, "cli");
    for pair in &context.env_var_from_env {
        let value = Value::secret(from_env(&pair.value)?);
        secret.vars.push((pair.name.clone(), value));
    }
    if !secret.vars.is_empty() {
        scopes.push(secret);
    }
    Ok(Overrides {
        scopes,
        trust: context.trust,
        update_snapshots: context.update_snapshots,
        output: None,
        ..Overrides::default()
    })
}
