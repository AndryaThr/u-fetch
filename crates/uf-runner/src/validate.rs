//! Contrôle d'une automatisation avant son exécution (plans 31 et 32) : formes
//! d'étape et de boucle, identifiants, expressions, extracteurs et références.

use std::collections::HashSet;

use uf_model::CoreError;
use uf_model::automation::{Automation, Loop, LoopSource, Step};
use uf_model::node::{Map, Node};
use uf_model::record::ToNode;
use uf_vars::token_names;

use crate::automation::references;
use crate::expr::{self, Expr, Reference};
use crate::extract;
use crate::items::Format;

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

/// Clés du format prévues par le plan 33, pas encore exécutées.
const PLANNED: [&str; 3] = ["paginate", "outputs", "saveTo"];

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

fn planned(extra: &Map) -> Result<(), CoreError> {
    match PLANNED.into_iter().find(|key| extra.get(key).is_some()) {
        Some(key) => Err(CoreError::new("automation-unsupported").arg("field", key)),
        None => Ok(()),
    }
}

/// Étape `id`, où qu'elle soit dans les groupes.
pub(crate) fn find<'a>(steps: &'a [Step], id: &str) -> Option<&'a Step> {
    steps.iter().find_map(|step| {
        if step.id == id {
            return Some(step);
        }
        find(&step.group.as_ref()?.steps, id)
    })
}

/// Identifiants des étapes, groupes compris.
fn ids<'a>(steps: &'a [Step], out: &mut Vec<&'a str>) {
    for step in steps {
        out.push(&step.id);
        if let Some(group) = &step.group {
            ids(&group.steps, out);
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
    planned(&automation.extra)?;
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
    Checker {
        automation,
        all: seen,
        known: HashSet::new(),
        loops: Vec::new(),
    }
    .steps(&automation.steps)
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
        planned(&step.extra)?;
        let forms = [
            step.request.is_some(),
            step.http.is_some(),
            step.group.is_some(),
        ];
        if forms.into_iter().filter(|form| *form).count() != 1 {
            return Err(fail("automation-step-form", id));
        }
        if let Some(condition) = &step.condition {
            self.expression(condition, id)?;
        }
        if let Some(looping) = &step.looping {
            self.open(looping, id)?;
        }
        match &step.group {
            Some(group) => {
                if group.steps.is_empty() {
                    return Err(fail("automation-group-empty", id));
                }
                if let Some(field) = request_field(step) {
                    return Err(fail("automation-group-field", id).arg("field", field));
                }
                self.steps(&group.steps)?;
            }
            None => self.request(step)?,
        }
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
        Ok(())
    }

    /// Contrôle ce qui est propre à une étape qui envoie une requête.
    fn request(&self, step: &Step) -> Result<(), CoreError> {
        let id = step.id.as_str();
        if step.overrides.is_some() && step.request.is_none() {
            return Err(fail("automation-override-orphan", id));
        }
        let mut used = Vec::new();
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
            expr::jsonpath(path, &serde_json::Value::Null)?;
        }
        if let Some(reauth) = &step.reauth {
            let rerun = reauth.rerun.as_str();
            let target = find(&self.automation.steps, rerun);
            let single = target.is_some_and(|step| step.group.is_none() && step.looping.is_none());
            if !self.known.contains(rerun) || !single {
                return Err(fail("automation-reauth-step", id).arg("rerun", rerun));
            }
        }
        Ok(())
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
        ("retry", step.retry.is_some()),
        ("reauth", step.reauth.is_some()),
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
