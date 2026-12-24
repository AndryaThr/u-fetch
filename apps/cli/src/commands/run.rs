//! `ufetch run` : collection, dossier, requête, automatisation, ou collection
//! Postman sans conversion.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use uf_core::CoreError;
use uf_core::EntryKind;
use uf_core::automation::{self, AutoEvent, Control, Launch, Outcome, StepResult, StepState};
use uf_core::collections::{Collections, expand_home, new_id};
use uf_core::runner::{self, Kept, RunData, RunEvent, RunReport, RunRequest, report};
use uf_core::secrets::{MemSecretStore, SecretStore};
use uf_core::watch_run::{self, WatchEvent, WatchRecord, WatchRun, WatchTarget};
use uf_model::automation::{Automation, Output, Step};
use uf_model::collection::{Environment, FORMAT, Variable};
use uf_model::node::Map;
use uf_store::file::Kind;

use super::send::sendable;
use super::write;
use crate::args::{Reporter, RunArgs};
use crate::session::{self, Session, from_env};
use crate::ui::{Tone, Ui, size};
use crate::{FAILED, INTERRUPTED, Stop};

/// Colore la marque en tête de chaque ligne d'un résultat.
fn painted(ui: &Ui, text: &str) -> String {
    text.trim_end()
        .lines()
        .map(|line| {
            let start = line.trim_start();
            let tone = match start.chars().next() {
                Some('✓') => Tone::Good,
                Some('✗') => Tone::Bad,
                Some('-') => Tone::Dim,
                _ => return format!("{line}\n"),
            };
            let indent = &line[..line.len() - start.len()];
            let mark: String = start.chars().take(1).collect();
            let rest: String = start.chars().skip(1).collect();
            format!("{indent}{}{rest}\n", ui.paint(tone, &mark))
        })
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Collection importée d'un autre outil, le temps d'une exécution.
struct Imported {
    dir: tempfile::TempDir,
    collections: Collections,
    secrets: Arc<dyn SecretStore>,
}

/// Un fichier qui n'est pas des nôtres : `ufetch run catalogue.postman.json`.
fn foreign(target: &str) -> Result<Option<Imported>, CoreError> {
    let path = expand_home(target);
    if !path.is_file() {
        return Ok(None);
    }
    let ours = session::locate(target, &Collections::in_memory()?).is_ok_and(|place| {
        place
            .inside
            .is_none_or(|inside| Kind::of(&inside).is_some())
    });
    if ours {
        return Ok(None);
    }
    let import = uf_core::import::preview_one(&uf_core::import::read_input(&path)?)?;
    let dir = tempfile::tempdir().map_err(|error| super::io_error(&path, &error))?;
    uf_core::import::materialize(&import, dir.path())?;
    if let Some(folder) = path.parent() {
        uf_core::import::copy_body_files(&import, folder, dir.path())?;
    }
    let secrets = MemSecretStore::new();
    let id = session::collection_id(dir.path())?;
    uf_core::import::store_secrets(&secrets, &id, &import)?;
    Ok(Some(Imported {
        dir,
        collections: session::collections()?,
        secrets: Arc::new(secrets),
    }))
}

/// Requêtes à envoyer sous `inside`, dans l'ordre de l'arbre.
fn requests(session: &Session, inside: Option<&str>) -> Result<Vec<String>, CoreError> {
    let entries = session.tree.snapshot().entries;
    let wanted = inside.map(|inside| {
        let path = session.tree.path_of_id(inside);
        path.unwrap_or_else(|| inside.to_owned())
    });
    let paths = entries.iter().filter(|entry| sendable(entry.kind));
    let found: Vec<String> = match &wanted {
        None => paths.map(|entry| entry.path.clone()).collect(),
        Some(wanted) => {
            let folder = wanted
                .trim_end_matches("_folder.yaml")
                .trim_end_matches('/');
            let prefix = format!("{folder}/");
            paths
                .filter(|entry| entry.path == *wanted || entry.path.starts_with(&prefix))
                .map(|entry| entry.path.clone())
                .collect()
        }
    };
    if found.is_empty() {
        let target = wanted.unwrap_or_else(|| session.tree.root().display().to_string());
        return Err(CoreError::new("cli-nothing-to-run").arg("target", target));
    }
    Ok(found)
}

fn read_data(path: &Path) -> Result<RunData, CoreError> {
    let bytes = std::fs::read(path).map_err(|error| super::io_error(path, &error))?;
    let json = path.extension().is_some_and(|ext| ext == "json");
    Ok(RunData {
        format: if json { "json" } else { "csv" }.into(),
        name: path.display().to_string(),
        text: String::from_utf8_lossy(&bytes).into_owned(),
    })
}

/// Écrit les rapports demandés ; un chemin d'export suffit à demander le sien.
fn reports(ui: &Ui, args: &RunArgs, report: &RunReport) -> Result<(), CoreError> {
    if let Some(dir) = &args.report_dir {
        let dir = expand_home(&dir.to_string_lossy());
        std::fs::create_dir_all(&dir).map_err(|error| super::io_error(&dir, &error))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|done| done.as_secs())
            .unwrap_or(0);
        for (reporter, extension) in [(Reporter::Json, "json"), (Reporter::Html, "html")] {
            let text = runner::format_report(report, reporter.code(), &ui.words)?;
            let path = dir.join(format!("report-{stamp}.{extension}"));
            write(&path, text.as_bytes())?;
            ui.note(&ui.text("report-written", &[("file", &path.display().to_string())]));
        }
    }
    let files: [(Reporter, &Option<PathBuf>, &str); 3] = [
        (
            Reporter::Json,
            &args.reporter_json_export,
            "ufetch-report.json",
        ),
        (
            Reporter::Junit,
            &args.reporter_junit_export,
            "ufetch-report.xml",
        ),
        (
            Reporter::Html,
            &args.reporter_html_export,
            "ufetch-report.html",
        ),
    ];
    for (reporter, file, fallback) in files {
        if file.is_none() && !args.reporters.contains(&reporter) {
            continue;
        }
        let path = file.clone().unwrap_or_else(|| PathBuf::from(fallback));
        let path = expand_home(&path.to_string_lossy());
        let text = runner::format_report(report, reporter.code(), &ui.words)?;
        write(&path, text.as_bytes())?;
        ui.note(&ui.text("report-written", &[("file", &path.display().to_string())]));
    }
    Ok(())
}

pub fn run(ui: &Ui, args: &RunArgs) -> Result<(), Stop> {
    if !args.watch && (!args.watch_path.is_empty() || args.interval.is_some()) {
        return Err(Stop::usage(CoreError::new("cli-watch-required")));
    }
    let imported = foreign(&args.target)?;
    let (session, inside) = match &imported {
        Some(imported) => (
            Session::open(
                imported.dir.path(),
                &args.context,
                Collections::in_memory()?,
                Some(imported.secrets.clone()),
            )?,
            None,
        ),
        None => {
            let collections = session::collections()?;
            let place = session::locate(&args.target, &collections)?;
            let session = Session::open(&place.root, &args.context, collections, None)?;
            (session, place.inside)
        }
    };
    let result = if args.watch {
        run_watch(ui, args, &session, inside.as_deref())
    } else {
        match &inside {
            Some(path) if Kind::of(path) == Some(Kind::Automation) => {
                run_automation(ui, args, &session, path)
            }
            _ => run_requests(ui, args, &session, inside.as_deref()),
        }
    };
    // Un fichier ouvert empêcherait de supprimer le dossier sous Windows.
    session.tree.close();
    if let Some(imported) = imported {
        drop(imported.collections);
        let _ = imported.dir.close();
    }
    result
}

fn run_requests(
    ui: &Ui,
    args: &RunArgs,
    session: &Session,
    inside: Option<&str>,
) -> Result<(), Stop> {
    let automation_only = [
        (
            "--input",
            !args.input.is_empty() || !args.input_from_env.is_empty(),
        ),
        ("--from-step", args.from_step.is_some()),
        ("--resume", args.resume),
        ("--output", args.output.is_some()),
    ];
    if let Some((option, _)) = automation_only.iter().find(|(_, given)| *given) {
        return Err(Stop::usage(
            CoreError::new("cli-automation-only").arg("option", *option),
        ));
    }
    let data = args
        .iteration_data
        .as_ref()
        .map(|path| read_data(&expand_home(&path.to_string_lossy())))
        .transpose()?;
    let environment = session.environment(&args.context);
    let mut plan = runner::build_plan(
        &session.tree,
        &RunRequest {
            items: requests(session, inside)?,
            iterations: args.iterations.unwrap_or(1),
            data,
            delay_ms: args.delay_request,
            persist_variables: args.context.persist_variables,
            bail: args.bail,
            environment: environment.clone(),
        },
    )?;
    if let (None, Some(data)) = (args.iterations, &plan.data) {
        plan.iterations = u32::try_from(data.rows().len()).unwrap_or(u32::MAX).max(1);
    }
    let live = ui.human() && args.reporters.contains(&Reporter::Cli);
    let kept: Arc<Kept> = Arc::default();
    let pipeline = session.pipeline();
    let report = runner::run(
        &pipeline,
        &plan,
        &new_id(),
        session.cancel.clone(),
        kept.clone(),
        |event| {
            ui.event(event);
            if let RunEvent::ItemDone { result, .. } = event
                && live
                && (!ui.quiet || !result.passed())
            {
                ui.line(&painted(ui, &report::cli_result(result, &ui.words)));
            }
        },
    );
    if live {
        ui.line(&format!("\n{}", summary(ui, &report)));
    }
    if ui.format == crate::args::OutputFormat::Json {
        ui.data(&report);
    }
    reports(ui, args, &report)?;
    if let Some(file) = &args.export_environment {
        export_environment(session, environment.as_deref(), &kept, file)?;
    }
    if session.interrupted() {
        return Err(Stop::code(INTERRUPTED));
    }
    outcome(&report)
}

fn summary(ui: &Ui, report: &RunReport) -> String {
    let tone = if report.summary.failed == 0 {
        Tone::Good
    } else {
        Tone::Bad
    };
    ui.paint(tone, &report::cli_summary(&report.summary, &ui.words))
}

fn outcome(report: &RunReport) -> Result<(), Stop> {
    if report.summary.failed == 0 {
        Ok(())
    } else {
        Err(Stop::code(FAILED))
    }
}

/// Environnement après l'exécution, au format Postman ; sans valeur secrète.
fn export_environment(
    session: &Session,
    environment: Option<&str>,
    kept: &Kept,
    file: &Path,
) -> Result<(), CoreError> {
    let (name, values) = session.pipeline().environment_after(environment, kept)?;
    let environment = Environment {
        variables: values
            .into_iter()
            .map(|(name, value)| Variable {
                name,
                value: Some(value.text),
                secret: value.secret,
                enabled: true,
                description: None,
                extra: Map::new(),
            })
            .collect(),
        name,
        format: FORMAT,
        id: new_id(),
        color: None,
        protected: false,
        extra: Map::new(),
    };
    let text = uf_core::convert::postman::export_environment(&environment);
    write(&expand_home(&file.to_string_lossy()), text.as_bytes())
}

/// Premier fichier de sortie, remplacé par `--output` ; son format suit l'extension.
fn redirect(automation: &mut Automation, file: &Path) -> Result<String, CoreError> {
    fn first(steps: &mut [Step]) -> Option<&mut Output> {
        steps.iter_mut().find_map(|step| match &mut step.group {
            Some(group) => first(&mut group.steps),
            None => step.outputs.first_mut(),
        })
    }
    let path = std::path::absolute(expand_home(&file.to_string_lossy()))
        .map_err(|error| super::io_error(file, &error))?;
    let output = match automation.outputs.first_mut() {
        Some(output) => Some(output),
        None => first(&mut automation.steps),
    };
    let output = output.ok_or_else(|| CoreError::new("cli-output-none"))?;
    output.file = path.to_string_lossy().into_owned();
    output.format = None;
    Ok(output.file.clone())
}

fn run_automation(ui: &Ui, args: &RunArgs, session: &Session, path: &str) -> Result<(), Stop> {
    let requests_only = [
        ("--iterations", args.iterations.is_some()),
        ("--iteration-data", args.iteration_data.is_some()),
        ("--delay-request", args.delay_request > 0),
        ("--export-environment", args.export_environment.is_some()),
    ];
    if let Some((option, _)) = requests_only.iter().find(|(_, given)| *given) {
        return Err(Stop::usage(
            CoreError::new("cli-requests-only").arg("option", *option),
        ));
    }
    let mut automation = session.tree.read_automation(path)?;
    let mut pipeline = session.pipeline();
    if let Some(file) = &args.output {
        pipeline.overrides.output = Some(redirect(&mut automation, file)?);
    }
    automation::check(&automation)?;
    let mut launch = Launch {
        run_id: new_id(),
        from_step: args.from_step.clone(),
        ..Launch::default()
    };
    for pair in &args.input {
        launch.inputs.insert(pair.name.clone(), pair.value.clone());
    }
    for pair in &args.input_from_env {
        launch
            .inputs
            .insert(pair.name.clone(), from_env(&pair.value)?);
    }
    let environment = session.environment(&args.context);
    if args.resume {
        launch.resume =
            automation::resume_point(&session.tree, &automation, &launch, environment.as_deref())?;
        if launch.resume.is_none() {
            return Err(CoreError::new("automation-resume-none").into());
        }
    }
    let live = ui.human() && args.reporters.contains(&Reporter::Cli);
    let control = Control::new();
    let done = std::sync::atomic::AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        // Ctrl+C arrête aussi une attente entre deux étapes.
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                if session.interrupted() {
                    control.stop();
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let result = automation::execute(
            &pipeline,
            &automation,
            launch,
            environment,
            &control,
            &mut |event| {
                ui.event(event);
                if let AutoEvent::StepDone { result } = event
                    && live
                    && let Some(text) = step_line(ui, result)
                {
                    ui.line(&painted(ui, &text));
                }
            },
        );
        done.store(true, Ordering::SeqCst);
        result
    });
    let (full, _) = result?;
    let report = full.to_run_report();
    if live {
        ui.line(&format!("\n{}", summary(ui, &report)));
        for output in &full.outputs {
            let line = match &output.error {
                Some(error) => format!("✗ {} — {}", output.file, ui.words.error(error)),
                None => format!(
                    "✓ {}",
                    ui.text(
                        "output-written",
                        &[
                            ("file", &output.file),
                            ("items", &format!("{:.0}", output.items)),
                            ("size", &size(ui, output.bytes)),
                        ],
                    )
                ),
            };
            ui.line(&painted(ui, &line));
        }
    }
    if ui.format == crate::args::OutputFormat::Json {
        ui.data(&full);
    }
    reports(ui, args, &report)?;
    if full.outcome == Outcome::Stopped {
        if let Ok(Some(_)) = automation::resumable(&session.tree, &automation.id) {
            ui.note(&ui.text("resume-hint", &[]));
        }
        return Err(Stop::code(INTERRUPTED));
    }
    match full.outcome {
        Outcome::Passed => Ok(()),
        _ => Err(Stop::code(FAILED)),
    }
}

/// Ligne d'une étape. Les itérations réussies ne s'affichent qu'avec `--verbose` :
/// le bilan de la boucle les résume.
fn step_line(ui: &Ui, result: &StepResult) -> Option<String> {
    let failed = result.state.failed();
    if (ui.quiet || (!result.iteration.is_empty() && !ui.verbose)) && !failed {
        return None;
    }
    let mut text = report::cli_result(&result.to_item(0), &ui.words);
    // Une boucle en échec n'a pas d'erreur à elle : celle-ci est dans l'itération.
    if failed && text.starts_with('✓') {
        text.replace_range(..'✓'.len_utf8(), "✗");
    }
    if result.state != StepState::Skipped
        && let Some(summary) = &result.summary
    {
        let id = if summary.pages { "pages" } else { "iterations" };
        let mut detail = ui.text(id, &[("count", &summary.iterations.to_string())]);
        if let Some(collected) = summary.collected {
            let items = ui.text("collected", &[("count", &collected.to_string())]);
            detail.push_str(&format!(", {items}"));
        }
        text.push_str(&format!("    {detail}\n"));
    }
    Some(text)
}

/// Options de `run` que le mode watch n'applique pas.
fn watch_unsupported(args: &RunArgs) -> impl Iterator<Item = &'static str> + '_ {
    [
        ("--iterations", args.iterations.is_some()),
        ("--iteration-data", args.iteration_data.is_some()),
        ("--delay-request", args.delay_request > 0),
        ("--bail", args.bail),
        (
            "--reporters",
            args.reporters
                .iter()
                .any(|reporter| *reporter != Reporter::Cli),
        ),
        (
            "--reporter-json-export",
            args.reporter_json_export.is_some(),
        ),
        (
            "--reporter-junit-export",
            args.reporter_junit_export.is_some(),
        ),
        (
            "--reporter-html-export",
            args.reporter_html_export.is_some(),
        ),
        ("--export-environment", args.export_environment.is_some()),
        ("--input", !args.input.is_empty()),
        ("--input-from-env", !args.input_from_env.is_empty()),
        ("--from-step", args.from_step.is_some()),
        ("--resume", args.resume),
        ("--output", args.output.is_some()),
        ("--persist-variables", args.context.persist_variables),
    ]
    .into_iter()
    .filter_map(|(option, given)| given.then_some(option))
}

/// Cible watch désignée par le chemin, le dossier ou l'identifiant `inside`.
fn watch_target(session: &Session, inside: Option<&str>) -> Result<WatchTarget, CoreError> {
    let Some(raw) = inside else {
        return Ok(WatchTarget::Folder {
            path: "collection".to_owned(),
        });
    };
    let path = raw.trim_end_matches('/');
    let snapshot = session.tree.snapshot();
    let entry = snapshot
        .entries
        .iter()
        .find(|entry| entry.path == path || entry.id == path)
        .or_else(|| {
            snapshot.entries.iter().find(|entry| {
                entry.kind == EntryKind::Folder
                    && entry
                        .path
                        .trim_end_matches("_folder.yaml")
                        .trim_end_matches('/')
                        == path
            })
        });
    if let Some(entry) = entry {
        return match entry.kind {
            EntryKind::Automation => Ok(WatchTarget::Automation {
                path: entry.path.clone(),
            }),
            EntryKind::Folder => Ok(WatchTarget::Folder {
                path: entry.path.clone(),
            }),
            EntryKind::Request | EntryKind::Soap | EntryKind::Graphql | EntryKind::Llm => {
                Ok(WatchTarget::Request {
                    path: entry.path.clone(),
                })
            }
            _ => Err(CoreError::new("cli-nothing-to-run").arg("target", path.to_owned())),
        };
    }
    if path == "collection" {
        return Ok(WatchTarget::Folder {
            path: "collection".to_owned(),
        });
    }
    Err(CoreError::new("cli-nothing-to-run").arg("target", path.to_owned()))
}

/// `ufetch run <cible> --watch` : rejoue jusqu'à Ctrl+C (code 130).
fn run_watch(ui: &Ui, args: &RunArgs, session: &Session, inside: Option<&str>) -> Result<(), Stop> {
    if let Some(option) = watch_unsupported(args).next() {
        return Err(Stop::usage(
            CoreError::new("cli-watch-option").arg("option", option),
        ));
    }
    let target = watch_target(session, inside)?;
    let mut run = WatchRun::new(target);
    run.environment = session.environment(&args.context);
    run.triggers.interval = args.interval;
    for path in &args.watch_path {
        let expanded = expand_home(&path.to_string_lossy());
        let absolute =
            std::path::absolute(&expanded).map_err(|error| super::io_error(&expanded, &error))?;
        run.triggers.paths.push(absolute);
    }
    ui.note(&ui.text("watch-waiting", &[]));
    let pipeline = session.pipeline();
    let summary = watch_run::run(
        &pipeline,
        &run,
        session.cancel.clone(),
        |event| match event {
            WatchEvent::RunFinished { record } => show_watch_record(ui, &record),
            WatchEvent::Regression { tests, .. } => {
                let text = ui.text("watch-regression", &[("tests", &tests.join(", "))]);
                ui.note(&ui.paint_err(Tone::Bad, &text));
            }
            WatchEvent::Failed { error } => ui.error(&error),
            WatchEvent::RunStarted { .. } | WatchEvent::Stopped { .. } => {}
        },
    )?;
    if session.interrupted() {
        return Err(Stop::code(INTERRUPTED));
    }
    ui.note(&ui.text("watch-stopped", &[("runs", &summary.runs.to_string())]));
    Ok(())
}

/// Bilan d'une exécution watch : une ligne par bilan, les tests en échec, et
/// pour les formats machine l'objet complet (un par exécution).
fn show_watch_record(ui: &Ui, record: &WatchRecord) {
    if !ui.human() {
        ui.data(record);
        return;
    }
    let failed =
        record.error.is_some() || record.summary.failed > 0 || record.summary.failed_tests > 0;
    if ui.quiet && !failed {
        return;
    }
    let tone = if failed { Tone::Bad } else { Tone::Good };
    let text = report::cli_summary(&record.summary, &ui.words);
    ui.line(&ui.paint(tone, &text));
    if let Some(error) = &record.error {
        ui.line(&ui.paint(Tone::Bad, &ui.words.error(error)));
    }
    for test in &record.tests {
        if !test.passed && !test.skipped {
            let details = test.error.clone().unwrap_or_default();
            let text = ui.text(
                "watch-test-failed",
                &[("name", &test.name), ("error", &details)],
            );
            ui.line(&ui.paint(Tone::Bad, &text));
        }
    }
}
