//! Automatisations (plans 31 à 33) branchées sur l'envoi complet de [`Pipeline`] :
//! requête d'une étape (référence et `override`, ou `http:`), références
//! `{{steps.…}}`, scripts, environnement, historique, rapports, fichiers et reprise.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uf_db::LocalDb;
use uf_model::CoreError;
use uf_model::automation::{Automation, PaginateKind, Patch, Step};
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode};
use uf_script::{Limits, Phase, ScriptFailure, ScriptInfo, ScriptJob, ScriptSource};
use uf_store::file::{Item, Kind};
use uf_vars::{Scope, ScopeKind};

pub use uf_runner::automation::{
    AutoEvent, AutomationReport, Call, Checkpoint, Control, Extracted, Launch, LoopSummary,
    Outcome, OutputResult, RunContext, StepOutput, StepResult, StepState, WaitReason, check,
};

use uf_runner::automation::{Attempt, StepExecutor, references};
use uf_runner::extract::Response;
use uf_runner::output::{Opening, OutputFile};
use uf_runner::validate::node_references;

use crate::history::HistoryPolicy;
use crate::runner::{Completion, Pipeline, SendContext, complete, identity, runner_test};
use crate::scripts::{STEPS_SCOPE, ScriptReport};
use crate::secrets::mask;
use crate::settings::{from_json, to_json};
use crate::tree::Tree;

/// Taille du body rendu à l'interface pour choisir un extracteur (octets).
const SHOWN_BODY: usize = 1 << 20;

/// Automatisation d'après un brouillon JSON de l'UI.
pub fn from_draft(value: &Value) -> Result<Automation, CoreError> {
    let mut draft = value.clone();
    // Dans un `override`, `null` retire un champ : le JSON habituel de l'UI le
    // rendrait comme un texte vide.
    let mut overrides = Vec::new();
    take_overrides(&mut draft["steps"], &mut overrides);
    let mut automation = Automation::from_node(from_json(&draft), "")?;
    put_overrides(&mut automation.steps, &mut overrides.into_iter());
    Ok(automation)
}

/// Retire l'`override` de chaque étape, groupes compris, dans l'ordre du fichier.
fn take_overrides(steps: &mut Value, out: &mut Vec<Option<Value>>) {
    for step in steps.as_array_mut().into_iter().flatten() {
        out.push(
            step.as_object_mut()
                .and_then(|step| step.remove("override")),
        );
        if let Some(inner) = step.pointer_mut("/group/steps") {
            take_overrides(inner, out);
        }
    }
}

fn put_overrides(steps: &mut [Step], overrides: &mut impl Iterator<Item = Option<Value>>) {
    for step in steps {
        step.overrides = match overrides.next().flatten().map(|value| patch_node(&value)) {
            Some(Node::Map(map)) if !map.is_empty() => Some(Patch(map)),
            _ => None,
        };
        if let Some(group) = &mut step.group {
            put_overrides(&mut group.steps, overrides);
        }
    }
}

/// Brouillon JSON d'une automatisation (même forme que le fichier).
pub fn to_draft(automation: &Automation) -> Value {
    let mut draft = to_json(&automation.to_node());
    show_overrides(&automation.steps, &mut draft["steps"]);
    draft
}

fn show_overrides(steps: &[Step], draft: &mut Value) {
    for (index, step) in steps.iter().enumerate() {
        if let Some(Patch(map)) = &step.overrides {
            draft[index]["override"] = patch_json(&Node::Map(map.clone()));
        }
        if let Some(group) = &step.group {
            show_overrides(&group.steps, &mut draft[index]["group"]["steps"]);
        }
    }
}

fn patch_node(value: &Value) -> Node {
    match value {
        Value::Null => Node::plain("null"),
        Value::Array(items) => Node::Seq(items.iter().map(patch_node).collect()),
        Value::Object(map) => Node::Map(Map(map
            .iter()
            .map(|(key, value)| (key.clone(), patch_node(value)))
            .collect())),
        other => from_json(other),
    }
}

fn patch_json(node: &Node) -> Value {
    match node {
        Node::Scalar(scalar) if scalar.plain && scalar.text == "null" => Value::Null,
        Node::Seq(items) => items.iter().map(patch_json).collect(),
        Node::Map(map) => Value::Object(
            map.0
                .iter()
                .map(|(key, value)| (key.clone(), patch_json(value)))
                .collect(),
        ),
        other => to_json(other),
    }
}

/// Requête d'une étape, prête pour [`Pipeline::prepare`].
#[derive(Debug, Clone, PartialEq)]
pub struct StepRequest {
    /// Fichier dont l'étape hérite (dossiers, auth, variables).
    pub path: String,
    pub item: Item,
}

/// Ajoute `settings.timeoutMs` et `settings.connectTimeoutMs` s'ils sont donnés.
fn timeouts(node: &mut Node, timeout: Option<u64>, connect: Option<u64>) {
    let mut settings = Map::new();
    for (key, value) in [("timeoutMs", timeout), ("connectTimeoutMs", connect)] {
        if let Some(ms) = value {
            settings.push(key, ms.to_node());
        }
    }
    if !settings.is_empty() {
        let mut patch = Map::new();
        patch.push("settings", Node::Map(settings));
        Patch(patch).apply(node);
    }
}

/// Requête d'une étape. Du plus faible au plus fort : le fichier de requête (ou
/// `http:`), les `defaults` de l'automatisation, `override`, puis les champs de
/// l'étape (`timeoutMs`, `connectTimeoutMs`, `expect`).
pub fn step_request(
    tree: &Tree,
    automation: &Automation,
    step: &Step,
) -> Result<StepRequest, CoreError> {
    let (path, item) = match (&step.request, &step.http) {
        (Some(id), _) => {
            let path = tree.path_of_id(id).ok_or_else(|| {
                CoreError::new("automation-request-missing")
                    .arg("step", step.id.as_str())
                    .arg("id", id.as_str())
            })?;
            let item = tree.read_request(&path)?;
            (path, item)
        }
        (None, Some(http)) => {
            // Fichier fictif à la racine : l'étape hérite des réglages de la collection.
            let mut request = http.0.clone();
            request.id = format!("{}/{}", automation.id, step.id);
            if request.name.is_empty() {
                request.name = step.id.clone();
            }
            (
                format!("collection/{}.req.yaml", step.id),
                Item::Request(request),
            )
        }
        (None, None) => {
            return Err(CoreError::new("automation-step-form").arg("step", step.id.as_str()));
        }
    };
    let kind = Kind::of(&path).ok_or_else(|| CoreError::new("item-unknown").arg("path", &*path))?;
    let mut node = item.to_node();
    if let Some(defaults) = &automation.defaults {
        timeouts(&mut node, defaults.timeout_ms, defaults.connect_timeout_ms);
    }
    if let Some(overrides) = &step.overrides {
        overrides.apply(&mut node);
    }
    timeouts(&mut node, step.timeout_ms, step.connect_timeout_ms);
    if let Some(expect) = &step.expect {
        let mut patch = Map::new();
        patch.push("expect", expect.to_node());
        Patch(patch).apply(&mut node);
    }
    Ok(StepRequest {
        item: Item::from_node(kind, node)?,
        path,
    })
}

/// Met la page à demander dans la requête. Sa valeur passe par une référence
/// `{{steps.<id>.page.…}}` : un curseur reçu n'est jamais développé.
fn apply_page(
    item: Item,
    path: &str,
    step: &Step,
    context: &RunContext,
) -> Result<Item, CoreError> {
    let Some(paginate) = &step.paginate else {
        return Ok(item);
    };
    let page = |name: &str| format!("steps.{}.page.{name}", step.id);
    let known = |name: &str| context.render(&page(name)).is_ok();
    let mut params: Vec<(&str, String)> = Vec::new();
    let mut node = item.to_node();
    let Node::Map(map) = &mut node else {
        unreachable!("un fichier de la collection est une table")
    };
    let value = match paginate.kind {
        PaginateKind::Page => "number",
        PaginateKind::Offset => "offset",
        PaginateKind::Cursor => "cursor",
        PaginateKind::LinkHeader | PaginateKind::NextUrl => "url",
    };
    if value == "url" {
        // Le lien reçu porte déjà tous ses paramètres.
        if known(value) {
            map.take("params");
            map.take("url");
            map.push("url", Node::string(format!("{{{{{}}}}}", page(value))));
        }
    } else if let Some(param) = &paginate.param
        && known(value)
    {
        params.push((param, format!("{{{{{}}}}}", page(value))));
    }
    if let (Some(param), Some(limit)) = (&paginate.limit_param, paginate.limit) {
        params.push((param, limit.to_string()));
    }
    if !params.is_empty() {
        if let Some(Node::Scalar(url)) = map
            .0
            .iter_mut()
            .find(|(key, _)| key == "url")
            .map(|(_, v)| v)
        {
            // Un paramètre écrit dans l'URL l'emporterait sur la liste.
            for (name, _) in &params {
                url.text = crate::request::without_query_param(&url.text, name);
            }
        }
        let rows = params.into_iter().map(|(name, value)| {
            let mut row = Map::new();
            row.push("name", Node::string(name));
            row.push("value", Node::string(value));
            row.push("enabled", Node::plain("true"));
            Node::Map(row)
        });
        let mut patch = Map::new();
        patch.push("params", Node::Seq(rows.collect()));
        Patch(patch).apply(&mut node);
    }
    let kind = Kind::of(path).ok_or_else(|| CoreError::new("item-unknown").arg("path", path))?;
    Item::from_node(kind, node)
}

/// Portées d'une étape : ses références résolues, puis ses variables `with`.
fn step_scopes(item: &Item, step: &Step, context: &RunContext) -> Result<Vec<Scope>, CoreError> {
    let mut tokens = Vec::new();
    node_references(&item.to_node(), &mut tokens);
    let mut with = Scope::new(ScopeKind::Local, "with");
    for (name, template) in &step.with.0 {
        tokens.extend(references(template));
        with = with.with(name.clone(), template.clone());
    }
    tokens.sort();
    tokens.dedup();
    let mut inputs = Scope::new(ScopeKind::Local, STEPS_SCOPE);
    // Une réponse ou un fichier de données ne choisit pas les variables envoyées.
    let mut received = Scope::literal(ScopeKind::Local, STEPS_SCOPE);
    for token in tokens {
        let (text, secret) = context.render(&token)?;
        let value = uf_vars::Value { text, secret };
        let trusted = token.starts_with("inputs.");
        let scope = if trusted { &mut inputs } else { &mut received };
        scope.vars.push((token, value));
    }
    Ok(vec![inputs, received, with])
}

fn script_error(failure: &ScriptFailure) -> CoreError {
    CoreError::new("automation-script-failed")
        .arg("message", failure.message.as_str())
        .arg("origin", failure.origin.as_str())
}

struct Host<'a> {
    pipeline: &'a Pipeline<'a>,
    policy: HistoryPolicy,
    limits: Limits,
    run_id: String,
    environment: Option<String>,
    /// Date de l'exécution, pour les fichiers horodatés.
    stamp: String,
    /// Empreinte de ce qui est exécuté : une reprise l'exige identique.
    fingerprint: String,
    automation_id: String,
    db: Option<LocalDb>,
}

/// Reprise enregistrée dans `.ufetch/local.db`.
#[derive(Serialize, Deserialize)]
struct SavedState {
    fingerprint: String,
    checkpoint: Checkpoint,
}

/// Empreinte de l'automatisation, de ses entrées et de l'environnement. Une
/// entrée secrète n'y figure pas : elle se retrouverait en essayant des valeurs.
fn fingerprint(
    tree: &Tree,
    automation: &Automation,
    launch: &Launch,
    environment: Option<&str>,
) -> String {
    let mut hasher = DefaultHasher::new();
    let mut run = automation.clone();
    run.docs = None;
    run.name = String::new();
    to_json(&run.to_node()).to_string().hash(&mut hasher);
    crate::variables::environment_id(tree.storage(), environment).hash(&mut hasher);
    for input in automation.inputs.iter().filter(|input| !input.secret) {
        launch.inputs.get(&input.name).hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

impl Host<'_> {
    fn trusted(&self) -> bool {
        self.pipeline.collections.is_some_and(|collections| {
            collections
                .is_trusted(&self.pipeline.collection_id)
                .unwrap_or(false)
        })
    }

    fn send(
        &self,
        call: &Call<'_>,
        on_response: &mut dyn FnMut(&Response) -> Vec<String>,
        attempt: &mut Attempt,
    ) -> Result<(), CoreError> {
        let mut request = step_request(self.pipeline.tree, call.automation, call.step)?;
        request.item = apply_page(request.item, &request.path, call.step, call.context)?;
        let context = SendContext {
            environment: self.environment.clone(),
            // `saveTo: environment` est le seul moyen d'écrire dans l'environnement.
            persist_variables: false,
            scopes: step_scopes(&request.item, call.step, call.context)?,
            steps: Some(call.context),
            secrets: call.context.secrets().to_vec(),
            ..SendContext::default()
        };
        let mut failure = None;
        let mut tests = Vec::new();
        let mut collect = |report: ScriptReport| {
            if report.blocked {
                failure.get_or_insert(CoreError::new("automation-scripts-blocked"));
            }
            if let Some(error) = report.errors.first() {
                failure.get_or_insert(script_error(error));
            }
            tests.extend(report.tests.into_iter().map(runner_test));
        };
        let mut prepared =
            self.pipeline
                .prepare(&request.path, &request.item, &context, &mut collect)?;
        let mut outputs = std::mem::take(&mut prepared.outputs);
        if prepared.skip {
            attempt.skip = true;
        } else {
            if let Some(left) = call.time_left {
                let left = (left.as_millis() as u64).max(1);
                let own = prepared.resolved.settings.timeout_ms.filter(|&ms| ms > 0);
                prepared.resolved.settings.timeout_ms = Some(own.map_or(left, |ms| ms.min(left)));
            }
            if call.step.http.is_some() {
                // Pas de fichier, donc pas d'instantané à comparer.
                prepared.tail.snapshot_path = None;
            }
            let exchange = self.pipeline.exchange(&mut prepared)?;
            let response = Response {
                status: exchange.meta.status,
                headers: exchange
                    .meta
                    .headers
                    .iter()
                    .map(|h| (h.name.clone(), h.value.clone()))
                    .collect(),
                cookies: exchange
                    .meta
                    .set_cookies
                    .iter()
                    .filter_map(|h| h.value.split(';').next()?.trim().split_once('='))
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
                    .collect(),
                body: exchange.body,
                duration_ms: exchange.meta.timings.total,
                url: exchange.meta.url.clone(),
            };
            attempt.secrets.clone_from(&prepared.tail.secret_values);
            prepared.tail.secret_values.extend(on_response(&response));
            let (item_id, _) = identity(&request.item);
            let completed = complete(
                Completion {
                    root: self.pipeline.tree.root(),
                    collections: self.pipeline.collections,
                    pool: self.pipeline.pool,
                    policy: self.policy,
                    collection_id: &self.pipeline.collection_id,
                    item_id: &item_id,
                    run_id: Some(&self.run_id),
                    exec_id: 0,
                    request: &prepared.resolved,
                    meta: &exchange.meta,
                    body: &response.body,
                    tail: prepared.tail,
                },
                &mut collect,
            );
            outputs.extend(completed.outputs);
        }
        attempt.outputs = outputs.into_iter().map(|o| (o.name, o.value)).collect();
        attempt.tests = tests;
        attempt.error = failure;
        Ok(())
    }
}

impl StepExecutor for Host<'_> {
    fn name(&self, step: &Step) -> String {
        let named = match (&step.request, &step.http) {
            (Some(id), _) => self.pipeline.tree.name_of_id(id),
            (_, Some(http)) => Some(http.0.name.clone()).filter(|name| !name.is_empty()),
            _ => None,
        };
        named.unwrap_or_else(|| step.id.clone())
    }

    fn run(
        &self,
        call: &Call<'_>,
        on_response: &mut dyn FnMut(&Response) -> Vec<String>,
    ) -> Attempt {
        let mut attempt = Attempt::default();
        if let Err(error) = self.send(call, on_response, &mut attempt) {
            attempt.error = Some(error);
        }
        attempt
    }

    fn script(
        &self,
        code: &str,
        response: &Response,
        context: &RunContext,
    ) -> Result<Option<Value>, CoreError> {
        if !self.trusted() {
            return Err(CoreError::new("automation-scripts-blocked"));
        }
        // Une expression (`pm.response.json().id`) ou un corps de fonction avec `return`.
        let expression = format!("return (\n{code}\n);");
        let body = if uf_script::lint(&expression, Default::default()).is_empty() {
            &expression
        } else {
            code
        };
        let source = format!(
            "const value = await (async () => {{\n{body}\n}})();\n\
             uf.output(\"value\", JSON.stringify(value === undefined ? null : value));"
        );
        let job = ScriptJob {
            phase: Phase::PostResponse,
            dialect: Default::default(),
            sources: vec![ScriptSource {
                origin: "extract".into(),
                code: source,
            }],
            context: uf_script::ScriptContext {
                response: Some(uf_script::ScriptResponse {
                    code: response.status,
                    headers: response.headers.clone(),
                    body: response.text(),
                    response_time: response.duration_ms,
                    response_size: response.body.len() as u64,
                    ..Default::default()
                }),
                info: ScriptInfo::default(),
                steps: context.steps_json(code.contains("collected")),
                ..Default::default()
            },
            limits: self.limits,
        };
        let result = self.pipeline.pool.run(job, Arc::new(uf_script::NoHost));
        if let Some(error) = result.errors.first() {
            return Err(script_error(error));
        }
        let text = result.outputs.last().map_or("null", |o| o.value.as_str());
        Ok(serde_json::from_str::<Value>(text)
            .ok()
            .filter(|value| !value.is_null()))
    }

    fn open(&self, file: &str) -> Result<Box<dyn Read>, CoreError> {
        let root = self.pipeline.tree.root();
        let path = crate::request::collection_file(root, file)
            .map_err(|_| CoreError::new("automation-loop-file-outside").arg("file", file))?;
        let source = std::fs::File::open(path)
            .map_err(|_| CoreError::new("automation-loop-file-missing").arg("file", file))?;
        Ok(Box::new(source))
    }

    fn save(&self, name: &str, value: &str, secret: bool) -> Result<(), CoreError> {
        crate::variables::save_to_environment(
            self.pipeline.tree.storage(),
            self.pipeline.secrets,
            &self.pipeline.collection_id,
            self.environment.as_deref(),
            name,
            value,
            secret,
        )
    }

    fn variable(&self, name: &str) -> Result<Option<String>, CoreError> {
        let loaded = crate::variables::load_variables_in(
            self.pipeline.tree.storage(),
            "collection/output.req.yaml",
            &self.pipeline.globals()?,
            self.pipeline.secrets,
            &self.pipeline.collection_id,
            crate::variables::ci_from_env().into_iter().collect(),
            self.environment.as_deref(),
        )?;
        let rendered = loaded.resolver.render(&format!("{{{{{name}}}}}"))?;
        let resolved = rendered.refs.into_iter().next().and_then(|r| r.resolved);
        match resolved {
            // Un nom de fichier s'affiche partout.
            Some(value) if value.secret => {
                Err(CoreError::new("automation-output-secret").arg("name", name))
            }
            value => Ok(value.map(|value| value.value)),
        }
    }

    fn create(&self, opening: &Opening<'_>) -> Result<(String, Box<dyn OutputFile>), CoreError> {
        let root = self.pipeline.tree.root();
        crate::output::create(root, opening, self.trusted(), &self.stamp)
    }

    fn scripts_read_collected(&self, automation: &Automation) -> bool {
        fn any(steps: &[Step], reads: &dyn Fn(&Step) -> bool) -> bool {
            steps.iter().any(|step| match &step.group {
                Some(group) => any(&group.steps, reads),
                None => reads(step),
            })
        }
        let tree = self.pipeline.tree;
        any(&automation.steps, &|step| {
            step_request(tree, automation, step)
                .and_then(|request| {
                    crate::scripts::collect(tree.storage(), &request.path, &request.item)
                })
                .is_ok_and(|scripts| scripts.mentions("collected"))
        })
    }

    fn checkpoint(&self, state: Option<&Checkpoint>) -> Result<(), CoreError> {
        // Sans base locale, l'exécution se fait sans reprise possible.
        let Some(db) = &self.db else {
            return match state {
                Some(_) => Err(CoreError::new("automation-resume-none")),
                None => Ok(()),
            };
        };
        let text = state
            .map(|checkpoint| {
                serde_json::to_string(&SavedState {
                    fingerprint: self.fingerprint.clone(),
                    checkpoint: checkpoint.clone(),
                })
            })
            .transpose()
            .map_err(|e| CoreError::new("run-report-failed").arg("message", e.to_string()))?;
        db.set_automation_state(&self.automation_id, text.as_deref())
    }
}

/// Exécute une automatisation et enregistre son rapport. Rend aussi le contexte,
/// à garder en mémoire pour relancer depuis une étape.
pub fn execute(
    pipeline: &Pipeline<'_>,
    automation: &Automation,
    launch: Launch,
    environment: Option<String>,
    control: &Control,
    on_event: &mut dyn FnMut(&AutoEvent),
) -> Result<(AutomationReport, RunContext), CoreError> {
    let settings = pipeline
        .settings
        .resolve_for(pipeline.tree.root(), Vec::new());
    let host = Host {
        pipeline,
        policy: HistoryPolicy::from_resolved(&settings),
        limits: crate::scripts::limits(&settings),
        run_id: launch.run_id.clone(),
        fingerprint: fingerprint(pipeline.tree, automation, &launch, environment.as_deref()),
        environment,
        stamp: crate::output::stamp(),
        automation_id: automation.id.clone(),
        db: local_db(pipeline.tree).ok(),
    };
    let (report, context) =
        uf_runner::automation::run(automation, launch, &host, control, on_event)?;
    // L'historique ne doit jamais faire échouer une exécution terminée.
    let _ = record(pipeline.tree, &report);
    Ok((report, context))
}

/// Où reprendre l'automatisation, si sa dernière exécution a été interrompue
/// pendant une pagination. Elle ne doit pas avoir changé depuis.
pub fn resume_point(
    tree: &Tree,
    automation: &Automation,
    launch: &Launch,
    environment: Option<&str>,
) -> Result<Option<Checkpoint>, CoreError> {
    let Some(state) = saved_state(tree, &automation.id)? else {
        return Ok(None);
    };
    if state.fingerprint != fingerprint(tree, automation, launch, environment) {
        return Err(CoreError::new("automation-resume-changed"));
    }
    Ok(Some(state.checkpoint))
}

fn saved_state(tree: &Tree, automation_id: &str) -> Result<Option<SavedState>, CoreError> {
    let text = local_db(tree)?.automation_state(automation_id)?;
    // Un état d'une autre version ne se lit plus : il n'y a rien à reprendre.
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Exécution interrompue, telle que la propose l'interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Resumable {
    pub step: String,
    /// Pages déjà reçues.
    pub pages: u32,
}

pub fn resumable(tree: &Tree, automation_id: &str) -> Result<Option<Resumable>, CoreError> {
    Ok(saved_state(tree, automation_id)?.map(|state| Resumable {
        step: state.checkpoint.step,
        pages: state.checkpoint.pages,
    }))
}

fn local_db(tree: &Tree) -> Result<LocalDb, CoreError> {
    LocalDb::open(&tree.root().join(".ufetch").join("local.db"))
}

fn record(tree: &Tree, report: &AutomationReport) -> Result<(), CoreError> {
    let text = serde_json::to_string(report)
        .map_err(|e| CoreError::new("run-report-failed").arg("message", e.to_string()))?;
    local_db(tree)?.automation_run_insert(
        &report.run_id,
        &report.automation_id,
        report.started_at,
        &text,
    )
}

/// Dernières exécutions d'une automatisation, de la plus récente à la plus ancienne.
pub fn past_runs(tree: &Tree, automation_id: &str) -> Result<Vec<AutomationReport>, CoreError> {
    Ok(local_db(tree)?
        .automation_runs(automation_id)?
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect())
}

/// Dernière réponse d'une étape, secrets masqués, pour choisir un extracteur.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct StepResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// Body coupé : trop long pour être affiché en entier.
    pub truncated: bool,
}

pub fn step_response(context: &RunContext, step: &str) -> Option<StepResponse> {
    let response = context.step(step)?.response.as_ref()?;
    let secrets = context.secrets();
    let shown = &response.body[..response.body.len().min(SHOWN_BODY)];
    Some(StepResponse {
        status: response.status,
        headers: response
            .headers
            .iter()
            .map(|(name, value)| (name.clone(), mask(value, secrets)))
            .collect(),
        body: mask(&String::from_utf8_lossy(shown), secrets),
        truncated: response.body.len() > SHOWN_BODY,
    })
}
