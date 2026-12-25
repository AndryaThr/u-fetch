//! `ufetch load` : test de charge d'une requête, d'un dossier, d'une automatisation,
//! d'un fichier `*.load.yaml` ou d'une URL ; comparaison et export k6 (plan 62).

use std::path::Path;

use uf_core::CoreError;
use uf_core::collections::{Collections, expand_home, new_id};
use uf_core::load::{self, report};
use uf_load::{ComparisonRow, LoadBatch, LoadComparison, LoadReport};
use uf_model::collection::FORMAT;
use uf_model::load::{LoadStage, LoadTest, LoadThresholds};
use uf_model::node::Map;
use uf_store::file::Kind;

use super::{io_error, write};
use crate::args::{LoadArgs, OutputFormat};
use crate::session::{self, Session};
use crate::ui::{Tone, Ui, size};
use crate::{FAILED, INTERRUPTED, Stop};

/// Collection d'une seule requête, le temps d'un test sur une URL.
fn single(url: &str) -> Result<tempfile::TempDir, CoreError> {
    let dir = tempfile::tempdir().map_err(|error| io_error(Path::new(url), &error))?;
    // Une chaîne JSON est aussi une chaîne YAML.
    let text = serde_json::Value::from(url).to_string();
    let socket = is_socket(url);
    let request = if socket {
        format!("format: 1\nid: URL\nname: {text}\nurl: {text}\n")
    } else {
        format!("format: 1\nid: URL\nname: {text}\nmethod: GET\nurl: {text}\n")
    };
    let extension = if socket { "ws" } else { "req" };
    let id = new_id();
    for (name, text) in [
        ("ufetch.yaml", format!("format: 1\nid: {id}\nname: URL\n")),
        (&format!("collection/url.{extension}.yaml"), request),
    ] {
        write(&dir.path().join(name), text.as_bytes())?;
    }
    Ok(dir)
}

fn is_socket(url: &str) -> bool {
    url.starts_with("ws://") || url.starts_with("wss://")
}

/// Test décrit par le fichier visé, sinon par la cible ; les options l'emportent.
fn test(args: &LoadArgs, session: &Session, inside: Option<&str>) -> Result<LoadTest, CoreError> {
    let mut test = match inside {
        Some(path) if Kind::of(path) == Some(Kind::Load) => load::read(&session.tree, path)?,
        _ => LoadTest {
            format: FORMAT,
            id: new_id(),
            name: args.target.clone(),
            order: None,
            scenario: inside.unwrap_or("collection").to_owned(),
            environment: None,
            vus: 1,
            stages: Vec::new(),
            duration_secs: None,
            iterations: None,
            rate: None,
            threads: None,
            thresholds: None,
            realtime: None,
            extra: Map::new(),
        },
    };
    if let Some(environment) = session.environment(&args.context) {
        test.environment = Some(environment);
    }
    if let Some(vus) = args.vus {
        test.vus = vus;
    }
    // Une durée ou un nombre donné ici remplace tout ce qui bornait le test.
    if args.duration.is_some() || args.iterations.is_some() || !args.stage.is_empty() {
        test.duration_secs = args.duration.map(|duration| duration.as_secs_f64());
        test.iterations = args.iterations;
        test.stages = args
            .stage
            .iter()
            .map(|(duration, target)| LoadStage {
                duration_secs: duration.as_secs_f64(),
                target: *target,
                extra: Map::new(),
            })
            .collect();
    }
    test.rate = args.rate.or(test.rate);
    test.threads = args.threads.or(test.threads);
    let known = test.thresholds.take();
    let known = known.as_ref();
    test.thresholds = Some(LoadThresholds {
        max_error_rate: args
            .max_error_rate
            .map(|percent| percent / 100.0)
            .or(known.and_then(|k| k.max_error_rate)),
        max_p50_ms: args.max_p50.or(known.and_then(|k| k.max_p50_ms)),
        max_p90_ms: args.max_p90.or(known.and_then(|k| k.max_p90_ms)),
        max_p99_ms: args.max_p99.or(known.and_then(|k| k.max_p99_ms)),
        min_rps: args.min_rps.or(known.and_then(|k| k.min_rps)),
        extra: Map::new(),
    });
    Ok(test)
}

fn read_report(path: &Path) -> Result<LoadReport, CoreError> {
    let path = expand_home(&path.to_string_lossy());
    let text = std::fs::read_to_string(&path).map_err(|error| io_error(&path, &error))?;
    LoadReport::parse(&text)
}

pub fn load(ui: &Ui, args: &LoadArgs) -> Result<(), Stop> {
    if !(args.tolerance.is_finite() && args.tolerance >= 0.0) {
        return Err(Stop::usage(
            CoreError::new("load-invalid").arg("field", "--tolerance"),
        ));
    }
    let before = args.compare.as_deref().map(read_report).transpose()?;
    // Un rapport déjà écrit : il n'y a rien à lancer.
    let given = expand_home(&args.target);
    if given.is_file() && given.extension().is_some_and(|ext| ext == "json") {
        let report = read_report(&given)?;
        return finish(ui, args, &report, before.as_ref());
    }
    let url = args.target.contains("://").then(|| single(&args.target));
    let url = url.transpose()?;
    let (session, inside) = match &url {
        Some(dir) => {
            let session =
                Session::open(dir.path(), &args.context, Collections::in_memory()?, None)?;
            let entry = session.tree.snapshot().entries.into_iter().next();
            (session, entry.map(|entry| entry.path))
        }
        None => {
            let collections = session::collections()?;
            let place = session::locate(&args.target, &collections)?;
            let session = Session::open(&place.root, &args.context, collections, None)?;
            (session, place.inside)
        }
    };
    let outcome = launch(ui, args, &session, inside.as_deref(), url.is_none());
    // Un fichier ouvert empêcherait de supprimer le dossier sous Windows.
    session.tree.close();
    drop(session);
    if let Some(dir) = url {
        let _ = dir.close();
    }
    match outcome? {
        Some(report) => finish(ui, args, &report, before.as_ref()),
        None => Ok(()),
    }
}

/// Lance le test ; `None` : seul le script k6 était demandé.
fn launch(
    ui: &Ui,
    args: &LoadArgs,
    session: &Session,
    inside: Option<&str>,
    keep: bool,
) -> Result<Option<LoadReport>, Stop> {
    let test = test(args, session, inside)?;
    let pipeline = session.pipeline();
    if let Some(file) = &args.export_k6 {
        let script = load::k6(&pipeline, &test)?;
        let path = expand_home(&file.to_string_lossy());
        write(&path, script.as_bytes())?;
        ui.note(&ui.text("report-written", &[("file", &path.display().to_string())]));
        return Ok(None);
    }
    let live = ui.human() && !ui.quiet && std::io::IsTerminal::is_terminal(&std::io::stderr());
    let report = load::run(
        &pipeline,
        &test,
        args.label.clone(),
        &session.cancel,
        &mut |batch| {
            ui.event(batch);
            if live {
                eprint!("\r\x1b[2K{}", progress(ui, batch));
            }
        },
    );
    if live {
        eprint!("\r\x1b[2K");
    }
    let report = report?;
    if keep {
        // Un dossier en lecture seule n'empêche pas de lire le résultat.
        let _ = load::keep(&session.tree, &report);
    }
    Ok(Some(report))
}

fn progress(ui: &Ui, batch: &LoadBatch) -> String {
    ui.text(
        "load-progress",
        &[
            ("seconds", &format!("{:.0}", batch.elapsed / 1_000.0)),
            ("requests", &format!("{:.0}", batch.total.requests)),
            ("rps", &format!("{:.0}", batch.total.rps)),
            ("errors", &format!("{:.0}", batch.total.errors)),
            ("active", &batch.active.to_string()),
        ],
    )
}

/// Affiche et écrit le rapport, puis compare. Une limite franchie ou une
/// régression est un échec.
fn finish(
    ui: &Ui,
    args: &LoadArgs,
    report: &LoadReport,
    before: Option<&LoadReport>,
) -> Result<(), Stop> {
    let comparison =
        before.map(|before| LoadComparison::between(before, report, args.tolerance / 100.0));
    if ui.format == OutputFormat::Human {
        ui.line(&summary(ui, report));
        if let Some(comparison) = &comparison {
            ui.line(&differences(ui, comparison));
        }
    } else {
        match &comparison {
            Some(comparison) => {
                ui.data(&serde_json::json!({ "report": report, "comparison": comparison }));
            }
            None => ui.data(report),
        }
    }
    for (format, file) in [
        ("json", &args.reporter_json_export),
        ("html", &args.reporter_html_export),
    ] {
        if let Some(file) = file {
            let path = expand_home(&file.to_string_lossy());
            write(&path, load::render(report, format, &ui.words)?.as_bytes())?;
            ui.note(&ui.text("report-written", &[("file", &path.display().to_string())]));
        }
    }
    if report.stopped {
        return Err(Stop::code(INTERRUPTED));
    }
    let regressed = comparison.is_some_and(|comparison| comparison.regressions > 0);
    if regressed || !report.breaches.is_empty() {
        return Err(Stop::code(FAILED));
    }
    Ok(())
}

fn metric(ui: &Ui, name: &str) -> String {
    ui.message(&format!("load-metric-{name}"), &[])
}

/// Colonnes alignées : la première à gauche, les autres à droite.
fn table(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            let cells = rows.iter().filter_map(|row| row.get(column));
            cells.map(|cell| cell.chars().count()).max().unwrap_or(0)
        })
        .collect();
    let line = |row: &Vec<String>| -> String {
        let cells = row.iter().zip(&widths).enumerate();
        cells
            .map(|(column, (cell, &width))| match column {
                0 => format!("  {cell:<width$}"),
                _ => format!("  {cell:>width$}"),
            })
            .collect::<String>()
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn summary(ui: &Ui, report: &LoadReport) -> String {
    let mut rows = vec![vec![ui.message("load-request", &[])]];
    rows[0]
        .extend(["requests", "errors", "rps", "p50", "p90", "p99", "max"].map(|m| metric(ui, m)));
    let all = ui.message("load-all", &[]);
    let several = report.requests.len() > 1;
    let total = several.then_some((&all, &report.total));
    let each = report
        .requests
        .iter()
        .map(|request| (&request.name, request));
    for (name, request) in each.chain(total) {
        let latency = &request.latency;
        let mut row = vec![
            name.clone(),
            format!("{:.0}", request.requests),
            format!("{:.0}", request.errors),
            format!("{:.0}", request.rps),
        ];
        row.extend(
            [latency.p50, latency.p90, latency.p99, latency.max]
                .map(|ms| report::measure("ms", ms)),
        );
        rows.push(row);
    }
    let mut lines = vec![
        table(&rows),
        ui.text(
            "load-done",
            &[
                ("seconds", &format!("{:.1}", report.duration / 1_000.0)),
                ("vus", &report.vus.to_string()),
                ("iterations", &format!("{:.0}", report.iterations)),
                ("size", &size(ui, report.total.bytes)),
            ],
        ),
    ];
    if let Some(realtime) = &report.realtime {
        lines.push(ui.text(
            "load-realtime",
            &[
                ("connections", &format!("{:.0}", realtime.connections)),
                ("refused", &format!("{:.0}", realtime.refused)),
                ("lost", &format!("{:.0}", realtime.disconnections)),
                ("rate", &format!("{:.0}", realtime.message_rate)),
            ],
        ));
    }
    if report.dropped > 0.0 {
        lines.push(ui.text(
            "load-dropped",
            &[("count", &format!("{:.0}", report.dropped))],
        ));
    }
    for (kind, count) in &report.failures {
        let text = format!("✗ {} × {count:.0}", report::failure(kind, &ui.words));
        lines.push(ui.paint(Tone::Bad, &text));
    }
    for breach in &report.breaches {
        let text = ui.text(
            "load-breach",
            &[
                ("metric", &metric(ui, &breach.metric)),
                ("value", &report::measure(&breach.metric, breach.value)),
                ("limit", &report::measure(&breach.metric, breach.limit)),
            ],
        );
        lines.push(ui.paint(Tone::Bad, &text));
    }
    lines.join("\n")
}

fn differences(ui: &Ui, comparison: &LoadComparison) -> String {
    let words = ["load-before", "load-after", "load-change"].map(|id| ui.message(id, &[]));
    let mut rows = vec![vec![String::new()]];
    rows[0].extend(words);
    for row in &comparison.rows {
        let ComparisonRow {
            request,
            metric: name,
            before,
            after,
            change,
            regression,
        } = row;
        let label = match request {
            Some(request) => format!("{request} · {}", metric(ui, name)),
            None => metric(ui, name),
        };
        let mark = if *regression { " ✗" } else { "" };
        rows.push(vec![
            label,
            report::measure(name, *before),
            report::measure(name, *after),
            change.map_or("—".into(), |change| {
                format!("{:+.1} %{mark}", change * 100.0)
            }),
        ]);
    }
    let count = comparison.regressions;
    let tone = if count == 0 { Tone::Good } else { Tone::Bad };
    let verdict = ui.text("load-regressions", &[("count", &count.to_string())]);
    format!("\n{}\n{}", table(&rows), ui.paint(tone, &verdict))
}
