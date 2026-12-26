//! Envoi complet et boucle de collection (plans 26, 27, 30).
//!
//! Un envoi « complet » = variables, scripts pre-request, requête résolue,
//! puis après la réponse : `expect:`, snapshots, scripts post-response,
//! cookies et historique. L'app desktop (envoi en flux) et le Collection
//! Runner (envoi bloquant) partagent ces deux moitiés : [`Pipeline::prepare`]
//! et [`complete`]. Le réseau n'est jamais ouvert ici : l'envoi est injecté
//! (`send`), comme pour `pm.sendRequest`.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use uf_db::{GlobalVariable, LocalDb};
use uf_exec::cookies::CookieJar;
use uf_exec::{ResolvedRequest, ResponseMeta};
use uf_model::CoreError;
use uf_model::expect::Expect;
use uf_runner::automation::RunContext;
use uf_script::{LogEntry, Output, Phase, ScriptInfo, ScriptPool, TestResult, VarChange};
use uf_store::file::Item;
use uf_vars::{Scope, ScopeKind, Value};

use crate::collections::Collections;
use crate::essential::ESSENTIAL;
use crate::history::{HistoryPolicy, HistoryRecord};
use crate::oauth::Session;
use crate::realtime::Realtime;
use crate::scripts::{ScriptReport, ScriptRun, SendFn};
use crate::secrets::SecretStore;
use crate::send::Exchange;
use crate::settings::SettingsStore;
use crate::tree::Tree;
use crate::variables::LoadedVariables;

pub use uf_runner::{
    DataRow, DataSet, ItemContext, ItemOutcome, ItemResult, IterationSummary, PlanItem, RunEvent,
    RunPlan, RunReport, RunSummary, RunnerTest, report,
};

/// Ce qu'un envoi doit savoir de son contexte : itération du runner, données,
/// environnement imposé, scripts et persistance des variables.
#[derive(Debug, Clone)]
pub struct SendContext<'a> {
    pub iteration: u32,
    pub iteration_count: u32,
    /// Données de l'itération (`pm.iterationData`, portée `data`).
    pub data: Vec<(String, String)>,
    /// Environnement imposé (identifiant ou nom) ; sinon l'environnement actif.
    pub environment: Option<String>,
    /// Exécuter les scripts de la collection.
    pub scripts: bool,
    /// Écrire les modifications de variables (`.ufetch/`, variables globales).
    pub persist_variables: bool,
    /// Portées propres à une étape d'automatisation, au-dessus de toutes les autres.
    pub scopes: Vec<Scope>,
    /// Sorties lues par `uf.steps` (automatisations) ; mises en JSON seulement si
    /// la requête a des scripts.
    pub steps: Option<&'a RunContext>,
    /// Valeurs à masquer en plus de celles des variables secrètes.
    pub secrets: Vec<String>,
    /// Variables posées par les scripts, gardées en mémoire d'un envoi à l'autre
    /// (runner sans persistance).
    pub kept: Option<Arc<Kept>>,
}

/// Variables modifiées par les scripts d'une exécution, sans les écrire.
#[derive(Debug, Default)]
pub struct Kept(Mutex<Vec<VarChange>>);

impl Kept {
    fn changes(&self) -> std::sync::MutexGuard<'_, Vec<VarChange>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn keep(&self, changes: &[VarChange]) {
        let mut kept = self.changes();
        for change in changes {
            kept.retain(|k| k.scope != change.scope || k.name != change.name);
            kept.push(change.clone());
        }
    }

    fn apply(&self, loaded: &mut LoadedVariables) {
        crate::scripts::apply_to(loaded, &self.changes(), &[]);
    }
}

impl Default for SendContext<'_> {
    fn default() -> Self {
        Self {
            iteration: 0,
            iteration_count: 1,
            data: Vec::new(),
            environment: None,
            scripts: true,
            persist_variables: true,
            scopes: Vec::new(),
            steps: None,
            secrets: Vec::new(),
            kept: None,
        }
    }
}

/// Phase post-response d'un envoi : scripts et variables du moment.
#[derive(Debug)]
pub struct PostScripts {
    pub run: ScriptRun,
    pub loaded: LoadedVariables,
    pub persist_variables: bool,
    kept: Option<Arc<Kept>>,
}

/// Validations d'une réponse qui n'ont pas besoin de script.
#[derive(Debug, Default)]
pub struct Checks {
    /// `expect:` de la requête (plan 27).
    pub expect: Option<Expect>,
    /// Chemin de la requête source pour ses snapshots (absent au rejeu exact).
    pub snapshot_path: Option<String>,
    /// Remplacer les snapshots par la réponse reçue au lieu de les comparer.
    pub update_snapshots: bool,
    /// Schéma auquel comparer la réponse (`graphql.validateResponse`).
    pub graphql: Option<crate::graphql::ResponseCheck>,
    /// Requête SOAP : Fault et schéma.
    pub soap: Option<crate::soap::ResponseCheck>,
    /// Contrat OpenAPI de l'opération liée (plan 54).
    pub contract: Option<crate::contract::ResponseCheck>,
}

/// Ce qu'il reste à faire après la réponse : scripts, validations, cookies,
/// historique. Produit par [`Pipeline::prepare`], consommé par [`complete`].
#[derive(Debug)]
pub struct Tail {
    pub secret_values: Vec<String>,
    pub cookies_enabled: bool,
    pub post: Option<PostScripts>,
    pub checks: Checks,
    /// `mcp:<client>` pour l'envoi d'un agent (plan 52).
    pub origin: Option<String>,
    /// Ne rien garder de cet envoi, ni cookies ni historique.
    pub ephemeral: bool,
}

impl Default for Tail {
    fn default() -> Self {
        Self {
            secret_values: Vec::new(),
            cookies_enabled: true,
            post: None,
            checks: Checks::default(),
            origin: None,
            ephemeral: false,
        }
    }
}

/// Requête prête à partir, avec sa suite.
#[derive(Debug)]
pub struct Prepared {
    pub resolved: ResolvedRequest,
    pub tail: Tail,
    /// `pm.execution.skipRequest()` en pre-request : la requête ne part pas.
    pub skip: bool,
    /// `setNextRequest` demandé par le script pre-request (runner).
    pub next_request: Option<Option<String>>,
    /// `uf.output` des scripts pre-request (automatisations).
    pub outputs: Vec<Output>,
    /// Jeton OAuth 2 joint à la requête, renouvelable après un 401 (plan 28).
    pub oauth: Option<AttachedToken>,
}

/// Jeton OAuth 2 avec lequel une requête est partie.
#[derive(Debug)]
pub struct AttachedToken {
    session: Session,
    token: String,
}

impl AttachedToken {
    /// Requête à renvoyer après un 401, et le nouveau jeton (à masquer).
    /// `None` : rien à renouveler, la réponse reçue est la bonne.
    pub fn renewed(&self, secrets: &dyn SecretStore) -> Option<(ResolvedRequest, String)> {
        let token = self.session.renew(secrets, &self.token).ok().flatten()?;
        Some((self.session.resolve(&token).ok()?, token))
    }
}

/// Dépendances d'un envoi complet : collection ouverte, paramètres, scripts et
/// sortie réseau injectée. Partagé par l'app desktop, le runner et le CLI.
pub struct Pipeline<'a> {
    pub tree: &'a Tree,
    pub settings: &'a SettingsStore,
    /// Base globale : approbation de la collection et variables globales.
    pub collections: Option<&'a Collections>,
    pub pool: &'a ScriptPool,
    pub secrets: &'a dyn SecretStore,
    /// Seule sortie réseau : envoi bloquant d'une requête résolue.
    pub send: Arc<SendFn>,
    /// Moteurs des sessions temps réel ; absents : ces requêtes sont refusées.
    pub realtime: Option<Realtime>,
    pub collection_id: String,
    pub overrides: Overrides,
}

/// Réglages d'une seule exécution, donnés par la ligne de commande (plan 34).
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    /// Variables ajoutées, au-dessus de celles de la collection.
    pub scopes: Vec<Scope>,
    /// Autoriser les scripts sans approuver la collection.
    pub trust: bool,
    /// Remplacer les snapshots au lieu de les comparer.
    pub update_snapshots: bool,
    /// Fichier de sortie choisi par l'utilisateur : permis hors de la collection,
    /// même si elle n'est pas approuvée.
    pub output: Option<String>,
    /// Envois permis ; absent : tous.
    pub guard: Option<Guard>,
    /// Qui envoie, pour l'historique ; absent : l'utilisateur.
    pub origin: Option<String>,
    /// N'écrire ni historique, ni cookies, ni rapport (tests de charge, plan 62).
    pub ephemeral: bool,
}

/// Limites des envois faits pour un agent (plan 52).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guard {
    /// GET, HEAD et OPTIONS seulement.
    pub read_only: bool,
    /// Hôtes joignables (`*.exemple.fr` : ses sous-domaines) ; `None` : tous. Les
    /// redirections ne sont alors plus suivies : elles sortiraient de la liste.
    pub hosts: Option<BTreeSet<String>>,
}

impl Guard {
    /// Le serveur `url` est-il permis ?
    pub(crate) fn host(&self, url: &str) -> Result<(), CoreError> {
        let Some(hosts) = &self.hosts else {
            return Ok(());
        };
        let found = host(url);
        let allowed = found.as_ref().is_some_and(|host| {
            hosts.iter().any(|known| match known.strip_prefix('*') {
                Some(domain) => domain.starts_with('.') && host.ends_with(domain),
                None => known == host,
            })
        });
        if allowed {
            return Ok(());
        }
        Err(CoreError::new("mcp-host-forbidden").arg(
            "host",
            found.unwrap_or_else(|| crate::history::host_of(url)),
        ))
    }

    /// `method` est-elle permise ?
    pub(crate) fn method(&self, method: &str) -> Result<(), CoreError> {
        let reads = ["GET", "HEAD", "OPTIONS"]
            .iter()
            .any(|known| method.eq_ignore_ascii_case(known));
        if reads || !self.read_only {
            return Ok(());
        }
        Err(CoreError::new("mcp-method-forbidden").arg("method", method))
    }
}

/// Hôte de l'adresse `text`, avec ou sans schéma (`localhost:3000`). `None` si ce
/// n'en est pas une, ou si deux lecteurs d'URL pourraient y voir deux hôtes.
pub fn host(text: &str) -> Option<String> {
    let text = text.trim();
    let full = if text.contains("://") {
        text.to_owned()
    } else {
        let (_, port) = text.split(['/', '?', '#']).next()?.rsplit_once(':')?;
        port.parse::<u16>().ok()?;
        format!("http://{text}")
    };
    let authority = full.split_once("://")?.1.split(['/', '?', '#']).next()?;
    if authority.contains(['\\', '@', '%']) || authority.contains(char::is_whitespace) {
        return None;
    }
    let host = crate::history::host_of(&full);
    let parsed = url::Url::parse(&full).ok()?;
    (parsed.host_str()?.eq_ignore_ascii_case(&host)).then_some(host)
}

impl std::fmt::Debug for Pipeline<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pipeline")
            .field("collection_id", &self.collection_id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Completion<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Completion")
            .field("collection_id", &self.collection_id)
            .field("item_id", &self.item_id)
            .field("run_id", &self.run_id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for CollectionExecutor<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CollectionExecutor")
            .field("run_id", &self.run_id)
            .finish_non_exhaustive()
    }
}

impl Pipeline<'_> {
    pub(crate) fn globals(&self) -> Result<Vec<GlobalVariable>, CoreError> {
        match self.collections {
            Some(collections) => collections.globals(),
            None => Ok(Vec::new()),
        }
    }

    /// Vrai si les scripts de la collection peuvent s'exécuter. Sans base globale,
    /// aucune approbation ne peut être lue.
    pub(crate) fn trusted(&self) -> bool {
        self.overrides.trust
            || self
                .collections
                .is_some_and(|c| c.is_trusted(&self.collection_id).unwrap_or(false))
    }

    /// Portées au-dessus de la collection : `UFETCH_VAR_*`, puis la ligne de
    /// commande, qui l'emporte sur une variable de même nom.
    pub(crate) fn extra_scopes(&self) -> Vec<Scope> {
        let scopes = &self.overrides.scopes;
        let mut ci = crate::variables::ci_from_env();
        if let Some(ci) = &mut ci {
            ci.vars
                .retain(|(name, _)| scopes.iter().all(|scope| scope.get(name).is_none()));
        }
        ci.into_iter().chain(scopes.iter().cloned()).collect()
    }

    /// Jar de cookies de la collection, s'il existe.
    fn jar(&self, db: Option<&LocalDb>) -> Option<CookieJar> {
        let load = |db: &LocalDb| db.cookies_load().ok().flatten();
        let json = match db {
            Some(db) => load(db),
            None => LocalDb::open(&self.tree.root().join(".ufetch").join("local.db"))
                .ok()
                .and_then(|db| load(&db)),
        };
        json.map(|json| CookieJar::from_json(&json))
    }

    /// Variables de l'environnement après une exécution : fichier, valeurs
    /// courantes, ligne de commande, puis celles des scripts (`--export-environment`).
    pub fn environment_after(
        &self,
        environment: Option<&str>,
        kept: &Kept,
    ) -> Result<(String, Vec<(String, Value)>), CoreError> {
        let mut loaded = crate::variables::load_variables_in(
            self.tree.storage(),
            "collection/_folder.yaml",
            &self.globals()?,
            self.secrets,
            &self.collection_id,
            self.extra_scopes(),
            environment,
        )?;
        kept.apply(&mut loaded);
        let mut name = loaded.active_environment.unwrap_or_default();
        let mut out: Vec<(String, Value)> = Vec::new();
        for scope in loaded.resolver.scopes() {
            if scope.kind != ScopeKind::Environment {
                continue;
            }
            if name.is_empty() {
                name.clone_from(&scope.name);
            }
            for (key, value) in &scope.vars {
                out.retain(|(known, _)| known != key);
                out.push((key.clone(), value.clone()));
            }
        }
        Ok((name, out))
    }

    /// Session du jeton enregistré sous `key` : l'auth de la requête ou du dossier
    /// qui l'a obtenu. `None` si elle a disparu ou changé depuis.
    pub fn oauth_session_of(&self, key: &str) -> Result<Option<Session>, CoreError> {
        let Some(path) = key
            .rsplit_once('/')
            .and_then(|(item, _)| self.tree.auth_path_of_id(item))
        else {
            return Ok(None);
        };
        let session = match path.strip_suffix("_folder.yaml") {
            // L'auth d'un dossier est celle d'une requête qui en hériterait.
            Some(folder) => {
                let path = format!("{folder}token.req.yaml");
                let item = crate::request::item_from_json(
                    &path,
                    &serde_json::json!({
                        "format": 1, "id": "token", "name": "token", "method": "GET",
                        "url": "", "auth": { "type": "inherit" },
                    }),
                )?;
                self.oauth_session(&path, &item)?
            }
            None => self.oauth_session(&path, &self.tree.read_request(&path)?)?,
        };
        Ok(session.filter(|session| session.key() == key))
    }

    /// Sortie réseau des requêtes et des scripts, dans les limites de l'agent.
    /// `tokens` : celle des jetons OAuth 2, un POST même là où l'on ne fait que lire.
    pub(crate) fn sender(&self, tokens: bool) -> Arc<SendFn> {
        let send = self.send.clone();
        let Some(guard) = self.overrides.guard.clone() else {
            return send;
        };
        Arc::new(move |mut request| {
            if !tokens {
                guard.method(&request.method)?;
            }
            guard.host(&request.url)?;
            if guard.hosts.is_some() {
                request.settings.follow_redirects = Some(false);
            }
            send(request)
        })
    }

    /// Envoie `prepared` et attend la réponse. Un jeton OAuth 2 refusé (401) est
    /// renouvelé et la requête renvoyée, une seule fois ; `prepared` décrit
    /// ensuite la requête réellement partie.
    pub fn exchange(&self, prepared: &mut Prepared) -> Result<Exchange, CoreError> {
        let send = self.sender(false);
        let exchange = send(prepared.resolved.clone())?;
        if exchange.meta.status == 401
            && let Some(attached) = &prepared.oauth
            && let Some((resolved, token)) = attached.renewed(self.secrets)
        {
            let exchange = send(resolved.clone())?;
            prepared.resolved = resolved;
            prepared.tail.secret_values.push(token);
            return Ok(exchange);
        }
        Ok(exchange)
    }

    /// Session OAuth 2 du brouillon `item`, sans envoi ni script (onglet Auth).
    /// `None` si son auth effective n'est pas OAuth 2.
    pub fn oauth_session(&self, path: &str, item: &Item) -> Result<Option<Session>, CoreError> {
        let effective = self.tree.effective(path, item, self.settings)?;
        let loaded = crate::variables::load_variables(
            self.tree.storage(),
            path,
            &self.globals()?,
            self.secrets,
            &self.collection_id,
            crate::variables::ci_from_env().into_iter().collect(),
        )?;
        // Seuls l'auth et le réseau comptent : une URL ou un corps incomplets
        // n'empêchent pas d'obtenir un jeton.
        let request = crate::request::EffectiveRequest {
            url: String::new(),
            headers: Vec::new(),
            params: Vec::new(),
            path_params: Vec::new(),
            body: None,
            ..effective
        };
        let rendered = crate::request::render_variables(&request, &loaded)?;
        Session::new(
            self.tree.root(),
            &self.collection_id,
            &rendered,
            self.sender(true),
        )
    }

    /// Variables vues par le fichier `path` dans ce contexte d'envoi.
    pub(crate) fn variables(
        &self,
        path: &str,
        context: &SendContext<'_>,
    ) -> Result<LoadedVariables, CoreError> {
        let mut extra: Vec<Scope> = Vec::new();
        if !context.data.is_empty() {
            let mut scope = Scope::new(ScopeKind::Data, "data");
            for (name, value) in &context.data {
                scope.vars.push((name.clone(), Value::new(value.clone())));
            }
            extra.push(scope);
        }
        extra.extend(self.extra_scopes());
        extra.extend(context.scopes.iter().cloned());
        let mut loaded = crate::variables::load_variables_in(
            self.tree.storage(),
            path,
            &self.globals()?,
            self.secrets,
            &self.collection_id,
            extra,
            context.environment.as_deref(),
        )?;
        if let Some(kept) = &context.kept {
            kept.apply(&mut loaded);
        }
        Ok(loaded)
    }

    /// Requête résolue du brouillon `item` (fichier `path`) : variables,
    /// scripts pre-request, cookies et secrets à masquer. Les bilans de
    /// scripts partent par `report`.
    pub fn prepare(
        &self,
        path: &str,
        item: &Item,
        context: &SendContext<'_>,
        report: &mut dyn FnMut(ScriptReport),
    ) -> Result<Prepared, CoreError> {
        self.prepare_with(None, path, item, context, report)
    }

    /// [`prepare`](Self::prepare) avec la base locale déjà ouverte : l'ouvrir à
    /// chaque requête d'une exécution coûte plus que l'envoi.
    fn prepare_with(
        &self,
        db: Option<&LocalDb>,
        path: &str,
        item: &Item,
        context: &SendContext<'_>,
        report: &mut dyn FnMut(ScriptReport),
    ) -> Result<Prepared, CoreError> {
        let mut effective = self.tree.effective(path, item, self.settings)?;
        let mut loaded = self.variables(path, context)?;
        let mut jar = self.jar(db);
        let mut post = None;
        let mut skip = false;
        let mut next_request = None;
        let mut outputs = Vec::new();
        if context.scripts && !ESSENTIAL {
            let set = crate::scripts::collect(self.tree.storage(), path, item)?;
            if !set.is_empty() && !self.trusted() {
                report(ScriptReport::blocked(Phase::PreRequest));
            } else if !set.is_empty() {
                let limits = crate::scripts::limits(
                    &self.settings.resolve_for(self.tree.root(), Vec::new()),
                );
                let (id, name) = identity(item);
                let info = ScriptInfo {
                    iteration: context.iteration,
                    iteration_count: context.iteration_count.max(1),
                    location: crate::scripts::location(path, &name),
                    request_name: Some(name),
                    request_id: Some(id),
                };
                let mut network = effective.network();
                network.read_secrets(&loaded);
                let mut host = crate::scripts::Host::new(
                    self.tree.root(),
                    effective.settings.clone(),
                    network,
                    self.sender(false),
                );
                if self.overrides.ephemeral {
                    host = host.without_cookies();
                }
                let changes_cookies = set.mentions("jar");
                let reads_collected = set.mentions("collected");
                let mut run = ScriptRun::new(set, limits, info, Arc::new(host));
                run.environment_name = loaded.active_environment.clone();
                run.steps = context.steps.map_or(serde_json::Value::Null, |steps| {
                    steps.steps_json(reads_collected)
                });
                run.cookies = crate::scripts::cookies_view(
                    jar.as_ref()
                        .and_then(|j| j.header_for(&effective.url))
                        .as_deref(),
                );
                if let Some(result) = run.pre(self.pool, &mut effective, &mut loaded) {
                    if context.persist_variables {
                        crate::scripts::persist(
                            self.tree.storage(),
                            self.collections,
                            &loaded,
                            &result.changes,
                        )?;
                    }
                    if let Some(kept) = &context.kept {
                        kept.keep(&result.changes);
                    }
                    if changes_cookies {
                        jar = self.jar(db);
                    }
                    skip = result.skip;
                    next_request = result.next_request.clone();
                    outputs = result.outputs.clone();
                    report(ScriptReport::from_result(Phase::PreRequest, &result));
                }
                post = Some(PostScripts {
                    run,
                    loaded: loaded.clone(),
                    persist_variables: context.persist_variables,
                    kept: context.kept.clone(),
                });
            }
        }
        let mut rendered = crate::request::render_variables(&effective, &loaded)?;
        let cookies_enabled = rendered.settings.cookie_jar.unwrap_or(true);
        if cookies_enabled
            && let Some(cookie) = jar.as_ref().and_then(|j| j.header_for(&rendered.url))
        {
            crate::request::add_cookie_header(&mut rendered, &cookie);
        }
        let session = Session::new(
            self.tree.root(),
            &self.collection_id,
            &rendered,
            self.sender(true),
        )?;
        let mut secret_values = crate::variables::secret_values(&loaded);
        secret_values.extend(context.secrets.iter().cloned());
        let (resolved, oauth) = match session {
            Some(session) if !skip => {
                let token = session.authorize(self.secrets)?;
                secret_values.push(token.clone());
                (
                    session.resolve(&token)?,
                    Some(AttachedToken { session, token }),
                )
            }
            _ => (crate::request::resolve(&rendered, self.tree.root())?, None),
        };
        Ok(Prepared {
            resolved,
            tail: Tail {
                secret_values,
                cookies_enabled,
                post,
                checks: Checks {
                    expect: crate::request::expectation(item).cloned(),
                    snapshot_path: Some(path.to_owned()),
                    update_snapshots: self.overrides.update_snapshots,
                    graphql: crate::graphql::ResponseCheck::of(item, self.tree.storage(), &loaded)?,
                    soap: crate::soap::ResponseCheck::of(item, self.tree.storage()),
                    contract: crate::contract::ResponseCheck::of(
                        self.tree,
                        path,
                        item,
                        self.settings
                            .resolve_for(self.tree.root(), Vec::new())
                            .settings
                            .contracts
                            .and_then(|c| c.fail_on_mismatch)
                            .unwrap_or(false),
                    )?,
                },
                origin: self.overrides.origin.clone(),
                ephemeral: self.overrides.ephemeral,
            },
            skip,
            next_request,
            outputs,
            oauth,
        })
    }
}

/// Identifiant et nom d'un fichier de requête.
pub fn identity(item: &Item) -> (String, String) {
    item.head()
        .map(|head| (head.id.to_owned(), head.name.to_owned()))
        .unwrap_or_default()
}

/// Fin d'un envoi : réponse reçue et ce qu'il faut pour l'archiver.
pub struct Completion<'a> {
    /// Dossier de la collection.
    pub root: &'a Path,
    /// Base locale gardée ouverte d'un envoi à l'autre : la première écriture
    /// d'une connexion coûte plusieurs millisecondes. `None` : ouverte ici.
    pub db: Option<&'a LocalDb>,
    pub collections: Option<&'a Collections>,
    pub pool: &'a ScriptPool,
    pub policy: HistoryPolicy,
    pub collection_id: &'a str,
    pub item_id: &'a str,
    /// Exécution du runner (plan 30) ; absent pour un envoi manuel.
    pub run_id: Option<&'a str>,
    pub exec_id: u32,
    pub request: &'a ResolvedRequest,
    pub meta: &'a ResponseMeta,
    pub body: &'a [u8],
    pub tail: Tail,
}

/// Résultat d'un envoi terminé.
#[derive(Debug, Default)]
pub struct Completed {
    pub tests: Vec<TestResult>,
    /// `setNextRequest` demandé par le script post-response (runner).
    pub next_request: Option<Option<String>>,
    /// `uf.output` des scripts post-response (automatisations).
    pub outputs: Vec<Output>,
    /// Ce qui reste à faire quand la suite d'une réponse interrompue sera arrivée.
    pub unfinished: Option<Tail>,
    /// Entrée de l'historique ; absente si elle n'a pas pu être écrite.
    pub history: Option<f64>,
}

/// Origines que la collection autorise au visualiseur (`ufetch.yaml > visualizer`).
fn allowed_origins(root: &std::path::Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(root.join("ufetch.yaml")) else {
        return Vec::new();
    };
    let Ok(document) = uf_store::yaml::parse(&text) else {
        return Vec::new();
    };
    let Ok(manifest) = <uf_model::collection::Manifest as uf_model::record::FromNode>::from_node(
        document.root,
        "",
    ) else {
        return Vec::new();
    };
    manifest
        .visualizer
        .map(|visualizer| visualizer.allowed_origins)
        .unwrap_or_default()
}

/// Validations sans script d'une réponse : `expect:` puis snapshot.
pub(crate) fn validations(
    root: &std::path::Path,
    checks: &Checks,
    meta: &ResponseMeta,
    body: &[u8],
) -> Vec<TestResult> {
    let mut found = Vec::new();
    if let Some(expect) = &checks.expect {
        found.extend(crate::assertion::validate_expect(expect, meta, body));
    }
    if let Some(check) = &checks.graphql {
        found.extend(check.run(body));
    }
    if let Some(check) = &checks.soap {
        found.extend(check.run(checks.expect.as_ref(), meta, body));
    }
    if let Some(check) = &checks.contract {
        found.extend(check.run(meta, body));
    }
    if let Some(path) = &checks.snapshot_path {
        let actual = crate::snapshot::response(meta, body);
        let compared = if checks.update_snapshots {
            crate::snapshot::update_at(root, path, &actual)
        } else {
            crate::snapshot::evaluate_at(root, path, &actual)
        };
        match compared {
            Ok(tests) => found.extend(tests),
            Err(error) => found.push(TestResult {
                name: "snapshot".into(),
                passed: false,
                skipped: false,
                error: Some(error.to_string()),
                line: None,
            }),
        }
    }
    found
}

/// Raison de ne pas donner le body aux scripts et aux tests (plan 82).
fn unreadable(meta: &ResponseMeta) -> Option<&'static str> {
    if meta.partial.is_some() {
        Some("response-incomplete")
    } else if meta.saved.is_some() {
        Some("response-saved-unread")
    } else if meta.size > uf_exec::MAX_WHOLE as f64 {
        Some("response-too-large")
    } else {
        None
    }
}

/// Début du body, si tout n'est pas à lire : l'historique n'en garde pas plus.
pub fn body_to_complete(store: &uf_exec::BodyStore, id: u32, meta: &ResponseMeta) -> Vec<u8> {
    let len = match unreadable(meta) {
        Some(_) => crate::history::MAX_SAVED_BODY as u64,
        None => u64::MAX,
    };
    store
        .read(id, 0, len)
        .and_then(Result::ok)
        .unwrap_or_default()
}

/// Validations `expect:`, snapshots, scripts post-response, cookies et
/// historique d'un envoi terminé. Les bilans partent par `report`.
pub fn complete(input: Completion<'_>, report: &mut dyn FnMut(ScriptReport)) -> Completed {
    let Completion {
        root,
        db,
        collections,
        pool,
        policy,
        collection_id,
        item_id,
        run_id,
        exec_id,
        request,
        meta,
        body,
        mut tail,
    } = input;
    let mut out = Completed::default();
    if ESSENTIAL {
        // Ni scripts, ni attentes, ni snapshots : rien à vérifier.
        tail.checks = Checks::default();
        tail.post = None;
    }
    let unread = unreadable(meta);
    let checked = tail.post.is_some()
        || tail.checks.expect.is_some()
        || tail.checks.snapshot_path.is_some()
        || tail.checks.contract.is_some();
    if let Some(code) = unread.filter(|_| checked) {
        report(ScriptReport {
            phase: Some(Phase::PostResponse),
            errors: vec![uf_script::ScriptFailure {
                code: code.into(),
                message: String::new(),
                origin: String::new(),
                source: None,
                line: None,
            }],
            ..ScriptReport::default()
        });
    }
    let interrupted = meta.partial.is_some();
    // Sans le body, seuls le statut, les headers et les temps se vérifient.
    let extra = match unread {
        _ if ESSENTIAL => Vec::new(),
        None => validations(root, &tail.checks, meta, body),
        Some(_) => match &tail.checks.expect {
            Some(expect) if !interrupted => crate::assertion::validate_expect(expect, meta, &[]),
            _ => Vec::new(),
        },
    };
    if !extra.is_empty() {
        report(ScriptReport {
            phase: Some(Phase::PostResponse),
            tests: extra.clone(),
            ..ScriptReport::default()
        });
        out.tests.extend(extra);
    }
    let opened = match db {
        None if !tail.ephemeral => LocalDb::open(&root.join(".ufetch").join("local.db")).ok(),
        _ => None,
    };
    let db = db.or(opened.as_ref());
    // Avant les scripts : `pm.cookies.jar()` y voit les cookies de la réponse.
    if let Some(db) = db.filter(|_| !tail.ephemeral)
        && tail.cookies_enabled
        && !meta.set_cookies.is_empty()
    {
        let mut jar = db
            .cookies_load()
            .ok()
            .flatten()
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        let values: Vec<String> = meta
            .set_cookies
            .iter()
            .map(|header| header.value.clone())
            .collect();
        jar.ingest(&meta.url, &values);
        if let Ok(json) = jar.to_json() {
            let _ = db.cookies_save(&json);
        }
    }
    if !ESSENTIAL
        && !interrupted
        && let Some(mut post) = tail.post.take()
    {
        let read = if unread.is_some() { &[][..] } else { body };
        let response = crate::scripts::response_view(meta, read);
        if let Some(result) = post.run.post(pool, response, &mut post.loaded) {
            let mut bilan = ScriptReport::from_result(Phase::PostResponse, &result);
            if let Some(visualizer) = &mut bilan.visualizer {
                visualizer.allowed_origins = allowed_origins(root);
            }
            if let Some(kept) = &post.kept {
                kept.keep(&result.changes);
            }
            if post.persist_variables
                && let Err(error) =
                    crate::scripts::persist_at(root, collections, &post.loaded, &result.changes)
            {
                bilan.errors.push(uf_script::ScriptFailure {
                    code: error.code,
                    message: String::new(),
                    origin: String::new(),
                    source: None,
                    line: None,
                });
            }
            out.tests.extend(bilan.tests.clone());
            out.next_request = result.next_request.clone();
            out.outputs = result.outputs.clone();
            report(bilan);
        }
    }
    if let Some(db) = db.filter(|_| !tail.ephemeral) {
        let record = HistoryRecord {
            exec_id,
            collection_id,
            item_id,
            request,
            meta,
            body,
            secret_values: &tail.secret_values,
            policy,
            tests: &out.tests,
            run_id,
            origin: tail.origin.as_deref(),
        };
        out.history = crate::history::record(db, &record).ok();
    }
    out.unfinished = interrupted.then_some(tail);
    out
}

/// Exécuteur du Collection Runner : un envoi complet par élément du plan.
pub struct CollectionExecutor<'a> {
    pipeline: &'a Pipeline<'a>,
    policy: HistoryPolicy,
    run_id: String,
    cancel: Arc<AtomicBool>,
    kept: Arc<Kept>,
    db: Option<LocalDb>,
}

impl<'a> CollectionExecutor<'a> {
    /// `run_id` relie les envois de cette exécution dans l'historique.
    pub fn new(pipeline: &'a Pipeline<'a>, run_id: impl Into<String>) -> Self {
        let policy = HistoryPolicy::from_resolved(
            &pipeline
                .settings
                .resolve_for(pipeline.tree.root(), Vec::new()),
        );
        Self {
            pipeline,
            policy,
            run_id: run_id.into(),
            cancel: Arc::new(AtomicBool::new(false)),
            kept: Arc::default(),
            db: LocalDb::open(&pipeline.tree.root().join(".ufetch").join("local.db")).ok(),
        }
    }

    /// Reprend un drapeau d'annulation déjà partagé avec l'appelant.
    #[must_use]
    pub fn with_cancel(mut self, cancel: Arc<AtomicBool>) -> Self {
        self.cancel = cancel;
        self
    }

    /// Drapeau d'annulation, à partager avec l'appelant.
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    fn execute(&self, item: &PlanItem, context: &ItemContext) -> Result<ItemOutcome, CoreError> {
        let path = item.id.clone();
        let file = if item.request.is_null() {
            self.pipeline.tree.read_request(&path)?
        } else {
            crate::request::item_from_json(&path, &item.request)?
        };
        let send_context = SendContext {
            iteration: context.iteration,
            iteration_count: context.iteration_count,
            data: context.data.0.clone().into_iter().collect(),
            environment: context.environment.clone(),
            scripts: true,
            persist_variables: context.persist_variables,
            kept: (!context.persist_variables).then(|| self.kept.clone()),
            ..SendContext::default()
        };
        let mut tests: Vec<TestResult> = Vec::new();
        let mut failure = None;
        let mut collect = |report: ScriptReport| {
            if failure.is_none() {
                failure = report.failure();
            }
            tests.extend(report.tests);
        };
        if crate::realtime::is_session(&file) {
            let played = crate::realtime_run::play(
                self.pipeline,
                &path,
                &file,
                &send_context,
                self.policy,
                &crate::realtime_run::Until::default(),
                &|| self.cancel.load(Ordering::Relaxed),
                &mut collect,
            )?;
            return Ok(ItemOutcome {
                tests: tests.into_iter().map(runner_test).collect(),
                error: failure.or(played.error),
                status: Some(played.exchange.meta.status),
                duration_ms: Some(played.duration_ms),
                ..ItemOutcome::default()
            });
        }
        let mut prepared = self.pipeline.prepare_with(
            self.db.as_ref(),
            &path,
            &file,
            &send_context,
            &mut collect,
        )?;
        if prepared.skip {
            return Ok(ItemOutcome {
                tests: tests.into_iter().map(runner_test).collect(),
                skip: true,
                next_request: prepared.next_request,
                error: failure,
                ..ItemOutcome::default()
            });
        }
        let (item_id, _) = identity(&file);
        let exchange = self.pipeline.exchange(&mut prepared)?;
        let completed = complete(
            Completion {
                root: self.pipeline.tree.root(),
                db: self.db.as_ref(),
                collections: self.pipeline.collections,
                pool: self.pipeline.pool,
                policy: self.policy,
                collection_id: &self.pipeline.collection_id,
                item_id: &item_id,
                run_id: Some(&self.run_id),
                exec_id: 0,
                request: &prepared.resolved,
                meta: &exchange.meta,
                body: &exchange.body,
                tail: prepared.tail,
            },
            &mut collect,
        );
        Ok(ItemOutcome {
            tests: tests.into_iter().map(runner_test).collect(),
            skip: false,
            next_request: completed.next_request.or(prepared.next_request),
            error: failure,
            status: Some(exchange.meta.status),
            duration_ms: Some(exchange.meta.timings.total),
        })
    }
}

/// Envoi isolé terminé.
#[derive(Debug, Default)]
pub struct Sent {
    /// `None` : un script a annulé l'envoi.
    pub exchange: Option<Exchange>,
    pub tests: Vec<TestResult>,
    pub logs: Vec<LogEntry>,
    /// Premier échec d'un script.
    pub failure: Option<CoreError>,
    /// Valeurs à masquer dans tout ce qui est montré.
    pub secrets: Vec<String>,
    /// Entrée de l'historique.
    pub history: Option<f64>,
}

/// Envoie `item` de bout en bout : scripts, validations, cookies et historique. Une
/// session temps réel est jouée jusqu'à `until`.
pub fn send_item(
    pipeline: &Pipeline<'_>,
    path: &str,
    item: &Item,
    context: &SendContext<'_>,
    policy: HistoryPolicy,
    until: &crate::realtime_run::Until,
    cancelled: &dyn Fn() -> bool,
) -> Result<Sent, CoreError> {
    let mut sent = Sent::default();
    let (mut tests, mut logs, mut failure) = (Vec::new(), Vec::new(), None);
    let mut collect = |report: ScriptReport| {
        if failure.is_none() {
            failure = report.failure();
        }
        tests.extend(report.tests);
        logs.extend(report.logs);
    };
    if crate::realtime::is_session(item) {
        let played = crate::realtime_run::play(
            pipeline,
            path,
            item,
            context,
            policy,
            until,
            cancelled,
            &mut collect,
        )?;
        if let Some(error) = played.error {
            return Err(error);
        }
        sent.secrets = played.secrets;
        sent.exchange = Some(played.exchange);
    } else {
        let mut prepared = pipeline.prepare(path, item, context, &mut collect)?;
        if !prepared.skip {
            let exchange = pipeline.exchange(&mut prepared)?;
            sent.secrets.clone_from(&prepared.tail.secret_values);
            let (item_id, _) = identity(item);
            let completed = complete(
                Completion {
                    root: pipeline.tree.root(),
                    db: None,
                    collections: pipeline.collections,
                    pool: pipeline.pool,
                    policy,
                    collection_id: &pipeline.collection_id,
                    item_id: &item_id,
                    run_id: None,
                    exec_id: 0,
                    request: &prepared.resolved,
                    meta: &exchange.meta,
                    body: &exchange.body,
                    tail: prepared.tail,
                },
                &mut collect,
            );
            sent.history = completed.history;
            sent.exchange = Some(exchange);
        }
    }
    Ok(Sent {
        tests,
        logs,
        failure,
        ..sent
    })
}

pub(crate) fn runner_test(test: TestResult) -> RunnerTest {
    RunnerTest {
        name: test.name,
        passed: test.passed,
        skipped: test.skipped,
        error: test.error,
    }
}

impl uf_runner::Executor for CollectionExecutor<'_> {
    fn run(&self, item: &PlanItem, context: &ItemContext) -> ItemOutcome {
        match self.execute(item, context) {
            Ok(outcome) => outcome,
            Err(error) => ItemOutcome {
                error: Some(error),
                ..ItemOutcome::default()
            },
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Jeu de données d'une exécution, déjà lu (CSV ou JSON).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunData {
    /// `csv` ou `json`.
    pub format: String,
    /// Nom du fichier, pour l'affichage.
    pub name: String,
    pub text: String,
}

impl RunData {
    fn parse(&self) -> Result<DataSet, CoreError> {
        let parsed = match self.format.as_str() {
            "csv" => DataSet::csv(&self.text),
            "json" => DataSet::json(&self.text),
            other => {
                return Err(CoreError::new("run-data-format").arg("format", other.to_owned()));
            }
        };
        parsed.map_err(|message| CoreError::new("run-data-invalid").arg("message", message))
    }
}

/// Demande d'exécution de l'UI ou du CLI : chemins des requêtes et contrôles.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunRequest {
    /// Chemins des fichiers de requête, dans l'ordre d'exécution.
    pub items: Vec<String>,
    pub iterations: u32,
    pub data: Option<RunData>,
    pub delay_ms: u32,
    /// Écrire les modifications de variables des scripts à la fin.
    pub persist_variables: bool,
    /// Arrêt au premier échec.
    pub bail: bool,
    /// Environnement imposé (identifiant ou nom).
    pub environment: Option<String>,
}

/// Plan d'exécution d'après une demande et la collection ouverte.
pub fn build_plan(tree: &Tree, request: &RunRequest) -> Result<RunPlan, CoreError> {
    if request.items.is_empty() {
        return Err(CoreError::new("run-plan-empty"));
    }
    Ok(RunPlan {
        items: plan_items(tree, &request.items)?,
        iterations: request.iterations.max(1),
        data: request.data.as_ref().map(RunData::parse).transpose()?,
        delay_ms: u64::from(request.delay_ms),
        persist_variables: request.persist_variables,
        bail: request.bail,
        environment: request.environment.clone(),
    })
}

/// Rapport d'exécution dans un format de sortie (`cli`, `json`, `junit`, `html`).
pub fn format_report(
    report: &RunReport,
    format: &str,
    words: &dyn report::Words,
) -> Result<String, CoreError> {
    match format {
        "cli" => Ok(report::cli(report, words)),
        "json" => report::json(report)
            .map_err(|message| CoreError::new("run-report-failed").arg("message", message)),
        "junit" => Ok(report::junit(report, words)),
        "html" => Ok(report::html(report, words)),
        other => Err(CoreError::new("run-report-format").arg("format", other.to_owned())),
    }
}

/// Éléments du plan d'après les chemins des fichiers de la collection ouverte.
pub fn plan_items(tree: &Tree, paths: &[String]) -> Result<Vec<PlanItem>, CoreError> {
    paths
        .iter()
        .map(|path| {
            let item = tree.read_request(path)?;
            let (_, name) = identity(&item);
            Ok(PlanItem {
                id: path.clone(),
                name,
                request: serde_json::Value::Null,
            })
        })
        .collect()
}

/// Exécute `plan` avec un envoi complet par élément (plan 30). Sans persistance,
/// les variables des scripts durent le temps de l'exécution, dans `kept`.
pub fn run(
    pipeline: &Pipeline<'_>,
    plan: &RunPlan,
    run_id: &str,
    cancel: Arc<AtomicBool>,
    kept: Arc<Kept>,
    on_event: impl FnMut(&RunEvent),
) -> RunReport {
    let mut executor = CollectionExecutor::new(pipeline, run_id).with_cancel(cancel);
    executor.kept = kept;
    uf_runner::run(plan, &executor, on_event)
}
