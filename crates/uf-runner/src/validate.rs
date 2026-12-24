//! Contrôle d'une automatisation avant son exécution (plans 31 à 33) : formes
//! d'étape et de boucle, identifiants, expressions, extracteurs, références,
//! pagination et sorties.

use std::collections::HashSet;

use uf_model::CoreError;
use uf_model::automation::{
    Automation, Branch, Loop, LoopSource, Output, OutputFormat, OutputMode, ParallelBranch, Step,
    is_xpath,
};
use uf_model::node::Node;
use uf_model::record::ToNode;
use uf_vars::token_names;

use crate::automation::references;
use crate::expr::{self, Expr, Reference};
use crate::extract;
use crate::items::Format;
use crate::output::{self, Source};
use crate::paginate;

/// Sorties propres à toute étape, qu'un extracteur ne peut pas remplacer.
pub(crate) const RESERVED: [&str; 7] = [
    "status",
    "durationMs",
    "headers",
    "body",
    "page",
    "collected",
    "iterations",
];

/// Noms propres à toute boucle, qu'un élément (`as`) ne peut pas prendre.
const LOOP_NAMES: [&str; 3] = ["index", "count", "parent"];

/// Nom de l'élément d'une boucle `forEach` sans `as`.
pub(crate) const DEFAULT_ITEM: &str = "item";

pub(crate) fn fail(code: &str, step: &str) -> CoreError {
    CoreError::new(code).arg("step", step)
}

fn is_name(text: &str) -> bool {
    let named = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    !text.is_empty() && text.chars().all(named)
}

/// Listes d'étapes portées par une étape : groupe, branches, branches parallèles.
pub fn children<'a>(step: &'a Step) -> impl Iterator<Item = &'a [Step]> + 'a {
    step.group
        .iter()
        .map(|group| group.steps.as_slice())
        .chain(
            step.branch
                .iter()
                .flat_map(|branches| branches.iter().map(|b| b.steps.as_slice())),
        )
        .chain(
            step.parallel
                .iter()
                .flat_map(|branches| branches.iter().map(|b| b.steps.as_slice())),
        )
}

/// Étape `id`, où qu'elle soit dans les groupes et les branches.
pub(crate) fn find<'a>(steps: &'a [Step], id: &str) -> Option<&'a Step> {
    steps.iter().find_map(|step| {
        if step.id == id {
            return Some(step);
        }
        children(step).find_map(|inner| find(inner, id))
    })
}

/// Identifiants des étapes, groupes et branches compris.
fn ids<'a>(steps: &'a [Step], out: &mut Vec<&'a str>) {
    for step in steps {
        out.push(&step.id);
        for inner in children(step) {
            ids(inner, out);
        }
    }
}

/// Textes d'un nœud qui citent le contexte de l'exécution (`{{steps.…}}`).
pub fn node_references(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Scalar(scalar) => out.extend(references(&scalar.text)),
        Node::Seq(items) => items.iter().for_each(|item| node_references(item, out)),
        Node::Map(map) => map
            .0
            .iter()
            .for_each(|(_, value)| node_references(value, out)),
    }
}

/// Vérifie une automatisation avant de l'exécuter.
pub fn check(automation: &Automation) -> Result<(), CoreError> {
    if automation.steps.is_empty() {
        return Err(CoreError::new("automation-empty"));
    }
    let mut all = Vec::new();
    ids(&automation.steps, &mut all);
    let mut seen = HashSet::new();
    for id in &all {
        if !is_name(id) {
            return Err(fail("automation-step-id-invalid", id));
        }
        if !seen.insert(*id) {
            return Err(fail("automation-step-duplicate", id));
        }
    }
    let mut checker = Checker {
        automation,
        all: seen,
        known: HashSet::new(),
        loops: Vec::new(),
    };
    checker.steps(&automation.steps)?;
    let mut files = HashSet::new();
    for output in &automation.outputs {
        checker.output(output, None)?;
        // Deux écritures simultanées du même fichier l'abîmeraient.
        if output.mode != Some(OutputMode::Append) && !files.insert(&output.file) {
            return Err(output_error("automation-output-duplicate", output));
        }
    }
    Ok(())
}

fn output_error(code: &str, output: &Output) -> CoreError {
    CoreError::new(code).arg("file", output.file.as_str())
}

struct Checker<'a> {
    automation: &'a Automation,
    all: HashSet<&'a str>,
    /// Étapes déjà passées au point contrôlé.
    known: HashSet<&'a str>,
    /// Élément de chaque boucle ouverte ; `None` hors de `forEach`.
    loops: Vec<Option<&'a str>>,
}

impl<'a> Checker<'a> {
    fn steps(&mut self, steps: &'a [Step]) -> Result<(), CoreError> {
        for step in steps {
            self.step(step)?;
            self.known.insert(&step.id);
        }
        Ok(())
    }

    fn step(&mut self, step: &'a Step) -> Result<(), CoreError> {
        let id = step.id.as_str();
        let forms = [
            step.request.is_some(),
            step.http.is_some(),
            step.graphql.is_some(),
            step.soap.is_some(),
            step.ws.is_some(),
            step.sse.is_some(),
            step.sio.is_some(),
            step.grpc.is_some(),
            step.mqtt.is_some(),
            step.mcp.is_some(),
            step.group.is_some(),
            step.branch.is_some(),
            step.parallel.is_some(),
        ];
        let forms = forms.into_iter().filter(|form| *form).count();
        // Sans requête, l'étape reprend une connexion déjà ouverte.
        if forms != 1 && !(forms == 0 && step.connection.is_some()) {
            return Err(fail("automation-step-form", id));
        }
        if let Some(condition) = &step.condition {
            self.expression(condition, id)?;
        }
        if let Some(looping) = &step.looping {
            self.open(looping, id)?;
        }
        if step.join.is_some() && step.parallel.is_none() {
            return Err(fail("automation-join-orphan", id));
        }
        if let Some(group) = &step.group {
            if group.steps.is_empty() {
                return Err(fail("automation-group-empty", id));
            }
            if let Some(field) = request_field(step) {
                return Err(fail("automation-group-field", id).arg("field", field));
            }
            self.steps(&group.steps)?;
        } else if let Some(branches) = &step.branch {
            if let Some(field) = request_field(step) {
                return Err(fail("automation-flow-field", id).arg("field", field));
            }
            self.branches(branches, id)?;
        } else if let Some(branches) = &step.parallel {
            if let Some(field) = request_field(step) {
                return Err(fail("automation-flow-field", id).arg("field", field));
            }
            self.parallel(branches, id)?;
        } else {
            self.request(step)?;
        }
        self.outputs(step)?;
        if let Some(looping) = &step.looping {
            // Ces conditions lisent aussi l'étape répétée, ou les étapes du groupe.
            self.known.insert(id);
            let conditions = [&looping.while_, &looping.until, &looping.break_when];
            for condition in conditions.into_iter().flatten() {
                self.expression(condition, id)?;
            }
            self.loops.pop();
        }
        Ok(())
    }

    /// Chaque branche part du même contexte : elle ne voit que les étapes d'avant
    /// l'embranchement et les siennes. Toutes ses étapes sont connues après.
    fn branches(&mut self, branches: &'a [Branch], id: &str) -> Result<(), CoreError> {
        if branches.is_empty() {
            return Err(fail("automation-branch-form", id));
        }
        let before = self.known.clone();
        let mut after = before.clone();
        let mut done = false;
        for (rank, branch) in branches.iter().enumerate() {
            match (&branch.when, branch.else_) {
                (Some(when), None) if !done => self.expression(when, id)?,
                (None, Some(true)) if !done && rank + 1 == branches.len() => done = true,
                _ => return Err(fail("automation-branch-form", id)),
            }
            if branch.steps.is_empty() {
                return Err(fail("automation-branch-empty", id));
            }
            self.known = before.clone();
            self.steps(&branch.steps)?;
            after.extend(self.known.iter().copied());
        }
        self.known = after;
        Ok(())
    }

    /// Les branches parallèles ne se voient pas entre elles ; après la jonction,
    /// leurs étapes sont toutes connues.
    fn parallel(&mut self, branches: &'a [ParallelBranch], id: &str) -> Result<(), CoreError> {
        if branches.is_empty() {
            return Err(fail("automation-parallel-empty", id));
        }
        let before = self.known.clone();
        let mut after = before.clone();
        for branch in branches {
            if branch.steps.is_empty() {
                return Err(fail("automation-parallel-branch-empty", id));
            }
            self.known = before.clone();
            self.steps(&branch.steps)?;
            after.extend(self.known.iter().copied());
        }
        self.known = after;
        Ok(())
    }

    /// Contrôle une boucle et l'ouvre pour ce qu'elle répète.
    fn open(&mut self, looping: &'a Loop, id: &str) -> Result<(), CoreError> {
        let forms = [
            looping.for_each.is_some(),
            looping.times.is_some(),
            looping.while_.is_some(),
            looping.until.is_some(),
        ];
        if forms.into_iter().filter(|form| *form).count() != 1 {
            return Err(fail("automation-loop-form", id));
        }
        let conditional = looping.while_.is_some() || looping.until.is_some();
        if conditional && looping.max_iterations.unwrap_or(0) == 0 {
            return Err(fail("automation-loop-unbounded", id));
        }
        let name = looping.name.as_deref().unwrap_or(DEFAULT_ITEM);
        if !is_name(name) || LOOP_NAMES.contains(&name) {
            return Err(fail("automation-loop-name", id).arg("name", name));
        }
        match &looping.for_each {
            Some(LoopSource::Expression(text)) => self.expression(text, id)?,
            // Un élément écrit est injecté tel quel : une variable n'y serait pas remplacée.
            Some(LoopSource::List(items)) if items.iter().any(has_token) => {
                return Err(fail("automation-loop-list", id));
            }
            Some(LoopSource::File(file)) if Format::of(file).is_none() => {
                return Err(fail("automation-loop-file", id).arg("file", file.as_str()));
            }
            _ => {}
        }
        self.loops.push(looping.for_each.as_ref().map(|_| name));
        if let Some(concurrency) = looping.concurrency {
            if concurrency == 0 {
                return Err(fail("automation-loop-concurrency", id));
            }
            let listed = looping.for_each.is_some() || looping.times.is_some();
            let stops = looping.break_when.is_some() || looping.until.is_some();
            if concurrency > 1 && (!listed || stops) {
                return Err(fail("automation-loop-concurrency", id));
            }
        }
        Ok(())
    }

    /// Contrôle ce qui est propre à une étape qui envoie une requête.
    fn request(&self, step: &Step) -> Result<(), CoreError> {
        let id = step.id.as_str();
        if step.overrides.is_some() && step.request.is_none() {
            return Err(fail("automation-override-orphan", id));
        }
        if step.http.is_some() && (step.connection.is_some() || !step.actions.is_empty()) {
            return Err(fail("automation-action-form", id));
        }
        let mut used = Vec::new();
        for action in &step.actions {
            if !action.is_single() {
                return Err(fail("automation-action-form", id));
            }
            if let Some(path) = action.expect.as_ref().and_then(|e| e.path.as_ref()) {
                expr::jsonpath(path, &serde_json::Value::Null)?;
            }
            node_references(&action.to_node(), &mut used);
        }
        let connections = [
            step.ws.as_ref().map(ToNode::to_node),
            step.sse.as_ref().map(ToNode::to_node),
            step.sio.as_ref().map(ToNode::to_node),
            step.grpc.as_ref().map(ToNode::to_node),
            step.mqtt.as_ref().map(ToNode::to_node),
            step.mcp.as_ref().map(ToNode::to_node),
            step.graphql.as_ref().map(ToNode::to_node),
            step.soap.as_ref().map(ToNode::to_node),
        ];
        for node in connections.iter().flatten() {
            node_references(node, &mut used);
        }
        for (_, template) in &step.with.0 {
            used.extend(references(template));
        }
        if let Some(http) = &step.http {
            node_references(&http.to_node(), &mut used);
        }
        if let Some(overrides) = &step.overrides {
            node_references(&overrides.to_node(), &mut used);
        }
        for token in used {
            self.expression(&token, id)?;
        }
        for (name, extractor) in &step.extract.0 {
            if !is_name(name) || RESERVED.contains(&name.as_str()) {
                return Err(fail("automation-extract-name", id).arg("name", name.as_str()));
            }
            extract::check(extractor).map_err(|error| error.arg("step", id))?;
        }
        if let Some(path) = &step.collect {
            if is_xpath(path) {
                uf_soap::xpath::check(path).map_err(|error| error.arg("step", id))?;
            } else {
                expr::jsonpath(path, &serde_json::Value::Null)?;
            }
        }
        if let Some(paginate) = &step.paginate {
            paginate::check(step, paginate)?;
        }
        if let Some(reauth) = &step.reauth {
            let rerun = reauth.rerun.as_str();
            let target = find(&self.automation.steps, rerun);
            let single = target.is_some_and(|step| {
                step.group.is_none()
                    && step.branch.is_none()
                    && step.parallel.is_none()
                    && step.looping.is_none()
                    && step.paginate.is_none()
            });
            if !self.known.contains(rerun) || !single {
                return Err(fail("automation-reauth-step", id).arg("rerun", rerun));
            }
        }
        Ok(())
    }

    /// Contrôle les sorties qui s'écrivent avec cette étape, et sa condition d'arrêt.
    fn outputs(&mut self, step: &'a Step) -> Result<(), CoreError> {
        let id = step.id.as_str();
        // Un fichier alimenté en flux s'ouvre avant l'étape, hors de sa boucle.
        let streams = |output: &&Output| {
            !output.per_page && Source::parse(&output.from) == Ok(Source::Collected(id.to_owned()))
        };
        let loops = std::mem::take(&mut self.loops);
        for output in self.automation.outputs.iter().filter(streams) {
            self.file(output, id)?;
        }
        self.loops = loops;
        let inner = step.looping.as_ref().and_then(|_| self.loops.pop());
        for output in step.outputs.iter().filter(streams) {
            self.file(output, id)?;
        }
        self.loops.extend(inner);

        let known = self.known.insert(id);
        if let Some(condition) = step.paginate.as_ref().and_then(|p| p.stop_when.as_ref()) {
            self.expression(condition, id)?;
        }
        for output in &step.outputs {
            self.output(output, Some(id))?;
        }
        if known {
            self.known.remove(id);
        }
        Ok(())
    }

    fn file(&self, output: &Output, step: &str) -> Result<(), CoreError> {
        for token in references(&output.file) {
            self.expression(&token, step)?;
        }
        Ok(())
    }

    /// Contrôle une sortie, de l'étape `owner` ou de l'automatisation.
    fn output(&self, output: &Output, owner: Option<&str>) -> Result<(), CoreError> {
        let error = |code: &str| Err(output_error(code, output));
        if output.file.trim().is_empty() || output.file.ends_with(['/', '\\']) {
            return error("automation-output-file");
        }
        let Some(format) = output::format_of(output) else {
            return error("automation-output-format");
        };
        if output::separator(output).is_none() {
            return error("automation-output-separator");
        }
        if output.mode == Some(OutputMode::Append) && format == OutputFormat::Json {
            return error("automation-output-append");
        }
        let source = Source::parse(&output.from)?;
        if source == Source::All {
            // Le rapport n'existe qu'à la fin de l'automatisation.
            return if owner.is_some() || output.per_page {
                error("automation-output-from")
            } else {
                self.file(output, "")
            };
        }
        let Some(target) = source.step() else {
            return error("automation-output-from");
        };
        self.expression(&output.from, owner.unwrap_or(target))?;
        let Some(step) = find(&self.automation.steps, target) else {
            return error("automation-output-from");
        };
        if matches!(source, Source::Collected(_)) && step.collect.is_none() {
            return error("automation-output-from");
        }
        if output.per_page
            && (step.paginate.is_none() || owner.is_some_and(|owner| owner != target.as_str()))
        {
            return error("automation-output-per-page");
        }
        self.file(output, owner.unwrap_or(target))
    }

    fn expression(&self, source: &str, step: &str) -> Result<(), CoreError> {
        for reference in Expr::parse(source)?.references() {
            self.reference(reference, step)?;
        }
        Ok(())
    }

    fn reference(&self, reference: &Reference, step: &str) -> Result<(), CoreError> {
        let name = reference.segments.join(".");
        let error = |code: &str| Err(fail(code, step).arg("name", name.as_str()));
        let target = reference.segments.get(1).map_or("", String::as_str);
        let known = match reference.segments[0].as_str() {
            "steps" if self.known.contains(target) => true,
            "steps" if self.all.contains(target) => return error("automation-reference-later"),
            "inputs" => self.automation.inputs.iter().any(|i| i.name == target),
            "loop" => self.in_loop(&reference.segments[1..]),
            _ => false,
        };
        if known {
            Ok(())
        } else {
            error("automation-reference-unknown")
        }
    }

    /// `index`, `count` ou l'élément de la boucle visée par les `parent` de tête.
    fn in_loop(&self, segments: &[String]) -> bool {
        let up = segments.iter().take_while(|s| *s == "parent").count();
        let Some(item) = self.loops.iter().rev().nth(up) else {
            return false;
        };
        match segments.get(up).map(String::as_str) {
            Some("index" | "count") => true,
            Some(name) => *item == Some(name),
            None => false,
        }
    }
}

/// Champ de requête posé sur un groupe, qui n'en envoie pas lui-même.
fn request_field(step: &Step) -> Option<&'static str> {
    [
        ("override", step.overrides.is_some()),
        ("with", !step.with.0.is_empty()),
        ("timeoutMs", step.timeout_ms.is_some()),
        ("connectTimeoutMs", step.connect_timeout_ms.is_some()),
        ("rateLimit", step.rate_limit.is_some()),
        ("expect", step.expect.is_some()),
        ("extract", !step.extract.0.is_empty()),
        ("collect", step.collect.is_some()),
        ("paginate", step.paginate.is_some()),
        ("retry", step.retry.is_some()),
        ("reauth", step.reauth.is_some()),
        ("connection", step.connection.is_some()),
        ("actions", !step.actions.is_empty()),
    ]
    .into_iter()
    .find_map(|(field, present)| present.then_some(field))
}

fn has_token(node: &Node) -> bool {
    match node {
        Node::Scalar(scalar) => !token_names(&scalar.text).is_empty(),
        Node::Seq(items) => items.iter().any(has_token),
        Node::Map(map) => map.0.iter().any(|(_, value)| has_token(value)),
    }
}
