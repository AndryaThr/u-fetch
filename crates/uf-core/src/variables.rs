//! Variables, environnements et surcharges locales (plan 14).
//!
//! Les portées sont construites ici depuis les fichiers de collection, la base
//! globale et le trousseau, puis confiées au résolveur portable `uf-vars`.
//! Les valeurs courantes vivent uniquement dans `.ufetch/overrides.yaml`.

use std::collections::BTreeMap;

use serde::Serialize;
use uf_db::GlobalVariable;
use uf_model::collection::{Environment, KeyValue, Manifest, Variable};
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode, child, invalid};
use uf_model::{CoreError, slug};
use uf_store::collection::{read_file, save};
use uf_store::file::{Item, ItemFile};
use uf_store::storage::Storage;
use uf_store::yaml::{self, Document};
use uf_vars::{Resolver, Scope, ScopeKind, Value, VarRef};

use crate::secrets::{self, SecretStore};

/// Fichier des valeurs courantes (jamais commité : `.ufetch/` est ignoré).
pub const OVERRIDES_PATH: &str = ".ufetch/overrides.yaml";
/// Dossier des environnements, relatif à la racine de la collection.
pub const ENVIRONMENTS_DIR: &str = "environments";

fn io_error(path: &str, error: impl std::fmt::Display) -> CoreError {
    CoreError::new("io")
        .arg("path", path)
        .arg("message", error.to_string())
}

fn read_optional_text(storage: &dyn Storage, path: &str) -> Result<Option<String>, CoreError> {
    if !storage.exists(path) {
        return Ok(None);
    }
    let bytes = storage.read(path).map_err(|e| io_error(path, e))?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| CoreError::new("file-not-utf8").arg("path", path))
}

fn write_text(storage: &dyn Storage, path: &str, text: &str) -> Result<(), CoreError> {
    storage
        .write(path, text.as_bytes())
        .map_err(|e| io_error(path, e))
}

/// Surcharges locales : valeurs courantes et environnement actif.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overrides {
    pub environments: BTreeMap<String, BTreeMap<String, String>>,
    pub collection: BTreeMap<String, String>,
    /// `None` : clé absente (défaut du manifeste) ; `Some(None)` : aucun ;
    /// `Some(Some(id))` : environnement choisi.
    pub active_environment: Option<Option<String>>,
    pub extra: Vec<(String, Node)>,
    pub header: String,
}

fn string_map(node: Node, field: &str) -> Result<BTreeMap<String, String>, CoreError> {
    let Node::Map(map) = node else {
        return Err(invalid(field, "mapping"));
    };
    let mut out = BTreeMap::new();
    for (key, value) in map.0 {
        let Node::Scalar(scalar) = value else {
            return Err(invalid(&child(field, &key), "string"));
        };
        out.insert(key, scalar.text);
    }
    Ok(out)
}

fn map_node(values: &BTreeMap<String, String>) -> Node {
    Node::Map(Map(values
        .iter()
        .map(|(key, value)| (key.clone(), Node::string(value.clone())))
        .collect()))
}

impl Overrides {
    pub fn from_node(root: Node) -> Result<Self, CoreError> {
        let Node::Map(map) = root else {
            return Err(invalid(".", "mapping"));
        };
        let mut out = Overrides::default();
        for (key, value) in map.0 {
            match key.as_str() {
                "activeEnvironment" => {
                    let Node::Scalar(scalar) = value else {
                        return Err(invalid("activeEnvironment", "string"));
                    };
                    out.active_environment = Some(if scalar.text.is_empty() {
                        None
                    } else {
                        Some(scalar.text)
                    });
                }
                "collection" => out.collection = string_map(value, "collection")?,
                "environments" => {
                    let Node::Map(envs) = value else {
                        return Err(invalid("environments", "mapping"));
                    };
                    for (env_id, vars) in envs.0 {
                        let path = child("environments", &env_id);
                        out.environments.insert(env_id, string_map(vars, &path)?);
                    }
                }
                _ => out.extra.push((key, value)),
            }
        }
        Ok(out)
    }

    pub fn to_node(&self) -> Node {
        let mut map = Map::new();
        if let Some(active) = &self.active_environment {
            map.push(
                "activeEnvironment",
                Node::string(active.as_deref().unwrap_or("")),
            );
        }
        if !self.collection.is_empty() {
            map.push("collection", map_node(&self.collection));
        }
        if !self.environments.is_empty() {
            map.push(
                "environments",
                Node::Map(Map(self
                    .environments
                    .iter()
                    .map(|(id, vars)| (id.clone(), map_node(vars)))
                    .collect())),
            );
        }
        for (key, value) in &self.extra {
            map.push(key.clone(), value.clone());
        }
        Node::Map(map)
    }
}

/// Lit les surcharges ; un fichier absent donne des surcharges vides.
pub fn read_overrides(storage: &dyn Storage) -> Result<Overrides, CoreError> {
    let Some(text) = read_optional_text(storage, OVERRIDES_PATH)? else {
        return Ok(Overrides::default());
    };
    let doc = yaml::parse(&text)?;
    let mut overrides = Overrides::from_node(doc.root)?;
    overrides.header = doc.header;
    Ok(overrides)
}

/// Écrit les surcharges en forme canonique, uniquement sous `.ufetch/`.
pub fn write_overrides(storage: &dyn Storage, overrides: &Overrides) -> Result<(), CoreError> {
    let text = yaml::emit(&Document {
        header: overrides.header.clone(),
        root: overrides.to_node(),
    });
    write_text(storage, OVERRIDES_PATH, &text)
}

pub fn set_collection_override(
    storage: &dyn Storage,
    name: &str,
    value: Option<&str>,
) -> Result<(), CoreError> {
    let mut overrides = read_overrides(storage)?;
    match value {
        Some(value) => {
            overrides
                .collection
                .insert(name.to_owned(), value.to_owned());
        }
        None => {
            overrides.collection.remove(name);
        }
    }
    write_overrides(storage, &overrides)
}

pub fn set_environment_override(
    storage: &dyn Storage,
    env_id: &str,
    name: &str,
    value: Option<&str>,
) -> Result<(), CoreError> {
    let mut overrides = read_overrides(storage)?;
    match value {
        Some(value) => {
            overrides
                .environments
                .entry(env_id.to_owned())
                .or_default()
                .insert(name.to_owned(), value.to_owned());
        }
        None => {
            if let Some(vars) = overrides.environments.get_mut(env_id) {
                vars.remove(name);
                if vars.is_empty() {
                    overrides.environments.remove(env_id);
                }
            }
        }
    }
    write_overrides(storage, &overrides)
}

/// `None` : choix explicite d'aucun environnement ; `Some(id)` : l'active.
pub fn set_active_environment(storage: &dyn Storage, id: Option<&str>) -> Result<(), CoreError> {
    let mut overrides = read_overrides(storage)?;
    overrides.active_environment = Some(id.map(str::to_owned));
    write_overrides(storage, &overrides)
}

fn manifest_of(storage: &dyn Storage) -> Option<Manifest> {
    match read_file(storage, "ufetch.yaml") {
        Ok(file) => match file.item {
            Item::Manifest(manifest) => Some(manifest),
            _ => None,
        },
        Err(_) => None,
    }
}

/// Environnement lu depuis `environments/*.yaml`.
#[derive(Debug, Clone)]
pub struct EnvironmentEntry {
    pub path: String,
    pub env: Environment,
}

/// Environnements de la collection, triés par nom puis chemin.
pub fn environment_entries(storage: &dyn Storage) -> Vec<EnvironmentEntry> {
    let mut out = Vec::new();
    let paths = storage.list(ENVIRONMENTS_DIR).unwrap_or_default();
    for path in paths {
        if !path.ends_with(".yaml") || !path.starts_with("environments/") {
            continue;
        }
        let Ok(file) = read_file(storage, &path) else {
            continue;
        };
        if let Item::Environment(env) = file.item {
            out.push(EnvironmentEntry { path, env });
        }
    }
    out.sort_by(|a, b| {
        a.env
            .name
            .to_lowercase()
            .cmp(&b.env.name.to_lowercase())
            .then(a.path.cmp(&b.path))
    });
    out
}

fn active_id(
    overrides: &Overrides,
    manifest: Option<&Manifest>,
    entries: &[EnvironmentEntry],
) -> Option<String> {
    let exists = |id: &str| entries.iter().any(|entry| entry.env.id == id);
    match &overrides.active_environment {
        Some(Some(id)) => exists(id).then(|| id.clone()),
        Some(None) => None,
        None => manifest
            .and_then(|m| m.default_environment.clone())
            .filter(|id| exists(id)),
    }
}

/// Identifiant de l'environnement actif.
pub fn active_environment(storage: &dyn Storage) -> Option<String> {
    active_id(
        &read_overrides(storage).unwrap_or_default(),
        manifest_of(storage).as_ref(),
        &environment_entries(storage),
    )
}

/// Vue éditable d'une variable pour l'UI (la valeur secrète n'est jamais renvoyée).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct VariableView {
    pub name: String,
    pub description: Option<String>,
    pub secret: bool,
    pub enabled: bool,
    /// Valeur écrite dans le fichier (jamais pour un secret).
    pub initial: Option<String>,
    /// Valeur courante lisible (jamais pour un secret).
    pub current: Option<String>,
    /// Vraie si une surcharge locale remplace la valeur initiale.
    pub overridden: bool,
    /// Vraie si une valeur est disponible (trousseau compris pour un secret).
    pub defined: bool,
}

/// Environnement et son brouillon JSON (même forme que le fichier).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EnvironmentView {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub protected: bool,
    pub active: bool,
    pub path: String,
    pub draft: crate::settings::JsonValue,
    pub variables: Vec<VariableView>,
}

/// État complet pour l'éditeur de variables.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EnvironmentsState {
    pub environments: Vec<EnvironmentView>,
    pub active: Option<String>,
    pub default_environment: Option<String>,
    pub globals: Vec<GlobalVariable>,
    /// Variables du `_folder.yaml` racine (portée collection).
    pub collection: Vec<VariableView>,
}

fn view_variables(
    vars: &[Variable],
    current: Option<&BTreeMap<String, String>>,
    scope_id: &str,
    collection_id: &str,
    secrets: &dyn SecretStore,
    team: Option<&BTreeMap<String, String>>,
) -> Vec<VariableView> {
    vars.iter()
        .map(|var| {
            let overridden = !var.secret && current.is_some_and(|m| m.contains_key(&var.name));
            let initial = if var.secret { None } else { var.value.clone() };
            let value = if var.secret {
                None
            } else {
                current
                    .and_then(|m| m.get(&var.name).cloned())
                    .or_else(|| var.value.clone())
            };
            let defined = if var.secret {
                secrets
                    .get(&secrets::secret_key(collection_id, scope_id, &var.name))
                    .is_some()
                    || team.is_some_and(|map| map.contains_key(&var.name))
            } else {
                value.is_some()
            };
            VariableView {
                name: var.name.clone(),
                description: var.description.clone(),
                secret: var.secret,
                enabled: var.enabled,
                initial,
                current: value,
                overridden,
                defined,
            }
        })
        .collect()
}

/// Variables de dossier (portée collection) : paires clé/valeur, sans secret.
fn view_kv_variables(vars: &[KeyValue], current: &BTreeMap<String, String>) -> Vec<VariableView> {
    vars.iter()
        .map(|var| {
            let overridden = current.contains_key(&var.name);
            let value = current
                .get(&var.name)
                .cloned()
                .or_else(|| var.value.clone());
            VariableView {
                name: var.name.clone(),
                description: var.description.clone(),
                secret: false,
                enabled: var.enabled,
                initial: var.value.clone(),
                current: value.clone(),
                overridden,
                defined: value.is_some(),
            }
        })
        .collect()
}

fn root_variables(storage: &dyn Storage) -> Vec<KeyValue> {
    match read_file(storage, "collection/_folder.yaml") {
        Ok(file) => match file.item {
            Item::Folder(folder) => folder.variables,
            _ => Vec::new(),
        },
        Err(_) => Vec::new(),
    }
}

/// État des environnements, variables globales et de la portée collection.
pub fn state(
    storage: &dyn Storage,
    collection_id: &str,
    globals: &[GlobalVariable],
    secrets: &dyn SecretStore,
) -> Result<EnvironmentsState, CoreError> {
    let overrides = read_overrides(storage)?;
    let manifest = manifest_of(storage);
    let entries = environment_entries(storage);
    let active = active_id(&overrides, manifest.as_ref(), &entries);
    let environments = entries
        .iter()
        .map(|entry| {
            let team = crate::team::read_team_map(storage, &entry.path, secrets)
                .ok()
                .flatten();
            EnvironmentView {
                id: entry.env.id.clone(),
                name: entry.env.name.clone(),
                color: entry.env.color.clone(),
                protected: entry.env.protected,
                active: active.as_deref() == Some(entry.env.id.as_str()),
                path: entry.path.clone(),
                draft: crate::settings::JsonValue(crate::settings::to_json(&entry.env.to_node())),
                variables: view_variables(
                    &entry.env.variables,
                    overrides.environments.get(&entry.env.id),
                    &entry.env.id,
                    collection_id,
                    secrets,
                    team.as_ref(),
                ),
            }
        })
        .collect();
    Ok(EnvironmentsState {
        environments,
        active,
        default_environment: manifest.and_then(|m| m.default_environment),
        globals: globals.to_vec(),
        collection: view_kv_variables(&root_variables(storage), &overrides.collection),
    })
}

/// Enregistre un environnement (créé si son id est vide, nouveau fichier si inconnu).
pub fn save_environment(
    storage: &dyn Storage,
    draft: &serde_json::Value,
    path_hint: Option<&str>,
) -> Result<String, CoreError> {
    let node = crate::settings::from_json(draft);
    let mut env = Environment::from_node(node, "")?;
    // Un secret n'a jamais de valeur dans le fichier, même si un brouillon en porte une.
    for variable in &mut env.variables {
        if variable.secret {
            variable.value = None;
        }
    }
    if env.id.trim().is_empty() {
        env.id = crate::collections::new_id();
    }
    let entries = environment_entries(storage);
    let existing = path_hint
        .filter(|p| storage.exists(p) && p.starts_with("environments/"))
        .map(str::to_owned)
        .or_else(|| {
            entries
                .iter()
                .find(|entry| entry.env.id == env.id)
                .map(|entry| entry.path.clone())
        });
    if let Some(path) = existing {
        let file = read_file(storage, &path)?;
        if let Some(error) = file.read_only {
            return Err(error);
        }
        save(
            storage,
            &path,
            &ItemFile {
                header: file.header,
                item: Item::Environment(env),
                read_only: None,
            },
        )?;
        return Ok(path);
    }
    let base = slug::slugify(&env.name);
    let stem = slug::unique(&base, |candidate| {
        storage.exists(&format!("environments/{candidate}.yaml"))
    });
    let path = format!("environments/{stem}.yaml");
    save(
        storage,
        &path,
        &ItemFile {
            header: String::new(),
            item: Item::Environment(env),
            read_only: None,
        },
    )?;
    Ok(path)
}

/// Supprime un environnement et, s'il était actif, le désactive explicitement.
pub fn delete_environment(storage: &dyn Storage, path: &str) -> Result<(), CoreError> {
    if !path.starts_with("environments/") || !path.ends_with(".yaml") {
        return Err(CoreError::new("file-unsupported").arg("path", path));
    }
    let entry = environment_entries(storage)
        .into_iter()
        .find(|entry| entry.path == path)
        .ok_or_else(|| CoreError::new("item-unknown").arg("path", path))?;
    storage.remove(path).map_err(|e| io_error(path, e))?;
    let mut overrides = read_overrides(storage)?;
    if overrides.active_environment == Some(Some(entry.env.id.clone())) {
        overrides.active_environment = Some(None);
        write_overrides(storage, &overrides)?;
    }
    Ok(())
}

/// Active `id`, ou aucun environnement pour `None`. L'environnement doit exister.
pub fn activate_environment(storage: &dyn Storage, id: Option<&str>) -> Result<(), CoreError> {
    if let Some(id) = id {
        let found = environment_entries(storage)
            .iter()
            .any(|entry| entry.env.id == id);
        if !found {
            return Err(CoreError::new("environment-unknown").arg("id", id));
        }
    }
    set_active_environment(storage, id)
}

/// Change la valeur courante d'une variable (`scope` : `collection` ou `environment`).
/// `value: None` retire la surcharge et revient à la valeur initiale.
pub fn set_current(
    storage: &dyn Storage,
    scope: &str,
    env_id: Option<&str>,
    name: &str,
    value: Option<&str>,
) -> Result<(), CoreError> {
    match scope {
        "collection" => set_collection_override(storage, name, value),
        "environment" => {
            let id = env_id.ok_or_else(|| CoreError::new("environment-unknown").arg("id", ""))?;
            let exists = environment_entries(storage)
                .iter()
                .any(|entry| entry.env.id == id);
            if !exists {
                return Err(CoreError::new("environment-unknown").arg("id", id));
            }
            set_environment_override(storage, id, name, value)
        }
        other => Err(CoreError::new("vars-scope-unknown").arg("scope", other)),
    }
}

/// Écrit une valeur dans l'environnement choisi (sinon l'actif) : valeur
/// courante, ou trousseau si la variable y est déclarée secrète. Une valeur
/// secrète n'est jamais écrite en clair : sa variable doit être déclarée ainsi.
pub fn save_to_environment(
    storage: &dyn Storage,
    secrets: &dyn SecretStore,
    collection_id: &str,
    environment: Option<&str>,
    name: &str,
    value: &str,
    secret: bool,
) -> Result<(), CoreError> {
    let entries = environment_entries(storage);
    let active = match environment {
        Some(wanted) => Some(wanted.to_owned()),
        None => active_id(
            &read_overrides(storage)?,
            manifest_of(storage).as_ref(),
            &entries,
        ),
    };
    let env = entries
        .iter()
        .map(|entry| &entry.env)
        .find(|env| active.as_ref() == Some(&env.id) || active.as_ref() == Some(&env.name))
        .ok_or_else(|| CoreError::new("automation-save-no-environment").arg("name", name))?;
    if env.variables.iter().any(|v| v.name == name && v.secret) {
        return secrets.set(&secrets::secret_key(collection_id, &env.id, name), value);
    }
    if secret {
        return Err(CoreError::new("automation-save-secret")
            .arg("name", name)
            .arg("environment", env.name.clone()));
    }
    set_environment_override(storage, &env.id, name, Some(value))
}

/// Secret manquant rencontré pendant la construction des portées (plan 15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MissingSecret {
    pub name: String,
    pub environment: Option<String>,
}

/// Résolveur prêt à l'emploi et informations qui l'accompagnent.
#[derive(Debug, Clone)]
pub struct LoadedVariables {
    pub resolver: Resolver,
    /// Nom de l'environnement actif.
    pub active_environment: Option<String>,
    /// Identifiant de l'environnement actif (variables écrites par les scripts).
    pub active_environment_id: Option<String>,
    pub missing_secrets: Vec<MissingSecret>,
}

/// Portée `kind` lue d'un fichier d'environnement : le nôtre, ou celui d'un autre
/// outil (Postman, Newman `-e` et `-g`).
pub fn scope_from_file(kind: ScopeKind, path: &std::path::Path) -> Result<Scope, CoreError> {
    let input = crate::import::read_input(path)?;
    let native = uf_store::file::read(uf_store::file::Kind::Environment, &input.text());
    let (env, values) = match native.map(|file| file.item) {
        Ok(Item::Environment(env)) => (env, Vec::new()),
        _ => {
            let import = crate::import::preview_one(&input)?;
            let env = import.environments.into_iter().next().ok_or_else(|| {
                CoreError::new("environment-file-invalid").arg("path", path.display().to_string())
            })?;
            (env, import.secrets)
        }
    };
    let mut scope = Scope::new(kind, env.name);
    for variable in env.variables.into_iter().filter(|v| v.enabled) {
        let secret = values.iter().find(|secret| secret.name == variable.name);
        let text = secret.map(|s| s.value.clone()).or(variable.value);
        if let Some(text) = text {
            let value = Value {
                text,
                secret: variable.secret,
            };
            scope.vars.push((variable.name, value));
        }
    }
    Ok(scope)
}

/// Surcharges CI (`UFETCH_VAR_*`) du processus courant, portée la plus forte.
pub fn ci_from_env() -> Option<Scope> {
    uf_vars::ci_scope(std::env::vars())
}

/// Construit les portées global → collection (dossiers inclus) → environnement,
/// puis ajoute `extra` (surcharges CI / CLI) au-dessus de tout.
pub fn load_variables(
    storage: &dyn Storage,
    path: &str,
    globals: &[GlobalVariable],
    secrets: &dyn SecretStore,
    collection_id: &str,
    extra: Vec<Scope>,
) -> Result<LoadedVariables, CoreError> {
    load_variables_in(storage, path, globals, secrets, collection_id, extra, None)
}

/// Identifiant de l'environnement d'une exécution : celui demandé (identifiant ou
/// nom), sinon l'environnement actif.
pub(crate) fn environment_id(storage: &dyn Storage, wanted: Option<&str>) -> Option<String> {
    let entries = environment_entries(storage);
    match wanted {
        Some(wanted) => entries
            .iter()
            .find(|entry| entry.env.id == wanted || entry.env.name == wanted)
            .map(|entry| entry.env.id.clone()),
        None => {
            let overrides = read_overrides(storage).ok()?;
            active_id(&overrides, manifest_of(storage).as_ref(), &entries)
        }
    }
}

/// Comme [`load_variables`], avec un environnement imposé (identifiant ou nom)
/// au lieu de l'environnement actif : le runner (plan 30) et le CLI choisissent
/// l'environnement d'une exécution sans toucher aux surcharges du dépôt.
pub fn load_variables_in(
    storage: &dyn Storage,
    path: &str,
    globals: &[GlobalVariable],
    secrets: &dyn SecretStore,
    collection_id: &str,
    extra: Vec<Scope>,
    environment: Option<&str>,
) -> Result<LoadedVariables, CoreError> {
    let overrides = read_overrides(storage)?;
    let manifest = manifest_of(storage);
    let entries = environment_entries(storage);
    let active = match environment {
        Some(wanted) => Some(
            entries
                .iter()
                .find(|entry| entry.env.id == wanted || entry.env.name == wanted)
                .map(|entry| entry.env.id.clone())
                .ok_or_else(|| {
                    CoreError::new("environment-unknown").arg("id", wanted.to_owned())
                })?,
        ),
        None => active_id(&overrides, manifest.as_ref(), &entries),
    };
    let mut scopes: Vec<Scope> = Vec::new();
    let mut missing: Vec<MissingSecret> = Vec::new();

    let mut global_scope = Scope::new(ScopeKind::Global, "globals");
    for variable in globals {
        global_scope.vars.push((
            variable.name.clone(),
            if variable.secret {
                Value::secret(variable.value.clone())
            } else {
                Value::new(variable.value.clone())
            },
        ));
    }
    if !global_scope.vars.is_empty() {
        scopes.push(global_scope);
    }

    let chain = crate::request::folder_chain(storage, path)?;
    for (index, (folder_path, folder)) in chain.into_iter().enumerate() {
        let name = if index == 0 {
            manifest
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| "collection".to_owned())
        } else {
            folder.name.clone().unwrap_or_else(|| {
                folder_path
                    .rsplit('/')
                    .nth(1)
                    .unwrap_or("folder")
                    .to_owned()
            })
        };
        let mut scope = Scope::new(ScopeKind::Collection, name);
        for variable in &folder.variables {
            if !variable.enabled || variable.name.is_empty() {
                continue;
            }
            if let Some(value) = overrides
                .collection
                .get(&variable.name)
                .cloned()
                .or_else(|| variable.value.clone())
            {
                scope.vars.push((variable.name.clone(), Value::new(value)));
            }
        }
        if !scope.vars.is_empty() {
            scopes.push(scope);
        }
    }
    // Valeurs courantes sans déclaration (créées par un script, plan 26).
    let declared = |name: &str, scopes: &[Scope]| {
        scopes
            .iter()
            .any(|s| s.kind == ScopeKind::Collection && s.get(name).is_some())
    };
    let runtime: Vec<(String, Value)> = overrides
        .collection
        .iter()
        .filter(|(name, _)| !declared(name, &scopes))
        .map(|(name, value)| (name.clone(), Value::new(value.clone())))
        .collect();
    if !runtime.is_empty() {
        let mut scope = Scope::new(
            ScopeKind::Collection,
            manifest
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| "collection".to_owned()),
        );
        scope.vars = runtime;
        scopes.push(scope);
    }

    if let Some(env) = entries
        .iter()
        .find(|entry| active.as_deref() == Some(&entry.env.id))
    {
        let env_overrides = overrides.environments.get(&env.env.id);
        let team = crate::team::read_team_map(storage, &env.path, secrets)
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut scope = Scope::new(ScopeKind::Environment, env.env.name.clone());
        for variable in &env.env.variables {
            if !variable.enabled {
                continue;
            }
            if variable.secret {
                // Ordre : trousseau personnel, puis fichier d'équipe `age`.
                let value = secrets
                    .get(&secrets::secret_key(
                        collection_id,
                        &env.env.id,
                        &variable.name,
                    ))
                    .or_else(|| team.get(&variable.name).cloned());
                match value {
                    Some(value) => scope
                        .vars
                        .push((variable.name.clone(), Value::secret(value))),
                    None => missing.push(MissingSecret {
                        name: variable.name.clone(),
                        environment: Some(env.env.name.clone()),
                    }),
                }
            } else if let Some(value) = env_overrides
                .and_then(|vars| vars.get(&variable.name))
                .cloned()
                .or_else(|| variable.value.clone())
            {
                scope.vars.push((variable.name.clone(), Value::new(value)));
            }
        }
        for (name, value) in env_overrides.into_iter().flatten() {
            let declared = env.env.variables.iter().any(|v| &v.name == name);
            if !declared {
                scope.vars.push((name.clone(), Value::new(value.clone())));
            }
        }
        if !scope.vars.is_empty() {
            scopes.push(scope);
        }
    }

    scopes.extend(extra);
    Ok(LoadedVariables {
        resolver: Resolver::new(scopes).with_functions(
            crate::plugins::current()
                .functions(manifest.as_ref().map_or(&[], |manifest| &manifest.plugins)),
        ),
        active_environment: named_active(&entries, active.as_deref()),
        active_environment_id: active,
        missing_secrets: missing,
    })
}

fn named_active(entries: &[EnvironmentEntry], active: Option<&str>) -> Option<String> {
    active.map(|id| {
        entries
            .iter()
            .find(|entry| entry.env.id == id)
            .map(|entry| entry.env.name.clone())
            .unwrap_or_else(|| id.to_owned())
    })
}

/// Variable résolue, prête pour l'UI (valeurs secrètes masquées).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResolvedVarView {
    pub name: String,
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub start: usize,
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub end: usize,
    pub value: Option<String>,
    pub scope: Option<String>,
    pub scope_name: Option<String>,
    pub secret: bool,
}

/// Texte rendu d'un gabarit et provenance de ses variables.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TemplatePreview {
    pub text: String,
    pub refs: Vec<ResolvedVarView>,
}

fn ref_view(reference: &VarRef) -> ResolvedVarView {
    ResolvedVarView {
        name: reference.name.clone(),
        start: reference.span.start,
        end: reference.span.end,
        value: reference.resolved.as_ref().map(|resolved| {
            if resolved.secret {
                "••••".to_owned()
            } else {
                resolved.value.clone()
            }
        }),
        scope: reference
            .resolved
            .as_ref()
            .map(|resolved| resolved.scope.code().to_owned()),
        scope_name: reference
            .resolved
            .as_ref()
            .map(|resolved| resolved.scope_name.clone()),
        secret: reference.resolved.as_ref().is_some_and(|r| r.secret),
    }
}

/// Aperçu de résolution d'un gabarit, avec la provenance de chaque `{{nom}}`.
pub fn preview_template(
    loaded: &LoadedVariables,
    template: &str,
) -> Result<TemplatePreview, CoreError> {
    let rendered = loaded.resolver.render(template)?;
    Ok(TemplatePreview {
        text: rendered.text,
        refs: rendered.refs.iter().map(ref_view).collect(),
    })
}

/// Valeurs secrètes connues du résolveur, avec le nom de leur variable.
pub fn secret_entries(loaded: &LoadedVariables) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for scope in loaded.resolver.scopes() {
        for (name, value) in &scope.vars {
            if !value.secret {
                continue;
            }
            let mut parts = vec![value.text.clone()];
            for part in value
                .text
                .split(|c: char| c.is_whitespace() || ",;&=".contains(c))
            {
                if !part.is_empty() && part != value.text {
                    parts.push(part.to_owned());
                }
            }
            for part in parts {
                if part.len() >= 4 {
                    out.push((name.clone(), part));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Toutes les valeurs secrètes de la collection, quel que soit l'environnement :
/// trousseau, fichiers `.age`, variables globales, portées `extra` et jetons OAuth 2.
pub fn collection_secrets(
    tree: &crate::tree::Tree,
    globals: &[GlobalVariable],
    secrets: &dyn SecretStore,
    collection_id: &str,
    extra: &[Scope],
) -> Result<std::collections::BTreeSet<String>, CoreError> {
    // Fichier fictif : portées de la collection entière.
    const ROOT_FILE: &str = "collection/secrets.req.yaml";
    let storage = tree.storage();
    let mut out = std::collections::BTreeSet::new();
    let entries = environment_entries(storage);
    let ids = entries.iter().map(|entry| Some(entry.env.id.as_str()));
    for id in ids.chain([None]) {
        let mut scopes: Vec<Scope> = ci_from_env().into_iter().collect();
        scopes.extend(extra.iter().cloned());
        let loaded = load_variables_in(
            storage,
            ROOT_FILE,
            globals,
            secrets,
            collection_id,
            scopes,
            id,
        )?;
        out.extend(secret_values(&loaded));
    }
    // Sans base locale, aucun jeton : ne pas la créer pour le savoir.
    let db = tree.root().join(".ufetch").join("local.db");
    if db.exists() {
        let db = crate::db::LocalDb::open(&db)?;
        out.extend(crate::oauth_tokens::values(&db, secrets, collection_id)?);
    }
    Ok(out)
}

/// Valeurs secrètes connues du résolveur (pour le masquage et le lint).
pub fn secret_values(loaded: &LoadedVariables) -> Vec<String> {
    let mut out: Vec<String> = secret_entries(loaded)
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    out.sort();
    out.dedup();
    out
}
