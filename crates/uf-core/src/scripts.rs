//! Scripts d'un envoi (plan 26) : collecte collection → dossiers → requête,
//! vues de la requête et de la réponse pour le sandbox, application et
//! enregistrement des modifications (valeurs courantes, jamais les fichiers).
//!
//! Aucun script ne s'exécute pour une collection non approuvée.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use uf_db::LocalDb;
use uf_exec::cookies::CookieJar;
use uf_exec::{FormPart, Header, PartValue, RequestBody, ResolvedRequest, ResponseMeta};
use uf_model::CoreError;
use uf_model::collection::{Body, BodyType, FieldType, FormField, KeyValue, Scripts};
use uf_model::settings::RequestDefaults;
use uf_script::{
    Dialect, Limits, LogEntry, Phase, Scopes, ScriptBody, ScriptCookie, ScriptFailure,
    ScriptFormField, ScriptHost, ScriptPair, ScriptRequest, ScriptResponse, ScriptResult,
    ScriptSource, SendRequest, SendResponse, SentRequest, TestResult, VarChange,
};
use uf_store::file::Item;
use uf_store::storage::Storage;
use uf_vars::{Scope, ScopeKind, Value};

use crate::request::{EffectiveRequest, Network};
use crate::send::Exchange;
use crate::settings::Resolved;
use crate::variables::LoadedVariables;

/// Scripts d'un envoi, dans l'ordre d'exécution de Postman.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptSet {
    pub dialect: Dialect,
    pub pre: Vec<ScriptSource>,
    pub post: Vec<ScriptSource>,
}

impl ScriptSet {
    pub fn is_empty(&self) -> bool {
        self.pre.is_empty() && self.post.is_empty()
    }

    pub fn mentions(&self, word: &str) -> bool {
        let mut sources = self.pre.iter().chain(&self.post);
        sources.any(|source| source.code.contains(word))
    }
}

/// Scripts du fichier `path` (contenu `item`) et de ses dossiers. Le dialecte
/// est celui du script le plus proche qui en déclare un.
pub fn collect(storage: &dyn Storage, path: &str, item: &Item) -> Result<ScriptSet, CoreError> {
    let mut set = ScriptSet::default();
    let mut dialect = None;
    let mut add = |origin: &str, scripts: Option<&Scripts>| {
        let Some(scripts) = scripts else { return };
        if let Some(name) = &scripts.dialect {
            dialect = Some(name.clone());
        }
        let push = |list: &mut Vec<ScriptSource>, code: &Option<String>| {
            if let Some(code) = code.as_ref().filter(|c| !c.trim().is_empty()) {
                list.push(ScriptSource {
                    origin: origin.to_owned(),
                    code: code.clone(),
                });
            }
        };
        push(&mut set.pre, &scripts.pre_request);
        push(&mut set.post, &scripts.post_response);
    };
    for (folder_path, folder) in crate::request::folder_chain(storage, path)? {
        add(&folder_path, folder.scripts.as_ref());
    }
    let own = match item {
        Item::Request(request) => request.scripts.as_ref(),
        Item::Graphql(gql) => gql.scripts.as_ref(),
        Item::Soap(soap) => soap.scripts.as_ref(),
        _ => None,
    };
    add(path, own);
    set.dialect = Dialect::parse(dialect.as_deref());
    Ok(set)
}

/// Limites d'exécution d'après les paramètres (`scripts.timeoutMs`, `scripts.memoryMb`).
pub fn limits(resolved: &Resolved) -> Limits {
    let fallback = Limits::default();
    let Some(scripts) = &resolved.settings.scripts else {
        return fallback;
    };
    Limits {
        timeout: scripts
            .timeout_ms
            .map_or(fallback.timeout, std::time::Duration::from_millis),
        memory: scripts
            .memory_mb
            .map_or(fallback.memory, |mb| mb as usize * 1024 * 1024),
    }
}

/// Portée des références `{{steps.…}}` et `{{inputs.…}}` d'une automatisation.
pub const STEPS_SCOPE: &str = "steps";

/// Portée des variables `with` d'une étape.
pub const WITH_SCOPE: &str = "with";

/// Variables vues par les scripts, par portée.
pub fn scopes(loaded: &LoadedVariables) -> Scopes {
    let mut out = Scopes::default();
    for scope in loaded.resolver.scopes() {
        // Les scripts lisent les sorties d'étapes par `uf.steps`.
        if scope.name == STEPS_SCOPE {
            continue;
        }
        let target = match scope.kind {
            ScopeKind::Global => &mut out.global,
            ScopeKind::Collection => &mut out.collection,
            ScopeKind::Environment => &mut out.environment,
            ScopeKind::Data => &mut out.data,
            ScopeKind::Local => &mut out.local,
            ScopeKind::Dynamic => continue,
        };
        for (name, value) in &scope.vars {
            // Une valeur `with` cite des étapes que les scripts ne savent pas lire.
            let text = (scope.name == WITH_SCOPE)
                .then(|| loaded.resolver.render(&value.text).ok())
                .flatten()
                .map_or_else(|| value.text.clone(), |rendered| rendered.text);
            match target.iter_mut().find(|(n, _)| n == name) {
                Some(entry) => entry.1 = text,
                None => target.push((name.clone(), text)),
            }
        }
    }
    out
}

fn kind_of(scope: &str) -> Option<ScopeKind> {
    Some(match scope {
        "global" => ScopeKind::Global,
        "collection" => ScopeKind::Collection,
        "environment" => ScopeKind::Environment,
        "local" => ScopeKind::Local,
        _ => return None,
    })
}

/// Nom de la portée des variables locales des scripts (`pm.variables.set`).
const LOCALS: &str = "pm.variables";

/// Applique au résolveur les modifications d'un script et ses variables
/// locales, pour la suite de l'envoi (rendu des templates, phase suivante).
pub fn apply_to(loaded: &mut LoadedVariables, changes: &[VarChange], locals: &[(String, String)]) {
    let mut scopes: Vec<Scope> = loaded.resolver.scopes().to_vec();
    for change in changes {
        let Some(kind) = kind_of(&change.scope) else {
            continue;
        };
        // Une variable d'environnement sans environnement actif n'existe pas.
        if kind == ScopeKind::Environment
            && !scopes.iter().any(|s| s.kind == ScopeKind::Environment)
        {
            continue;
        }
        let owner = scopes
            .iter_mut()
            .rev()
            .find(|s| s.kind == kind && s.get(&change.name).is_some());
        match (owner, &change.value) {
            (Some(scope), Some(value)) => {
                for entry in scope.vars.iter_mut().filter(|(n, _)| n == &change.name) {
                    entry.1 = Value {
                        text: value.clone(),
                        secret: entry.1.secret,
                    };
                }
            }
            (Some(scope), None) => scope.vars.retain(|(n, _)| n != &change.name),
            (None, Some(value)) => match scopes.iter_mut().rev().find(|s| s.kind == kind) {
                Some(scope) => scope
                    .vars
                    .push((change.name.clone(), Value::new(value.clone()))),
                None => scopes.push(
                    Scope::new(kind, change.scope.clone()).with(change.name.clone(), value.clone()),
                ),
            },
            (None, None) => {}
        }
    }
    // Les surcharges CI (`ScopeKind::Local` aussi) restent ; seule la portée
    // des variables locales des scripts est remplacée.
    scopes.retain(|s| !(s.kind == ScopeKind::Local && s.name == LOCALS));
    if !locals.is_empty() {
        let mut local = Scope::new(ScopeKind::Local, LOCALS);
        local.vars = locals
            .iter()
            .map(|(n, v)| (n.clone(), Value::new(v.clone())))
            .collect();
        scopes.push(local);
    }
    loaded.resolver = loaded.resolver.with_scopes(scopes);
}

/// Enregistre les modifications d'un script en valeurs courantes : surcharges
/// de la collection (`.ufetch/`, ignoré par git) et variables globales. Les
/// fichiers d'environnement et de collection ne sont jamais réécrits.
pub fn persist(
    storage: &dyn Storage,
    globals: Option<&crate::collections::Collections>,
    loaded: &LoadedVariables,
    changes: &[VarChange],
) -> Result<(), CoreError> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut overrides = crate::variables::read_overrides(storage)?;
    let mut dirty = false;
    for change in changes {
        match change.scope.as_str() {
            "environment" => {
                let Some(env) = &loaded.active_environment_id else {
                    continue;
                };
                let vars = overrides.environments.entry(env.clone()).or_default();
                match &change.value {
                    Some(value) => {
                        vars.insert(change.name.clone(), value.clone());
                    }
                    None => {
                        vars.remove(&change.name);
                    }
                }
                if vars.is_empty() {
                    overrides.environments.remove(env);
                }
                dirty = true;
            }
            "collection" => {
                match &change.value {
                    Some(value) => {
                        overrides
                            .collection
                            .insert(change.name.clone(), value.clone());
                    }
                    None => {
                        overrides.collection.remove(&change.name);
                    }
                }
                dirty = true;
            }
            "global" => {
                let Some(db) = globals else { continue };
                match &change.value {
                    Some(value) => {
                        let secret = db
                            .globals()?
                            .iter()
                            .any(|g| g.name == change.name && g.secret);
                        db.set_global(&change.name, value, secret)?;
                    }
                    None => db.delete_global(&change.name)?,
                }
            }
            _ => {}
        }
    }
    if dirty {
        crate::variables::write_overrides(storage, &overrides)?;
    }
    Ok(())
}

/// [`persist`] pour la collection du dossier `root`.
pub fn persist_at(
    root: &Path,
    globals: Option<&crate::collections::Collections>,
    loaded: &LoadedVariables,
    changes: &[VarChange],
) -> Result<(), CoreError> {
    persist(
        &uf_store::storage::FsStorage::new(root),
        globals,
        loaded,
        changes,
    )
}

fn pair(kv: &KeyValue) -> ScriptPair {
    ScriptPair {
        key: kv.name.clone(),
        value: kv.value.clone().unwrap_or_default(),
        disabled: !kv.enabled,
    }
}

fn key_value(pair: &ScriptPair) -> KeyValue {
    KeyValue {
        name: pair.key.clone(),
        value: Some(pair.value.clone()),
        enabled: !pair.disabled,
        description: None,
        extra: Default::default(),
    }
}

fn is_raw(kind: BodyType) -> bool {
    matches!(
        kind,
        BodyType::Json | BodyType::Xml | BodyType::Text | BodyType::Html | BodyType::Javascript
    )
}

fn body_view(body: &Body) -> Option<ScriptBody> {
    let mut view = ScriptBody::default();
    match body.kind {
        BodyType::None => return None,
        kind if is_raw(kind) => {
            view.mode = Some("raw".into());
            view.raw = Some(body.content.clone().unwrap_or_default());
        }
        BodyType::Urlencoded => {
            view.mode = Some("urlencoded".into());
            view.urlencoded = body
                .fields
                .iter()
                .map(|f| ScriptPair {
                    key: f.name.clone(),
                    value: f.value.clone().unwrap_or_default(),
                    disabled: !f.enabled,
                })
                .collect();
        }
        BodyType::Form => {
            view.mode = Some("formdata".into());
            view.formdata = body
                .fields
                .iter()
                .map(|f| ScriptFormField {
                    key: f.name.clone(),
                    value: f.value.clone().unwrap_or_default(),
                    kind: Some(match f.kind {
                        Some(FieldType::File) => "file".into(),
                        _ => "text".into(),
                    }),
                    src: f.src.clone(),
                    disabled: !f.enabled,
                })
                .collect();
        }
        _ => view.mode = Some("file".into()),
    }
    Some(view)
}

/// Requête vue par un script : URL avec ses paramètres, headers actifs, body.
pub fn request_view(request: &EffectiveRequest, id: &str, name: &str) -> ScriptRequest {
    ScriptRequest {
        id: Some(id.to_owned()),
        name: Some(name.to_owned()),
        url: crate::request::apply_query_params(&request.url, &request.params),
        method: request.method.clone(),
        header: request.headers.iter().map(pair).collect(),
        body: request.body.as_ref().and_then(body_view),
    }
}

/// Reporte sur la requête effective ce qu'un script pre-request a modifié.
pub fn apply_request(
    request: &mut EffectiveRequest,
    before: &ScriptRequest,
    after: &ScriptRequest,
) {
    if before == after {
        return;
    }
    request.method = after.method.trim().to_uppercase();
    if after.url != before.url {
        request.url = after.url.clone();
        request.params.clear();
    }
    if after.header != before.header {
        request.headers = after
            .header
            .iter()
            .filter(|h| !h.disabled && !h.key.is_empty())
            .map(key_value)
            .collect();
    }
    if after.body == before.body {
        return;
    }
    let Some(edited) = &after.body else { return };
    match edited.mode.as_deref() {
        Some("raw") => {
            let content = edited.raw.clone().unwrap_or_default();
            match request.body.as_mut().filter(|b| is_raw(b.kind)) {
                Some(body) => body.content = Some(content),
                None => {
                    let kind = if serde_json::from_str::<serde_json::Value>(&content).is_ok() {
                        BodyType::Json
                    } else {
                        BodyType::Text
                    };
                    request.body = Some(Body {
                        kind,
                        content: Some(content),
                        src: None,
                        fields: Vec::new(),
                        extra: Default::default(),
                    });
                }
            }
        }
        Some("urlencoded") => {
            request.body = Some(Body {
                kind: BodyType::Urlencoded,
                content: None,
                src: None,
                fields: edited
                    .urlencoded
                    .iter()
                    .map(|p| FormField {
                        name: p.key.clone(),
                        kind: None,
                        value: Some(p.value.clone()),
                        src: None,
                        content_type: None,
                        enabled: !p.disabled,
                        extra: Default::default(),
                    })
                    .collect(),
                extra: Default::default(),
            });
        }
        Some("formdata") => {
            request.body = Some(Body {
                kind: BodyType::Form,
                content: None,
                src: None,
                fields: edited
                    .formdata
                    .iter()
                    .map(|f| FormField {
                        name: f.key.clone(),
                        kind: Some(if f.kind.as_deref() == Some("file") {
                            FieldType::File
                        } else {
                            FieldType::Text
                        }),
                        value: Some(f.value.clone()),
                        src: f.src.clone(),
                        content_type: None,
                        enabled: !f.disabled,
                        extra: Default::default(),
                    })
                    .collect(),
                extra: Default::default(),
            });
        }
        _ => {}
    }
}

/// Réponse vue par un script post-response.
pub fn response_view(meta: &ResponseMeta, body: &[u8]) -> ScriptResponse {
    ScriptResponse {
        code: meta.status,
        status: meta.reason.clone(),
        headers: meta
            .headers
            .iter()
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect(),
        body: String::from_utf8_lossy(body).into_owned(),
        body_base64: None,
        response_time: meta.timings.total,
        response_size: meta.size as u64,
    }
}

/// Cookies d'un header `Cookie` (`a=1; b=2`), pour `pm.cookies`.
pub fn cookies_view(header: Option<&str>) -> Vec<ScriptCookie> {
    header
        .unwrap_or_default()
        .split(';')
        .filter_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            Some(ScriptCookie {
                name: name.to_owned(),
                value: value.to_owned(),
                domain: None,
                path: None,
            })
        })
        .collect()
}

/// `pm.execution.location` : dossiers puis nom de la requête.
pub fn location(path: &str, name: &str) -> Vec<String> {
    let mut parts: Vec<String> = path.split('/').skip(1).map(str::to_owned).collect();
    parts.pop();
    parts.push(name.to_owned());
    parts
}

/// Envoi d'une requête `pm.sendRequest` par le moteur de l'application.
pub type SendFn = dyn Fn(ResolvedRequest) -> Result<Exchange, CoreError> + Send + Sync;

/// Hôte des scripts : `pm.sendRequest` (seule sortie réseau) et `pm.require`
/// d'une bibliothèque de la collection (`scripts/<chemin>.js`).
pub struct Host {
    root: PathBuf,
    defaults: RequestDefaults,
    network: Network,
    send: std::sync::Arc<SendFn>,
    keeps_cookies: bool,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl Host {
    /// `root` : dossier de la collection ; `defaults` et `network` : ceux de la
    /// requête en cours, repris par `pm.sendRequest`.
    pub fn new(
        root: &Path,
        defaults: RequestDefaults,
        network: Network,
        send: std::sync::Arc<SendFn>,
    ) -> Self {
        Self {
            root: root.to_path_buf(),
            defaults,
            network,
            send,
            keeps_cookies: true,
        }
    }

    /// Test de charge : rien n'est écrit, `pm.cookies.jar()` est refusé.
    pub fn without_cookies(mut self) -> Self {
        self.keeps_cookies = false;
        self
    }
}

impl ScriptHost for Host {
    fn send(&self, request: &SendRequest) -> Result<SendResponse, String> {
        let body = if !request.form.is_empty() {
            RequestBody::Form(
                request
                    .form
                    .iter()
                    .map(|(name, value)| FormPart {
                        name: name.clone(),
                        value: PartValue::Text(value.clone()),
                        content_type: None,
                    })
                    .collect(),
            )
        } else {
            request
                .body
                .clone()
                .map_or(RequestBody::None, |b| RequestBody::Bytes(b.into_bytes()))
        };
        let mut resolved = ResolvedRequest {
            method: request.method.trim().to_uppercase(),
            url: crate::request::encode_url(&request.url),
            headers: request
                .headers
                .iter()
                .map(|(name, value)| Header::new(name.clone(), value.clone()))
                .collect(),
            body,
            settings: self.defaults.clone(),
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
        self.network
            .apply(&mut resolved, &self.root)
            .map_err(|error| error.code)?;
        (self.send)(resolved)
            .map(|exchange| response_view(&exchange.meta, &exchange.body))
            .map_err(|error| error.code)
    }

    fn cookies(&self, call: &serde_json::Value) -> Result<serde_json::Value, String> {
        if !self.keeps_cookies {
            return Err("pm.cookies.jar() is not available in a load test".into());
        }
        let text = |name: &str| call[name].as_str().unwrap_or_default();
        let url = text("url");
        let db = LocalDb::open(&self.root.join(".ufetch").join("local.db"))
            .map_err(|error| error.code)?;
        let mut jar = db
            .cookies_load()
            .map_err(|error| error.code)?
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        match text("op") {
            "list" => {
                return serde_json::to_value(jar.matching(url)).map_err(|e| e.to_string());
            }
            "set" => {
                if jar.ingest(url, &[text("header").to_owned()]) == 0 {
                    return Err(format!("cookie refused for {url}"));
                }
            }
            "unset" => {
                for cookie in jar.matching(url) {
                    if call["name"].is_null() || cookie.name == text("name") {
                        jar.delete(&cookie.domain, &cookie.path, &cookie.name);
                    }
                }
            }
            op => return Err(format!("unknown cookie operation: {op}")),
        }
        let json = jar.to_json().map_err(|error| error.code)?;
        db.cookies_save(&json).map_err(|error| error.code)?;
        Ok(serde_json::Value::Null)
    }

    fn local_library(&self, path: &str) -> Option<String> {
        let relative = Path::new(path.trim_start_matches("./"));
        let inside = relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !inside {
            return None;
        }
        let mut file = self.root.join("scripts").join(relative);
        if file.extension().is_none() {
            file.set_extension("js");
        }
        // Un lien symbolique ne sort pas non plus de la collection.
        (crate::output::location(&self.root, &file).ok()? == crate::output::Location::Inside)
            .then(|| std::fs::read_to_string(file).ok())?
    }
}

/// Exécution des deux phases d'un envoi : pre-request (modifie la requête et
/// les variables), puis post-response. Les modifications de variables sont
/// appliquées au résolveur ; [`persist`] les enregistre.
pub struct ScriptRun {
    pub set: ScriptSet,
    pub limits: Limits,
    pub info: uf_script::ScriptInfo,
    pub cookies: Vec<ScriptCookie>,
    pub environment_name: Option<String>,
    pub host: std::sync::Arc<dyn ScriptHost>,
    /// `uf.steps` (automatisations).
    pub steps: serde_json::Value,
    /// Requête telle que vue après le pre-request (`pm.request` des tests).
    request: Option<ScriptRequest>,
}

impl std::fmt::Debug for ScriptRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptRun")
            .field("set", &self.set)
            .finish_non_exhaustive()
    }
}

impl ScriptRun {
    pub fn new(
        set: ScriptSet,
        limits: Limits,
        info: uf_script::ScriptInfo,
        host: std::sync::Arc<dyn ScriptHost>,
    ) -> Self {
        Self {
            set,
            limits,
            info,
            cookies: Vec::new(),
            environment_name: None,
            host,
            steps: serde_json::Value::Null,
            request: None,
        }
    }

    fn job(
        &self,
        phase: Phase,
        sources: Vec<ScriptSource>,
        context: uf_script::ScriptContext,
    ) -> uf_script::ScriptJob {
        uf_script::ScriptJob {
            phase,
            dialect: self.set.dialect,
            sources,
            context,
            limits: self.limits,
        }
    }

    /// Scripts pre-request ; rien si la requête n'en a pas (le pool n'est pas sollicité).
    pub fn pre(
        &mut self,
        pool: &uf_script::ScriptPool,
        request: &mut EffectiveRequest,
        loaded: &mut LoadedVariables,
    ) -> Option<ScriptResult> {
        let id = self.info.request_id.clone().unwrap_or_default();
        let name = self.info.request_name.clone().unwrap_or_default();
        let before = request_view(request, &id, &name);
        if self.set.pre.is_empty() {
            self.request = Some(before);
            return None;
        }
        let context = uf_script::ScriptContext {
            variables: scopes(loaded),
            environment_name: self.environment_name.clone(),
            request: before.clone(),
            response: None,
            cookies: self.cookies.clone(),
            info: self.info.clone(),
            steps: self.steps.clone(),
            realtime: serde_json::Value::Null,
        };
        let job = self.job(Phase::PreRequest, self.set.pre.clone(), context);
        let result = pool.run(job, self.host.clone());
        if let Some(after) = &result.request {
            apply_request(request, &before, after);
        }
        apply_to(loaded, &result.changes, &result.locals);
        self.request = Some(result.request.clone().unwrap_or(before));
        Some(result)
    }

    /// Scripts post-response, avec la réponse reçue.
    pub fn post(
        &mut self,
        pool: &uf_script::ScriptPool,
        response: ScriptResponse,
        loaded: &mut LoadedVariables,
    ) -> Option<ScriptResult> {
        if self.set.post.is_empty() {
            return None;
        }
        let context = uf_script::ScriptContext {
            variables: scopes(loaded),
            environment_name: self.environment_name.clone(),
            request: self.request.clone().unwrap_or_default(),
            response: Some(response),
            cookies: self.cookies.clone(),
            info: self.info.clone(),
            steps: self.steps.clone(),
            realtime: serde_json::Value::Null,
        };
        let job = self.job(Phase::PostResponse, self.set.post.clone(), context);
        let result = pool.run(job, self.host.clone());
        apply_to(loaded, &result.changes, &result.locals);
        Some(result)
    }
}

pub(crate) fn script_error(failure: &ScriptFailure) -> CoreError {
    CoreError::new("automation-script-failed")
        .arg("message", failure.message.as_str())
        .arg("origin", failure.origin.as_str())
}

/// Bilan d'une phase de scripts, pour l'UI (onglet Tests, console).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptReport {
    pub phase: Option<Phase>,
    pub tests: Vec<TestResult>,
    pub logs: Vec<LogEntry>,
    pub errors: Vec<ScriptFailure>,
    pub sent: Vec<SentRequest>,
    /// `pm.execution.skipRequest()` : la requête n'est pas partie.
    pub skipped: bool,
    /// Scripts présents mais ignorés : collection non approuvée.
    pub blocked: bool,
    /// `pm.visualizer.set(template, data)` de la phase post-response (plan 59).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visualizer: Option<uf_script::Visualizer>,
}

impl ScriptReport {
    pub fn from_result(phase: Phase, result: &ScriptResult) -> Self {
        Self {
            phase: Some(phase),
            tests: result.tests.clone(),
            logs: result.logs.clone(),
            errors: result.errors.clone(),
            sent: result.sent.clone(),
            skipped: result.skip,
            blocked: false,
            visualizer: result.visualizer.clone(),
        }
    }

    /// Ce qui fait échouer un envoi du runner ou d'une automatisation : scripts
    /// non autorisés, ou exception hors de `pm.test`.
    pub fn failure(&self) -> Option<CoreError> {
        if self.blocked {
            return Some(CoreError::new("automation-scripts-blocked"));
        }
        self.errors.first().map(script_error)
    }

    /// Scripts ignorés faute d'approbation.
    pub fn blocked(phase: Phase) -> Self {
        Self {
            phase: Some(phase),
            blocked: true,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_store::storage::MemStorage;

    fn store() -> MemStorage {
        let s = MemStorage::default();
        s.write(
            "collection/_folder.yaml",
            b"format: 1\nid: root\nscripts:\n  preRequest: pm.variables.set('a', 1)\n",
        )
        .unwrap();
        s.write(
            "collection/shop/_folder.yaml",
            b"format: 1\nid: shop\nscripts:\n  postResponse: pm.test('x', () => {})\n  dialect: bru\n",
        )
        .unwrap();
        s
    }

    #[test]
    fn collects_scripts_from_the_root_down() {
        let s = store();
        s.write(
            "collection/shop/get.req.yaml",
            b"format: 1\nid: r\nname: Get\nmethod: GET\nurl: https://x.test\nscripts:\n  preRequest: console.log(1)\n",
        )
        .unwrap();
        let item = uf_store::collection::read_file(&s, "collection/shop/get.req.yaml")
            .unwrap()
            .item;
        let set = collect(&s, "collection/shop/get.req.yaml", &item).unwrap();
        assert_eq!(set.dialect, Dialect::Bru);
        let origins: Vec<_> = set.pre.iter().map(|s| s.origin.as_str()).collect();
        assert_eq!(
            origins,
            vec!["collection/_folder.yaml", "collection/shop/get.req.yaml"]
        );
        assert_eq!(set.post.len(), 1);
    }

    #[test]
    fn changes_update_the_resolver() {
        let mut loaded = LoadedVariables {
            resolver: uf_vars::Resolver::new(vec![
                Scope::new(ScopeKind::Environment, "Dev").with("token", "old"),
            ]),
            active_environment: Some("Dev".into()),
            active_environment_id: Some("dev".into()),
            missing_secrets: Vec::new(),
        };
        apply_to(
            &mut loaded,
            &[
                VarChange {
                    scope: "environment".into(),
                    name: "token".into(),
                    value: Some("new".into()),
                },
                VarChange {
                    scope: "global".into(),
                    name: "g".into(),
                    value: Some("1".into()),
                },
            ],
            &[("local".into(), "l".into())],
        );
        let view = scopes(&loaded);
        assert_eq!(view.environment, vec![("token".into(), "new".into())]);
        assert_eq!(view.global, vec![("g".into(), "1".into())]);
        assert_eq!(view.local, vec![("local".into(), "l".into())]);
    }

    #[test]
    fn local_libraries_stay_in_the_collection() {
        let dir = std::env::temp_dir().join(format!("uf-scripts-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("scripts/lib")).unwrap();
        std::fs::write(dir.join("scripts/lib/x.js"), "module.exports = 1;").unwrap();
        let host = Host::new(
            &dir,
            {
                use uf_model::record::FromNode;
                let empty = uf_model::node::Node::Map(uf_model::node::Map::new());
                RequestDefaults::from_node(empty, "").unwrap()
            },
            Network::default(),
            std::sync::Arc::new(|_| Err(CoreError::new("offline"))),
        );
        assert_eq!(
            host.local_library("lib/x").as_deref(),
            Some("module.exports = 1;")
        );
        assert_eq!(host.local_library("../x"), None);
        assert_eq!(host.local_library("/etc/passwd"), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
