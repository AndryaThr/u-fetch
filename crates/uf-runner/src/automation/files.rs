//! Pagination et fichiers de sortie d'une exécution (plan 33) : les éléments de
//! `collect` partent dans leurs fichiers page par page, et ne sont gardés en
//! mémoire que si une expression ou un script les relit.

use std::time::Instant;

use serde_json::Value;
use uf_model::automation::{Automation, Output, OutputFormat, OutputMode, Paginate, Step};
use uf_model::node::Node;
use uf_model::record::ToNode;
use uf_model::{CoreError, ErrorArg};
use uf_vars::{Resolver, Scope, ScopeKind, mask, token_names};

use super::{
    AutoEvent, AutomationReport, Broken, Checkpoint, Halt, LoopSummary, Outcome, OutputResult,
    Runner, StepExecutor,
};
use crate::expr::is_reference;
use crate::output::{self, Content, Opening, Partial, Sink, Source};
use crate::paginate::{self, Position};
use crate::validate::fail;

/// Fichier alimenté par les éléments cumulés d'une étape.
struct Stream {
    step: String,
    /// Rang dans les sorties de l'automatisation ; `None` pour celles de l'étape.
    index: Option<usize>,
    output: Output,
    sink: Sink,
    /// L'étape est allée au bout : le fichier est entier.
    complete: bool,
}

#[derive(Default)]
pub(super) struct Files {
    streams: Vec<Stream>,
    /// `collected` est relu ailleurs que par un fichier alimenté en flux.
    pub(super) reads_collected: bool,
    /// Rang de la page en cours.
    pub page: Option<u32>,
    page_items: Vec<Value>,
    pub(super) resume: Option<Checkpoint>,
    /// Étape dont la reprise est enregistrée.
    saved: Option<String>,
    interrupted: bool,
    written: Vec<OutputResult>,
}

/// État d'un cumul, pour y revenir avant de rejouer une itération.
pub(super) struct Mark {
    collected: Option<usize>,
    count: Option<u64>,
    files: Result<Vec<Partial>, CoreError>,
}

/// Vrai si `output` est alimentée page par page par `collect` de l'étape `id`.
fn streams(output: &Output, id: &str) -> bool {
    !output.per_page
        && matches!(Source::parse(&output.from), Ok(Source::Collected(step)) if step == id)
}

/// Vrai si un texte de l'automatisation, hors fichiers alimentés en flux, cite
/// `collected`. Un doute garde les éléments en mémoire.
fn reads_collected(automation: &Automation) -> bool {
    fn strip(steps: &mut [Step]) {
        for step in steps {
            let id = step.id.clone();
            step.outputs.retain(|output| !streams(output, &id));
            if let Some(group) = &mut step.group {
                strip(&mut group.steps);
            }
        }
    }
    fn mentions(node: &Node) -> bool {
        match node {
            Node::Scalar(scalar) => scalar.text.contains("collected"),
            Node::Seq(items) => items.iter().any(mentions),
            Node::Map(map) => map.0.iter().any(|(_, value)| mentions(value)),
        }
    }
    let mut automation = automation.clone();
    automation.docs = None;
    strip(&mut automation.steps);
    automation.outputs.retain(|output| {
        !output.per_page && !matches!(Source::parse(&output.from), Ok(Source::Collected(_)))
    });
    mentions(&automation.to_node())
}

impl Files {
    pub fn new(
        automation: &Automation,
        executor: &dyn StepExecutor,
        resume: Option<Checkpoint>,
    ) -> Result<Self, CoreError> {
        if resume.is_none() {
            executor.checkpoint(None)?;
        }
        Ok(Self {
            reads_collected: reads_collected(automation)
                || executor.scripts_read_collected(automation),
            saved: resume.as_ref().map(|checkpoint| checkpoint.step.clone()),
            resume,
            ..Self::default()
        })
    }

    /// Fichiers propres à une branche parallèle ou à une itération concurrente :
    /// aucun flux n'est ouvert, seuls les réglages communs sont repris.
    pub(super) fn fork(reads_collected: bool) -> Self {
        Self {
            reads_collected,
            ..Self::default()
        }
    }

    /// Rassemble les fichiers d'une branche après la jonction.
    pub(super) fn absorb(&mut self, mut other: Files) {
        self.streams.append(&mut other.streams);
        self.written.append(&mut other.written);
        self.interrupted |= other.interrupted;
        if self.saved.is_none() {
            self.saved = other.saved;
        }
        if self.resume.is_none() {
            self.resume = other.resume;
        }
        if self.page.is_none() {
            self.page = other.page;
        }
        self.page_items.append(&mut other.page_items);
    }
}

/// Valeur reçue d'un serveur ou d'un fichier, sans rien qui change de dossier.
fn file_part(text: &str) -> String {
    let safe: String = text
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    if safe.chars().all(|c| c == '.') {
        safe.replace('.', "_")
    } else {
        safe
    }
}

/// Ajoute le numéro de page au nom : `a/liste.json` → `a/liste-2.json`.
fn numbered(file: &str, page: u64) -> String {
    let name = file.rfind(['/', '\\']).map_or(0, |at| at + 1);
    match file[name..].rfind('.').filter(|&at| at > 0) {
        Some(dot) => {
            let (stem, extension) = file.split_at(name + dot);
            format!("{stem}-{page}{extension}")
        }
        None => format!("{file}-{page}"),
    }
}

impl Runner<'_> {
    /// Nom d'un fichier de sortie, variables remplacées.
    fn file_name(&self, output: &Output) -> Result<String, CoreError> {
        // Une valeur littérale n'est pas développée à son tour.
        let mut values = Scope::literal(ScopeKind::Local, "file");
        for token in token_names(&output.file) {
            let value = if is_reference(&token) {
                let (text, _) = self.context.render(&token)?;
                Some(if token.starts_with("inputs.") {
                    text
                } else {
                    file_part(&text)
                })
            } else if token.starts_with('$') {
                None
            } else {
                Some(self.executor.variable(&token)?.ok_or_else(|| {
                    CoreError::new("automation-value-missing").arg("name", token.as_str())
                })?)
            };
            values.vars.extend(value.map(|value| (token, value.into())));
        }
        Ok(Resolver::new(vec![values]).render(&output.file)?.text)
    }

    fn open(&self, output: &Output, resume: Option<&Partial>) -> Result<Sink, CoreError> {
        let format = output::format_of(output).unwrap_or(OutputFormat::Raw);
        let file = match resume {
            Some(partial) => partial.file.clone(),
            None => self.file_name(output)?,
        };
        let (name, target) = self.executor.create(&Opening {
            file: &file,
            mode: output.mode.unwrap_or(OutputMode::Overwrite),
            resume,
        })?;
        Sink::new(output, format, name, target, resume)
    }

    /// Remet à zéro ce que `collect` a cumulé et ouvre les fichiers qui l'attendent.
    pub(super) fn open_streams(
        &mut self,
        step: &Step,
        resume: Option<&Checkpoint>,
    ) -> Result<(), CoreError> {
        if step.collect.is_none() {
            return Ok(());
        }
        let shared = self.automation.outputs.iter().enumerate();
        let wanted: Vec<(Option<usize>, Output)> = shared
            .map(|(index, output)| (Some(index), output))
            .chain(step.outputs.iter().map(|output| (None, output)))
            .filter(|(_, output)| streams(output, &step.id))
            .map(|(index, output)| (index, output.clone()))
            .collect();
        let keep = self.files.reads_collected || wanted.is_empty();
        let output = self.context.output(&step.id);
        output.collected = keep.then(|| Value::Array(Vec::new()));
        output.count = Some(resume.map_or(0, |checkpoint| checkpoint.items));
        for (rank, (index, output)) in wanted.into_iter().enumerate() {
            let known =
                self.files.streams.iter_mut().find(|stream| {
                    stream.step == step.id && index.is_some() && stream.index == index
                });
            if let Some(stream) = known {
                stream.complete = false;
                stream.sink.restart(&stream.output)?;
                continue;
            }
            let partial = resume.and_then(|checkpoint| checkpoint.files.get(rank));
            let sink = self.open(&output, partial)?;
            self.files.streams.push(Stream {
                step: step.id.clone(),
                index,
                output,
                sink,
                complete: false,
            });
        }
        Ok(())
    }

    /// Envoie les éléments d'une réponse aux fichiers qui les attendent.
    pub(super) fn stream(&mut self, step: &Step, items: Vec<Value>) -> Result<(), CoreError> {
        let secrets = self.context.secrets();
        for stream in &mut self.files.streams {
            if stream.step == step.id {
                stream.sink.write(&items, secrets)?;
            }
        }
        if self.files.page.is_some() {
            self.files.page_items = items;
        }
        Ok(())
    }

    /// Fin du cumul d'une étape : ses propres fichiers sont mis en place, ceux de
    /// l'automatisation attendent sa fin.
    pub(super) fn close_streams(&mut self, step: &Step, complete: bool) -> Result<(), CoreError> {
        let keep = self.files.saved.as_deref() == Some(&step.id);
        let mut committed = false;
        let mut at = 0;
        while at < self.files.streams.len() {
            let stream = &mut self.files.streams[at];
            if stream.step != step.id {
                at += 1;
            } else if stream.index.is_some() {
                stream.complete = complete;
                at += 1;
            } else {
                let stream = self.files.streams.remove(at);
                if !complete {
                    stream.sink.abandon(keep);
                    continue;
                }
                committed = true;
                self.commit(stream.sink)?;
            }
        }
        if committed && keep {
            // Un fichier en place ne se reprend plus.
            self.files.saved = None;
            self.executor.checkpoint(None)?;
        }
        Ok(())
    }

    fn commit(&mut self, sink: Sink) -> Result<(), CoreError> {
        let (file, items) = (sink.file.clone(), sink.items);
        let bytes = sink.commit()?;
        self.wrote(file, items, bytes);
        Ok(())
    }

    fn wrote(&mut self, file: String, items: u64, bytes: u64) {
        self.files.written.push(OutputResult {
            file: mask(&file, self.context.secrets()),
            items: items as f64,
            bytes: bytes as f64,
            error: None,
        });
    }

    pub(super) fn mark(&mut self, step: &Step) -> Mark {
        let files = self
            .files
            .streams
            .iter_mut()
            .filter(|stream| stream.step == step.id)
            .map(|stream| stream.sink.checkpoint())
            .collect();
        let output = self.context.output(&step.id);
        Mark {
            collected: output
                .collected
                .as_ref()
                .and_then(Value::as_array)
                .map(Vec::len),
            count: output.count,
            files,
        }
    }

    pub(super) fn rollback(&mut self, step: &Step, mark: &Mark) -> Result<(), CoreError> {
        let output = self.context.output(&step.id);
        if let (Some(Value::Array(items)), Some(length)) = (&mut output.collected, mark.collected) {
            items.truncate(length);
        }
        output.count = mark.count;
        let files = mark.files.as_ref().map_err(Clone::clone)?;
        let streams = self.files.streams.iter_mut();
        for (stream, partial) in streams.filter(|s| s.step == step.id).zip(files) {
            stream.sink.rollback(&stream.output, partial)?;
        }
        Ok(())
    }

    // --- Pages ---

    /// Parcourt les pages d'une étape et publie son bilan ; vrai si elle échoue.
    pub(super) fn paginated(&mut self, step: &Step, paginate: &Paginate) -> Result<bool, Halt> {
        let start = Instant::now();
        let resumed = self
            .files
            .resume
            .take_if(|checkpoint| checkpoint.step == step.id);
        let mut summary = LoopSummary {
            pages: true,
            ..LoopSummary::default()
        };
        let mut ran = match step.looping {
            // La boucle a déjà ouvert les fichiers, communs à ses itérations.
            Some(_) => Ok(()),
            None => self
                .open_streams(step, resumed.as_ref())
                .map_err(Broken::from),
        };
        if ran.is_ok() {
            ran = self.pages(step, paginate, resumed, &mut summary);
        }
        self.files.page = None;
        self.files.page_items = Vec::new();
        if step.looping.is_none()
            && let Err(error) = self.close_streams(step, ran.is_ok())
        {
            ran = Err(error.into());
        }
        self.files.interrupted = ran.is_err();
        self.conclude(step, start, summary, ran)
    }

    fn pages(
        &mut self,
        step: &Step,
        paginate: &Paginate,
        resumed: Option<Checkpoint>,
        summary: &mut LoopSummary,
    ) -> Result<(), Broken> {
        // Une reprise refait les étapes d'avant, mais ni une boucle à moitié faite
        // ni des éléments qu'il faudrait relire.
        let resumable = self.context.loops.is_empty() && !self.files.reads_collected;
        let (mut position, mut index) = match resumed {
            Some(checkpoint) => (checkpoint.position, checkpoint.pages),
            None => (Position::first(paginate), 0),
        };
        loop {
            self.halted()?;
            self.files.page = Some(index);
            let output = self.context.output(&step.id);
            output.response = None;
            output.page = Some(position.clone());
            self.emit(AutoEvent::Iteration {
                step: step.id.clone(),
                index,
                page: true,
                count: paginate.max_pages,
                attempt: 1,
            });
            let failed = self.request(step)?;
            index += 1;
            summary.iterations = index;
            if failed {
                summary.failed += 1;
                return Err(Broken::Iteration);
            }
            if self.context.output(&step.id).response.is_none() {
                // Un script a annulé l'envoi : aucune réponse n'indique la suite.
                return Ok(());
            }
            self.write_page(step, position.number)?;
            if let Some(condition) = &paginate.stop_when
                && self.test(condition)?
            {
                return Ok(());
            }
            if paginate.max_pages.is_some_and(|max| index >= max) {
                return Ok(());
            }
            let items =
                paginate::counts(step.collect.as_deref()).then_some(self.files.page_items.len());
            let output = self.context.output(&step.id);
            let response = output.response.as_ref().expect("réponse vérifiée");
            let Some(next) = position.next(step, paginate, response, items)? else {
                return Ok(());
            };
            position = next;
            if resumable {
                self.save(step, &position, index)?;
            }
        }
    }

    /// Enregistre la page à demander après une interruption.
    fn save(&mut self, step: &Step, position: &Position, pages: u32) -> Result<(), CoreError> {
        let streams = self.files.streams.iter_mut();
        let files = streams
            .filter(|stream| stream.step == step.id)
            .map(|stream| stream.sink.checkpoint())
            .collect::<Result<_, _>>()?;
        let checkpoint = Checkpoint {
            step: step.id.clone(),
            position: position.clone(),
            pages,
            items: self.context.output(&step.id).count.unwrap_or(0),
            files,
        };
        let names = checkpoint.files.iter().map(|partial| &partial.file);
        let texts = names.chain(&position.cursor).chain(&position.url);
        let secrets = self.context.secrets();
        // Un curseur ou un lien qui contient un secret n'est pas écrit.
        let secret = texts
            .into_iter()
            .any(|text| mask(text, secrets) != text.as_str());
        let state = (!secret).then_some(&checkpoint);
        // Sans reprise possible, l'export continue quand même.
        let saved = self.executor.checkpoint(state).is_ok() && !secret;
        self.files.saved = saved.then(|| step.id.clone());
        Ok(())
    }

    // --- Fichiers écrits d'un coup ---

    /// Fichiers d'une étape terminée, hors flux et pages.
    pub(super) fn write_step(&mut self, step: &Step) -> Result<(), CoreError> {
        for output in &step.outputs {
            if !output.per_page && !streams(output, &step.id) {
                self.write_output(output, None)?;
            }
        }
        Ok(())
    }

    /// Fichiers alimentés par `collect`, écrits d'un coup depuis le contexte
    /// (boucle dont les itérations concurrentes sont réunies après coup).
    pub(super) fn write_collected_step(&mut self, step: &Step) -> Result<(), CoreError> {
        for output in &step.outputs {
            if !output.per_page && streams(output, &step.id) {
                self.write_output(output, None)?;
            }
        }
        Ok(())
    }

    /// Fichiers `perPage` de la page reçue.
    fn write_page(&mut self, step: &Step, number: u64) -> Result<(), CoreError> {
        let automation = self.automation;
        for output in automation.outputs.iter().chain(&step.outputs) {
            if output.per_page && Source::parse(&output.from)?.step() == Some(&step.id) {
                self.write_output(output, Some(number))?;
            }
        }
        Ok(())
    }

    fn write_output(&mut self, output: &Output, page: Option<u64>) -> Result<(), CoreError> {
        let missing =
            || CoreError::new("automation-value-missing").arg("name", output.from.as_str());
        let content = match Source::parse(&output.from)? {
            Source::Body(id) => {
                let response = self.context.step(&id).and_then(|out| out.response.as_ref());
                Content::Bytes(response.ok_or_else(missing)?.body.clone())
            }
            Source::Collected(_) if page.is_some() => {
                Content::Value(Value::Array(self.files.page_items.clone()))
            }
            Source::Collected(id) => {
                let path = ["steps".to_owned(), id, "collected".to_owned()];
                Content::Value(crate::expr::Names::get(&self.context, &path).ok_or_else(missing)?)
            }
            Source::Value(expr) => {
                let value = expr.eval(&self.context);
                if value.is_null() {
                    return Err(missing());
                }
                Content::Value(value)
            }
            Source::All => return Ok(()),
        };
        self.write_content(output, content, page)
    }

    fn write_content(
        &mut self,
        output: &Output,
        content: Content,
        page: Option<u64>,
    ) -> Result<(), CoreError> {
        let mut file = self.file_name(output)?;
        if let Some(page) = page
            && !token_names(&output.file)
                .iter()
                .any(|token| token.contains(".page."))
        {
            file = numbered(&file, page);
        }
        let (name, target) = self.executor.create(&Opening {
            file: &file,
            mode: output.mode.unwrap_or(OutputMode::Overwrite),
            resume: None,
        })?;
        let format = output::format_of(output).unwrap_or(OutputFormat::Raw);
        let secrets = self.context.secrets();
        let (items, bytes) =
            output::write_all(output, format, name.clone(), target, content, secrets)?;
        self.wrote(name, items, bytes);
        Ok(())
    }

    /// Fin de l'exécution : met en place les fichiers entiers si elle est allée au
    /// bout, garde les autres pour une reprise ou les abandonne.
    pub(super) fn close_outputs(&mut self, finished: bool) -> Vec<OutputResult> {
        let automation = self.automation;
        let mut streams = std::mem::take(&mut self.files.streams);
        for (index, output) in automation.outputs.iter().enumerate() {
            let stream = streams
                .iter()
                .position(|stream| stream.index == Some(index))
                .map(|at| streams.remove(at));
            let Ok(source) = Source::parse(&output.from) else {
                continue;
            };
            let written = match stream {
                Some(stream) if finished && stream.complete => self.commit(stream.sink),
                Some(stream) => {
                    stream
                        .sink
                        .abandon(self.files.saved.as_ref() == Some(&stream.step));
                    if !finished {
                        continue;
                    }
                    Err(fail("automation-output-incomplete", &stream.step))
                }
                None if !finished || output.per_page || matches!(source, Source::All) => continue,
                None => {
                    // Une étape ignorée n'a rien à écrire.
                    let ran = source.step().and_then(|id| self.context.step(id));
                    let empty = ran.is_none_or(|out| {
                        matches!(source, Source::Collected(_)) && out.collected.is_none()
                    });
                    if empty {
                        continue;
                    }
                    self.write_output(output, None)
                }
            };
            if let Err(error) = written {
                self.unwritten(output, error);
            }
        }
        for stream in streams {
            let keep = self.files.saved.as_ref() == Some(&stream.step);
            stream.sink.abandon(keep);
        }
        if finished && !self.files.interrupted {
            // Au pire, une reprise inutile reste proposée.
            let _ = self.executor.checkpoint(None);
        }
        std::mem::take(&mut self.files.written)
    }

    fn unwritten(&mut self, output: &Output, mut error: CoreError) {
        let secrets = self.context.secrets();
        for arg in error.args.values_mut() {
            if let ErrorArg::Text(text) = arg {
                *text = mask(text, secrets);
            }
        }
        self.files.written.push(OutputResult {
            file: output.file.clone(),
            items: 0.0,
            bytes: 0.0,
            error: Some(error),
        });
    }

    /// Écrit le rapport complet (`from: all`), même après un échec.
    pub(super) fn write_report(&mut self, report: &mut AutomationReport) {
        let automation = self.automation;
        for output in &automation.outputs {
            if !matches!(Source::parse(&output.from), Ok(Source::All)) {
                continue;
            }
            let content = Content::Value(serde_json::to_value(&*report).unwrap_or_default());
            if let Err(error) = self.write_content(output, content, None) {
                self.unwritten(output, error);
                if report.outcome == Outcome::Passed {
                    report.outcome = Outcome::Failed;
                }
            }
            report.outputs.append(&mut self.files.written);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_numbered_and_stay_in_their_folder() {
        assert_eq!(numbered("a.b/liste.json", 2), "a.b/liste-2.json");
        assert_eq!(numbered("a.b/liste", 2), "a.b/liste-2");
        assert_eq!(numbered(".env", 1), ".env-1");
        assert_eq!(file_part("../../a:b\n"), ".._.._a_b_");
        assert_eq!(file_part(".."), "__");
        assert_eq!(file_part("été.csv"), "été.csv");
    }
}
