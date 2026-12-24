//! Collection exposée aux agents, et ce qu'ils ont le droit d'y faire.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use uf_core::CoreError;
use uf_core::collections::Collections;
use uf_core::exec::HttpEngine;
use uf_core::history::HistoryPolicy;
use uf_core::realtime::Realtime;
use uf_core::runner::{Guard, Overrides, Pipeline};
use uf_core::script::ScriptPool;
use uf_core::secrets::SecretStore;
use uf_core::settings::SettingsStore;
use uf_core::tree::Tree;
use uf_core::variables::{self, LoadedVariables};
use uf_model::collection::{McpConfirm, McpMode, McpSettings};

use crate::Options;

/// Fichier fictif à la racine : portées et réglages de la collection entière.
pub(crate) const ROOT_FILE: &str = "collection/mcp.req.yaml";

/// Collection ouverte et moteurs, partagés avec l'application qui l'expose.
#[derive(Clone)]
pub struct Workspace {
    pub id: String,
    pub tree: Arc<Tree>,
    pub settings: Arc<SettingsStore>,
    pub collections: Arc<Collections>,
    pub secrets: Arc<dyn SecretStore>,
    pub engine: Arc<HttpEngine>,
    pub realtime: Realtime,
    pub pool: Arc<ScriptPool>,
    /// Réglages de la ligne de commande ; vides dans l'application.
    pub overrides: Overrides,
}

impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("id", &self.id)
            .field("root", &self.tree.root())
            .finish_non_exhaustive()
    }
}

/// Droits des agents : section `mcp` du manifeste, puis options de l'utilisateur.
#[derive(Debug, Clone)]
pub(crate) struct Policy {
    pub mode: McpMode,
    environments: Option<Vec<String>>,
    read_only: Vec<String>,
    allowed_hosts: Vec<String>,
    pub confirm: Vec<McpConfirm>,
}

/// Environnement choisi pour un appel, une fois son accès vérifié.
#[derive(Debug, Clone, Default)]
pub(crate) struct Access {
    pub id: Option<String>,
    pub name: Option<String>,
    pub protected: bool,
    pub read_only: bool,
}

impl Policy {
    fn allows(&self, id: &str, name: &str, protected: bool) -> bool {
        match &self.environments {
            Some(list) => list.iter().any(|known| known == id || known == name),
            None => !protected,
        }
    }
}

/// Hôte d'une valeur qui est une adresse.
fn host(text: &str) -> Option<String> {
    uf_core::runner::host(text)
}

impl Workspace {
    pub fn name(&self) -> String {
        self.collections
            .row(&self.id)
            .map(|row| row.name)
            .or_else(|_| uf_core::team::manifest(self.tree.storage()).map(|m| m.name))
            .unwrap_or_default()
    }

    fn trusted(&self) -> bool {
        self.overrides.trust || self.collections.is_trusted(&self.id).unwrap_or(false)
    }

    /// Droits du moment. Le manifeste vient avec la collection : tant qu'elle n'est
    /// pas approuvée, il peut restreindre les droits mais pas les étendre.
    pub(crate) fn policy(&self, options: &Options) -> Result<Policy, CoreError> {
        let mcp = uf_core::team::manifest(self.tree.storage())?
            .mcp
            .unwrap_or(McpSettings {
                mode: None,
                environments: None,
                read_only_environments: Vec::new(),
                allowed_hosts: Vec::new(),
                confirm: None,
                extra: uf_model::node::Map::new(),
            });
        let trusted = self.trusted();
        let everything = vec![McpConfirm::Write, McpConfirm::Delete, McpConfirm::Protected];
        let mut mode = mcp.mode.unwrap_or(McpMode::Execute);
        if !trusted && mode == McpMode::Write {
            mode = McpMode::Execute;
        }
        let mut environments = mcp.environments;
        if !trusted && let Some(list) = &mut environments {
            let protected: Vec<String> = variables::environment_entries(self.tree.storage())
                .into_iter()
                .filter(|entry| entry.env.protected)
                .flat_map(|entry| [entry.env.id, entry.env.name])
                .collect();
            list.retain(|name| !protected.contains(name));
        }
        Ok(Policy {
            mode: options.mode.unwrap_or(mode),
            environments,
            read_only: mcp.read_only_environments,
            allowed_hosts: if trusted {
                mcp.allowed_hosts
            } else {
                Vec::new()
            },
            confirm: match mcp.confirm {
                Some(list) if trusted => list,
                _ => everything,
            },
        })
    }

    /// Variables vues à la racine de la collection avec cet environnement.
    pub(crate) fn variables(
        &self,
        path: &str,
        environment: Option<&str>,
    ) -> Result<LoadedVariables, CoreError> {
        let mut extra: Vec<_> = variables::ci_from_env().into_iter().collect();
        extra.extend(self.overrides.scopes.iter().cloned());
        variables::load_variables_in(
            self.tree.storage(),
            path,
            &self.collections.globals()?,
            self.secrets.as_ref(),
            &self.id,
            extra,
            environment,
        )
    }

    /// Environnements que les agents peuvent utiliser.
    pub(crate) fn environments(&self, policy: &Policy) -> Vec<variables::EnvironmentEntry> {
        variables::environment_entries(self.tree.storage())
            .into_iter()
            .filter(|e| policy.allows(&e.env.id, &e.env.name, e.env.protected))
            .collect()
    }

    /// Environnement demandé, sinon l'actif ; refusé s'il n'est pas permis.
    pub(crate) fn access(
        &self,
        policy: &Policy,
        wanted: Option<&str>,
    ) -> Result<Access, CoreError> {
        let id = match wanted {
            Some(wanted) => Some(wanted.to_owned()),
            None => variables::active_environment(self.tree.storage()),
        };
        let Some(id) = id else {
            return Ok(Access::default());
        };
        let entry = variables::environment_entries(self.tree.storage())
            .into_iter()
            .find(|e| e.env.id == id || e.env.name == id)
            .ok_or_else(|| CoreError::new("environment-unknown").arg("id", id))?;
        if !policy.allows(&entry.env.id, &entry.env.name, entry.env.protected) {
            let allowed: Vec<String> = self
                .environments(policy)
                .into_iter()
                .map(|e| e.env.name)
                .collect();
            return Err(CoreError::new("mcp-environment-forbidden")
                .arg("name", entry.env.name)
                .arg("allowed", allowed.join(", ")));
        }
        Ok(Access {
            read_only: policy
                .read_only
                .iter()
                .any(|n| *n == entry.env.id || *n == entry.env.name),
            protected: entry.env.protected,
            id: Some(entry.env.id),
            name: Some(entry.env.name),
        })
    }

    /// Hôtes joignables par une requête que l'agent écrit ou modifie.
    pub(crate) fn hosts(&self, policy: &Policy) -> Result<BTreeSet<String>, CoreError> {
        let mut out: BTreeSet<String> = ["localhost", "127.0.0.1", "[::1]"]
            .map(str::to_owned)
            .into();
        out.extend(policy.allowed_hosts.iter().map(|h| h.to_ascii_lowercase()));
        for entry in self.environments(policy) {
            let loaded = self.variables(ROOT_FILE, Some(&entry.env.id))?;
            for (name, _) in loaded
                .resolver
                .scopes()
                .iter()
                .flat_map(|scope| &scope.vars)
            {
                let text = loaded.resolver.render(&format!("{{{{{name}}}}}"));
                out.extend(text.ok().and_then(|rendered| host(&rendered.text)));
            }
        }
        Ok(out)
    }

    /// Hôtes d'une requête telle qu'elle est dans la collection : le sien et ceux de
    /// son auth. Une variable changée par l'agent ne peut pas en ajouter.
    pub(crate) fn own_hosts(
        &self,
        path: &str,
        item: &uf_core::Item,
        access: &Access,
    ) -> Result<BTreeSet<String>, CoreError> {
        let loaded = self.variables(path, access.id.as_deref())?;
        let effective = self.tree.effective(path, item, &self.settings)?;
        let mut out = BTreeSet::new();
        let mut add = |text: &str| {
            if let Ok(rendered) = loaded.resolver.render(text) {
                out.extend(host(&rendered.text));
            }
        };
        add(&effective.url);
        if let Some(auth) = &effective.auth {
            use uf_model::record::ToNode as _;
            strings(&uf_core::settings::to_json(&auth.to_node()), &mut add);
        }
        Ok(out)
    }

    /// Envois faits pour un agent : gardés par `guard` et marqués `origin`.
    pub(crate) fn pipeline(
        &self,
        guard: Guard,
        origin: &str,
        cancel: Arc<AtomicBool>,
    ) -> Pipeline<'_> {
        let engine = self.engine.clone();
        let mut overrides = self.overrides.clone();
        overrides.guard = Some(guard);
        overrides.origin = Some(origin.to_owned());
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
            overrides,
        }
    }

    pub(crate) fn history(&self) -> HistoryPolicy {
        HistoryPolicy::from_resolved(&self.settings.resolve_for(self.tree.root(), Vec::new()))
    }

    pub(crate) fn db(&self) -> Result<uf_core::db::LocalDb, CoreError> {
        uf_core::db::LocalDb::open(&self.tree.root().join(".ufetch").join("local.db"))
    }

    /// Toutes les valeurs secrètes de la collection, quel que soit l'environnement :
    /// trousseau, fichiers `.age`, variables globales et jetons OAuth 2.
    pub(crate) fn secret_values(&self) -> Result<BTreeSet<String>, CoreError> {
        let mut out = BTreeSet::new();
        let entries = variables::environment_entries(self.tree.storage());
        let ids = entries.iter().map(|entry| Some(entry.env.id.as_str()));
        for id in ids.chain([None]) {
            out.extend(variables::secret_values(&self.variables(ROOT_FILE, id)?));
        }
        out.extend(uf_core::oauth_tokens::values(
            &self.db()?,
            self.secrets.as_ref(),
            &self.id,
        )?);
        Ok(out)
    }
}

fn strings(value: &serde_json::Value, visit: &mut dyn FnMut(&str)) {
    use serde_json::Value;
    match value {
        Value::String(text) => visit(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, visit)),
        Value::Object(map) => map.values().for_each(|item| strings(item, visit)),
        _ => {}
    }
}
