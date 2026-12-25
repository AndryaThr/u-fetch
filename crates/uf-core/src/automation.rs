//! Automatisations (plans 31 à 33) branchées sur l'envoi complet de [`Pipeline`] :
//! requête d'une étape (référence et `override`, ou `http:`), références
//! `{{steps.…}}`, scripts, environnement, historique, rapports, fichiers et reprise.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uf_db::LocalDb;
use uf_model::CoreError;
use uf_model::automation::{Automation, PaginateKind, Patch, Step};
use uf_model::collection::SoapRequest;
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode};
use uf_script::{Limits, Phase, ScriptInfo, ScriptJob, ScriptSource};
use uf_store::file::{Item, Kind};
use uf_vars::{Scope, ScopeKind};

pub use uf_runner::automation::{
    AutoEvent, AutomationReport, Call, Checkpoint, Control, Extracted, Launch, LoopSummary,
    Outcome, OutputResult, RunContext, StepOutput, StepResult, StepState, WaitReason, check,
};

use uf_runner::automation::{Attempt, StepExecutor, references};
use uf_runner::extract::Response;
use uf_runner::output::{Opening, OutputFile};
use uf_runner::validate::{children, node_references};

use crate::history::HistoryPolicy;
use crate::realtime_run::Conversation;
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
        for key in ["branch", "parallel"] {
            if let Some(branches) = step.get_mut(key).and_then(Value::as_array_mut) {
                for branch in branches {
                    if let Some(inner) = branch.get_mut("steps") {
                        take_overrides(inner, out);
                    }
                }
            }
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
        if let Some(branches) = &mut step.branch {
            for branch in branches {
                put_overrides(&mut branch.steps, overrides);
            }
        }
        if let Some(branches) = &mut step.parallel {
            for branch in branches {
                put_overrides(&mut branch.steps, overrides);
            }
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
        for (rank, branch) in step.branch.iter().flatten().enumerate() {
            show_overrides(&branch.steps, &mut draft[index]["branch"][rank]["steps"]);
        }
        for (rank, branch) in step.parallel.iter().flatten().enumerate() {
            show_overrides(&branch.steps, &mut draft[index]["parallel"][rank]["steps"]);
        }
    }
}

pub(crate) fn patch_node(value: &Value) -> Node {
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

/// Identité d'une requête intégrée : celle de l'étape, à défaut de la sienne.
fn own(id: &mut String, name: &mut String, automation: &Automation, step: &Step) {
    *id = format!("{}/{}", automation.id, step.id);
    if name.is_empty() {
        name.clone_from(&step.id);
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
    let inline = |mut item: Item| {
        // Fichier fictif à la racine : l'étape hérite des réglages de la collection.
        let suffix = match &mut item {
            Item::Request(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "req"
            }
            Item::Graphql(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "gql"
            }
            Item::Soap(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "soap"
            }
            Item::Ws(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "ws"
            }
            Item::Sse(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "sse"
            }
            Item::Sio(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "sio"
            }
            Item::Grpc(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "grpc"
            }
            Item::Mqtt(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "mqtt"
            }
            Item::Mcp(r) => {
                own(&mut r.id, &mut r.name, automation, step);
                "mcp"
            }
            _ => unreachable!("forme d'étape inconnue"),
        };
        (format!("collection/{}.{suffix}.yaml", step.id), item)
    };
    let (path, item) = if let Some(id) = &step.request {
        let path = tree.path_of_id(id).ok_or_else(|| {
            CoreError::new("automation-request-missing")
                .arg("step", step.id.as_str())
                .arg("id", id.as_str())
        })?;
        let item = tree.read_request(&path)?;
        (path, item)
    } else if let Some(http) = &step.http {
        inline(Item::Request(http.0.clone()))
    } else if let Some(graphql) = &step.graphql {
        inline(Item::Graphql(graphql.0.clone()))
    } else if let Some(soap) = &step.soap {
        inline(Item::Soap(soap.0.clone()))
    } else if let Some(ws) = &step.ws {
        inline(Item::Ws(ws.0.clone()))
    } else if let Some(sse) = &step.sse {
        inline(Item::Sse(sse.0.clone()))
    } else if let Some(sio) = &step.sio {
        inline(Item::Sio(sio.0.clone()))
    } else if let Some(grpc) = &step.grpc {
        inline(Item::Grpc(grpc.0.clone()))
    } else if let Some(mqtt) = &step.mqtt {
        inline(Item::Mqtt(mqtt.0.clone()))
    } else if let Some(mcp) = &step.mcp {
        inline(Item::Mcp(mcp.0.clone()))
    } else {
        return Err(CoreError::new("automation-step-form").arg("step", step.id.as_str()));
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
    if let Some(expect) = &step.expect
        && !crate::realtime::is_session(&item)
    {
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
    if paginate.kind == PaginateKind::Relay {
        let Item::Graphql(mut request) = item else {
            return Err(CoreError::new("automation-pagination-relay").arg("step", &*step.id));
        };
        let text = request.graphql.variables.get_or_insert_default();
        if known("cursor") {
            let variable = paginate.variable.as_deref().unwrap_or("after");
            let cursor = format!("\"{{{{{}}}}}\"", page("cursor"));
            set_variable(text, variable, &cursor);
        }
        if let (Some(name), Some(limit)) = (&paginate.limit_param, paginate.limit) {
            set_variable(text, name, &limit.to_string());
        }
        return Ok(Item::Graphql(request));
    }
    if let Item::Soap(mut request) = item {
        soap_page(&mut request, step, &page, &known)?;
        return Ok(Item::Soap(request));
    }
    let mut params: Vec<(&str, String)> = Vec::new();
    let mut node = item.to_node();
    let Node::Map(map) = &mut node else {
        unreachable!("un fichier de la collection est une table")
    };
    let value = match paginate.kind {
        PaginateKind::Page => "number",
        PaginateKind::Offset => "offset",
        PaginateKind::Cursor | PaginateKind::Relay => "cursor",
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

/// Page demandée par un élément de l'enveloppe : `param` est son nom.
fn soap_page(
    request: &mut SoapRequest,
    step: &Step,
    page: &dyn Fn(&str) -> String,
    known: &dyn Fn(&str) -> bool,
) -> Result<(), CoreError> {
    let Some(paginate) = &step.paginate else {
        return Ok(());
    };
    let value = match paginate.kind {
        PaginateKind::Page => "number",
        PaginateKind::Offset => "offset",
        PaginateKind::Cursor => "cursor",
        _ => return Err(CoreError::new("automation-pagination-soap").arg("step", &*step.id)),
    };
    let mut set = |name: &str, value: &str| {
        let changed = uf_soap::envelope::set_text(&request.envelope, name, value)?;
        request.envelope = changed.ok_or_else(|| {
            CoreError::new("automation-pagination-element")
                .arg("step", &*step.id)
                .arg("name", name)
        })?;
        Ok::<_, CoreError>(())
    };
    if let Some(param) = paginate.param.as_deref().filter(|_| known(value)) {
        set(param, &format!("{{{{{}}}}}", page(value)))?;
    }
    if let (Some(param), Some(limit)) = (&paginate.limit_param, paginate.limit) {
        set(param, &limit.to_string())?;
    }
    Ok(())
}

/// Ajoute une variable au texte JSON des variables GraphQL. Il peut contenir des
/// `{{…}}` et n'est donc pas analysé : écrite en dernier, elle l'emporte.
fn set_variable(text: &mut String, name: &str, value: &str) {
    let entry = format!("{}: {value}", serde_json::Value::String(name.to_owned()));
    let Some(end) = text.rfind('}') else {
        *text = format!("{{{entry}}}");
        return;
    };
    let empty = text[..end].trim_end().ends_with('{');
    text.insert_str(end, &if empty { entry } else { format!(", {entry}") });
}

/// Portées d'une étape : ses références résolues, puis ses variables `with`.
fn step_scopes(used: &Node, step: &Step, context: &RunContext) -> Result<Vec<Scope>, CoreError> {
    let mut tokens = Vec::new();
    node_references(used, &mut tokens);
    let mut with = Scope::new(ScopeKind::Local, crate::scripts::WITH_SCOPE);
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
    db: Mutex<Option<LocalDb>>,
    control: &'a Control,
    /// Connexions nommées encore ouvertes.
    connections: Mutex<HashMap<String, Conversation>>,
}

impl Drop for Host<'_> {
    fn drop(&mut self) {
        let mut open = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        for (_, talk) in open.drain() {
            talk.finish();
        }
    }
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

fn response_of(meta: uf_exec::ResponseMeta, body: Vec<u8>) -> Response {
    Response {
        status: meta.status,
        headers: meta
            .headers
            .into_iter()
            .map(|h| (h.name, h.value))
            .collect(),
        cookies: meta
            .set_cookies
            .iter()
            .filter_map(|h| h.value.split(';').next()?.trim().split_once('='))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
        body,
        duration_ms: meta.timings.total,
        url: meta.url,
    }
}

/// Requête, intégrée ou non, qu'une étape envoie elle-même.
fn step_form(step: &Step) -> Option<()> {
    let own = step.request.is_some()
        || step.http.is_some()
        || step.graphql.is_some()
        || step.soap.is_some()
        || step.ws.is_some()
        || step.sse.is_some()
        || step.sio.is_some()
        || step.grpc.is_some()
        || step.mqtt.is_some()
        || step.mcp.is_some();
    own.then_some(())
}

impl Host<'_> {
    /// Étape sur une connexion temps réel : ouverte ici, ou par une étape
    /// précédente sous le même nom.
    fn converse(
        &self,
        call: &Call<'_>,
        request: Option<StepRequest>,
        on_response: &mut dyn FnMut(&Response) -> Vec<String>,
        attempt: &mut Attempt,
    ) -> Result<(), CoreError> {
        let step = call.step;
        let mut used: Vec<Node> = step.actions.iter().map(ToNode::to_node).collect();
        used.extend(request.as_ref().map(|request| request.item.to_node()));
        let context = SendContext {
            environment: self.environment.clone(),
            persist_variables: false,
            scopes: step_scopes(&Node::Seq(used), step, call.context)?,
            steps: Some(call.context),
            secrets: call.context.secrets().to_vec(),
            ..SendContext::default()
        };
        let deadline = [
            call.time_left,
            step.timeout_ms.map(std::time::Duration::from_millis),
        ]
        .into_iter()
        .flatten()
        .min()
        .map(|left| std::time::Instant::now() + left);
        let cancelled = || self.control.stopped();
        let mut connections = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        let mut talk = match request {
            Some(request) => {
                if let Some(old) = step
                    .connection
                    .as_ref()
                    .and_then(|name| connections.remove(name))
                {
                    old.finish();
                }
                Conversation::open(
                    self.pipeline,
                    &request.path,
                    &request.item,
                    &context,
                    self.policy,
                    &cancelled,
                )?
            }
            None => {
                let name = step.connection.as_deref().unwrap_or_default();
                connections.remove(name).ok_or_else(|| {
                    CoreError::new("automation-connection-missing")
                        .arg("step", step.id.as_str())
                        .arg("name", name)
                })?
            }
        };
        let result = talk.act(self.pipeline, &context, &step.actions, deadline, &cancelled);
        if step.actions.is_empty() && step.connection.is_none() {
            let left = deadline.map(|at| at.saturating_duration_since(std::time::Instant::now()));
            let until = crate::realtime_run::Until {
                duration: left,
                messages: None,
            };
            talk.settle(&until, &cancelled);
        }
        let keep = step.connection.as_ref().filter(|_| talk.is_open());
        if keep.is_none() {
            talk.finish();
        }
        let lost = talk.lost();
        let exchange = talk.exchange();
        let response = response_of(exchange.meta.clone(), exchange.body.clone());
        attempt.secrets = talk.secrets().to_vec();
        on_response(&response);
        let mut failure = None;
        for report in talk.reports() {
            failure = failure.or(report.failure());
            attempt
                .tests
                .extend(report.tests.into_iter().map(runner_test));
        }
        let checks = crate::runner::Checks {
            expect: step.expect.clone(),
            // Pas de fichier, donc pas d'instantané à comparer.
            snapshot_path: step.request.as_ref().map(|_| talk.path().to_owned()),
            update_snapshots: self.pipeline.overrides.update_snapshots,
            ..Default::default()
        };
        attempt.tests.extend(
            crate::runner::validations(
                self.pipeline.tree.root(),
                &checks,
                &exchange.meta,
                &exchange.body,
            )
            .into_iter()
            .map(runner_test),
        );
        if let Some(name) = keep {
            connections.insert(name.clone(), talk);
        }
        attempt.error = result.err().or(lost).or(failure);
        Ok(())
    }

    fn send(
        &self,
        call: &Call<'_>,
        on_response: &mut dyn FnMut(&Response) -> Vec<String>,
        attempt: &mut Attempt,
    ) -> Result<(), CoreError> {
        let connection_only = call.step.connection.is_some() && step_form(call.step).is_none();
        let mut request = if connection_only {
            None
        } else {
            Some(step_request(
                self.pipeline.tree,
                call.automation,
                call.step,
            )?)
        };
        if request
            .as_ref()
            .is_none_or(|request| crate::realtime::is_session(&request.item))
        {
            return self.converse(call, request.take(), on_response, attempt);
        }
        let Some(mut request) = request else {
            unreachable!("une étape sans requête reprend une connexion")
        };
        if !call.step.actions.is_empty() || call.step.connection.is_some() {
            return Err(CoreError::new("automation-action-form").arg("step", call.step.id.as_str()));
        }
        request.item = apply_page(request.item, &request.path, call.step, call.context)?;
        let context = SendContext {
            environment: self.environment.clone(),
            // `saveTo: environment` est le seul moyen d'écrire dans l'environnement.
            persist_variables: false,
            scopes: step_scopes(&request.item.to_node(), call.step, call.context)?,
            steps: Some(call.context),
            secrets: call.context.secrets().to_vec(),
            ..SendContext::default()
        };
        let mut failure = None;
        let mut tests = Vec::new();
        let mut collect = |report: ScriptReport| {
            if failure.is_none() {
                failure = report.failure();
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
                prepared.tail.checks.snapshot_path = None;
            }
            let exchange = self.pipeline.exchange(&mut prepared)?;
            let response = response_of(exchange.meta.clone(), exchange.body);
            attempt.secrets.clone_from(&prepared.tail.secret_values);
            prepared.tail.secret_values.extend(on_response(&response));
            let (item_id, _) = identity(&request.item);
            let completed = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                complete(
                    Completion {
                        root: self.pipeline.tree.root(),
                        db: db.as_ref(),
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
                )
            };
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
        let own = |name: &String| Some(name.clone()).filter(|name| !name.is_empty());
        let named = if let Some(id) = &step.request {
            self.pipeline.tree.name_of_id(id)
        } else {
            step.http
                .as_ref()
                .and_then(|http| own(&http.0.name))
                .or_else(|| step.graphql.as_ref().and_then(|gql| own(&gql.0.name)))
                .or_else(|| step.ws.as_ref().and_then(|ws| own(&ws.0.name)))
                .or_else(|| step.sse.as_ref().and_then(|sse| own(&sse.0.name)))
                .or_else(|| step.sio.as_ref().and_then(|sio| own(&sio.0.name)))
                .or_else(|| step.grpc.as_ref().and_then(|grpc| own(&grpc.0.name)))
                .or_else(|| step.mqtt.as_ref().and_then(|mqtt| own(&mqtt.0.name)))
                .or_else(|| step.mcp.as_ref().and_then(|mcp| own(&mcp.0.name)))
                .or_else(|| step.connection.clone())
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
        if !self.pipeline.trusted() {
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
            return Err(crate::scripts::script_error(error));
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
            self.pipeline.extra_scopes(),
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
        let chosen = self.pipeline.overrides.output.as_deref() == Some(opening.file);
        crate::output::create(
            root,
            opening,
            chosen || self.pipeline.trusted(),
            &self.stamp,
        )
    }

    fn scripts_read_collected(&self, automation: &Automation) -> bool {
        fn any(steps: &[Step], reads: &dyn Fn(&Step) -> bool) -> bool {
            steps.iter().any(|step| {
                let mut nested = children(step).peekable();
                if nested.peek().is_none() {
                    reads(step)
                } else {
                    nested.any(|inner| any(inner, reads))
                }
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
        if self.pipeline.overrides.ephemeral {
            return Ok(());
        }
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        // Sans base locale, l'exécution se fait sans reprise possible.
        let Some(db) = db.as_ref() else {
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
        db: Mutex::new(
            (!pipeline.overrides.ephemeral)
                .then(|| local_db(pipeline.tree).ok())
                .flatten(),
        ),
        control,
        connections: Mutex::default(),
    };
    let (report, context) =
        uf_runner::automation::run(automation, launch, &host, control, on_event)?;
    // L'historique ne doit jamais faire échouer une exécution terminée.
    if !pipeline.overrides.ephemeral {
        let _ = record(pipeline.tree, &report);
    }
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
