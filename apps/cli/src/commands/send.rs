//! `ufetch send` : une requête, sa réponse sur stdout.

use std::path::Path;

use serde::Serialize;
use uf_core::CoreError;
use uf_core::collections::expand_home;
use uf_core::exec::ResponseMeta;
use uf_core::history::HistoryPolicy;
use uf_core::realtime_run::{Until, play};
use uf_core::runner::{Completion, SendContext, complete};
use uf_core::script::{LogEntry, TestResult};
use uf_core::scripts::ScriptReport;
use uf_core::{EntryKind, IndexEntry, Item};
use uf_model::collection::KeyValue;

use super::write;
use crate::args::{Pair, SendArgs};
use crate::profile::closest;
use crate::session::{self, Session};
use crate::ui::{Tone, Ui, size};
use crate::{FAILED, INTERRUPTED, Stop};

/// Résultat machine d'un envoi.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Sent<'a> {
    request: &'a str,
    skipped: bool,
    response: Option<&'a ResponseMeta>,
    /// Texte de la réponse ; absent si `--output` l'a écrite ou si elle est binaire.
    body: Option<&'a str>,
    tests: &'a [TestResult],
    logs: &'a [LogEntry],
    error: Option<&'a CoreError>,
}

pub fn sendable(kind: EntryKind) -> bool {
    kind.is_runnable()
}

/// `collection/users/list.req.yaml` → `users/list`.
fn short(path: &str) -> &str {
    let path = path.strip_prefix("collection/").unwrap_or(path);
    uf_store::file::request_stem(path)
}

/// Requête désignée par son identifiant, son chemin (complet ou court) ou son nom.
fn choose(entries: &[IndexEntry], wanted: &str) -> Result<String, CoreError> {
    let wanted = wanted.replace('\\', "/");
    let requests: Vec<&IndexEntry> = entries.iter().filter(|e| sendable(e.kind)).collect();
    let exact = requests
        .iter()
        .find(|e| e.id == wanted || e.path == wanted || short(&e.path) == short(&wanted));
    if let Some(entry) = exact {
        return Ok(entry.path.clone());
    }
    let mut named = requests
        .iter()
        .filter(|e| e.name.to_lowercase() == wanted.to_lowercase());
    match (named.next(), named.next()) {
        (Some(entry), None) => Ok(entry.path.clone()),
        (Some(first), Some(second)) => Err(CoreError::new("cli-request-ambiguous")
            .arg("name", wanted)
            .arg("first", short(&first.path))
            .arg("second", short(&second.path))),
        _ => {
            let near = closest(&wanted, requests.iter().map(|e| short(&e.path)));
            Err(CoreError::new("cli-request-unknown")
                .arg("request", wanted.as_str())
                .arg("suggestion", near.unwrap_or("none")))
        }
    }
}

/// `-H` remplace l'en-tête de même nom.
fn with_headers(item: &mut Item, headers: &[Pair]) {
    let list = match item {
        Item::Request(request) => &mut request.headers,
        Item::Soap(request) => &mut request.headers,
        Item::Graphql(request) => &mut request.headers,
        Item::Ws(request) => &mut request.headers,
        Item::Sse(request) => &mut request.headers,
        Item::Sio(request) => &mut request.headers,
        Item::Llm(request) => &mut request.headers,
        Item::Grpc(request) => &mut request.metadata,
        _ => return,
    };
    for header in headers {
        list.retain(|known| !known.name.eq_ignore_ascii_case(&header.name));
    }
    list.extend(headers.iter().map(|header| KeyValue {
        name: header.name.clone(),
        value: Some(header.value.trim_start().to_owned()),
        enabled: true,
        description: None,
        extra: uf_model::node::Map::new(),
    }));
}

fn show_tests(ui: &Ui, tests: &[TestResult]) {
    for test in tests {
        let (tone, mark) = match (test.skipped, test.passed) {
            (true, _) => (Tone::Dim, "-"),
            (_, true) => (Tone::Good, "✓"),
            _ => (Tone::Bad, "✗"),
        };
        if ui.quiet && (test.passed || test.skipped) {
            continue;
        }
        let detail = test.error.as_deref().filter(|_| !test.passed);
        let detail = detail.map(|text| format!(" — {text}")).unwrap_or_default();
        eprintln!("{} {}{detail}", ui.paint_err(tone, mark), test.name);
    }
}

pub fn send(ui: &Ui, args: &SendArgs) -> Result<(), Stop> {
    let collections = session::collections()?;
    let place = match &args.collection {
        Some(collection) => session::Place {
            root: session::root(collection, &collections)?,
            inside: None,
        },
        None if expand_home(&args.request).is_file() => {
            session::locate(&args.request, &collections)?
        }
        None => session::containing(Path::new("."))
            .map(|place| session::Place {
                inside: None,
                ..place
            })
            .map_or_else(|| session::locate(&args.request, &collections), Ok)?,
    };
    let session = Session::open(&place.root, &args.context, collections, None)?;
    let wanted = place.inside.as_deref().unwrap_or(&args.request);
    let path = choose(&session.tree.snapshot().entries, wanted)?;
    let mut item = session.tree.read_request(&path)?;
    with_headers(&mut item, &args.header);

    let pipeline = session.pipeline();
    let (mut tests, mut logs, mut failure) = (Vec::new(), Vec::new(), None);
    let mut collect = |report: ScriptReport| {
        if failure.is_none() {
            failure = report.failure();
        }
        tests.extend(report.tests);
        logs.extend(report.logs);
    };
    let context = SendContext {
        environment: session.environment(&args.context),
        persist_variables: args.context.persist_variables,
        ..SendContext::default()
    };
    let policy = HistoryPolicy::from_resolved(
        &session
            .settings
            .resolve_for(session.tree.root(), Vec::new()),
    );
    let exchange = if uf_core::realtime::is_session(&item) {
        let until = Until {
            duration: args.duration,
            messages: args.messages,
        };
        let interrupted = || session.interrupted();
        let played = play(
            &pipeline,
            &path,
            &item,
            &context,
            policy,
            &until,
            &interrupted,
            &mut collect,
        );
        if session.interrupted() {
            return Err(Stop::code(INTERRUPTED));
        }
        let played = played?;
        if let Some(error) = played.error {
            return Err(error.into());
        }
        Some(played.exchange)
    } else {
        let mut prepared = pipeline.prepare(&path, &item, &context, &mut collect)?;
        if prepared.skip {
            None
        } else {
            let exchange = pipeline.exchange(&mut prepared);
            if session.interrupted() {
                return Err(Stop::code(INTERRUPTED));
            }
            let exchange = exchange?;
            let (item_id, _) = uf_core::runner::identity(&item);
            complete(
                Completion {
                    root: session.tree.root(),
                    db: None,
                    collections: Some(&session.collections),
                    pool: &session.pool,
                    policy,
                    collection_id: &session.id,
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
            Some(exchange)
        }
    };

    let mut text = None;
    if let Some(exchange) = &exchange {
        text = std::str::from_utf8(&exchange.body).ok();
        if let Some(file) = &args.output {
            write(&expand_home(&file.to_string_lossy()), &exchange.body)?;
            text = None;
        }
        if ui.human() {
            show_response(ui, args, &exchange.meta, &exchange.body);
        }
    } else {
        ui.note(&ui.text("request-skipped", &[]));
    }
    ui.data(&Sent {
        request: &path,
        skipped: exchange.is_none(),
        response: exchange.as_ref().map(|exchange| &exchange.meta),
        body: text,
        tests: &tests,
        logs: &logs,
        error: failure.as_ref(),
    });
    if ui.human() {
        for log in logs.iter().filter(|_| !ui.quiet) {
            eprintln!("{}: {}", log.level, log.message);
        }
        show_tests(ui, &tests);
    }
    if let Some(error) = failure {
        return Err(error.into());
    }
    if tests.iter().any(|test| !test.passed && !test.skipped) {
        return Err(Stop::code(FAILED));
    }
    Ok(())
}

/// Ligne de statut sur stderr, corps sur stdout (avec les en-têtes si `-i`).
fn show_response(ui: &Ui, args: &SendArgs, meta: &ResponseMeta, body: &[u8]) {
    if !ui.quiet {
        let tone = if meta.status >= 400 {
            Tone::Bad
        } else {
            Tone::Good
        };
        let status = format!("{} {}", meta.status, meta.reason);
        eprintln!(
            "{}  {:.0} ms  {}",
            ui.paint_err(tone, status.trim()),
            meta.timings.total,
            size(ui, meta.size)
        );
    }
    if args.include {
        let mut head = format!("{} {} {}\n", meta.version, meta.status, meta.reason);
        for header in &meta.headers {
            head.push_str(&format!("{}: {}\n", header.name, header.value));
        }
        ui.raw(format!("{head}\n").as_bytes());
    }
    if args.output.is_none() {
        ui.raw(body);
        if ui.terminal && !body.is_empty() && !body.ends_with(b"\n") {
            ui.raw(b"\n");
        }
    }
}
