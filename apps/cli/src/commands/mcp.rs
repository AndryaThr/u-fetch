//! `ufetch mcp` : la collection exposée aux agents, par stdio ou en HTTP local.

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use uf_core::CoreError;
use uf_core::i18n::Lang;
use uf_mcp::{Options, Server, Workspace};
use uf_model::collection::McpMode;

use crate::args::{ContextArgs, McpArgs};
use crate::session::{Session, collections, root};
use crate::ui::Ui;
use crate::{INTERRUPTED, Stop};

fn open(target: &str, context: &ContextArgs) -> Result<Session, CoreError> {
    let collections = collections()?;
    let root = root(target, &collections)?;
    Session::open(&root, context, collections, None)
}

pub fn mcp(ui: &Ui, args: &McpArgs, lang: Lang) -> Result<(), Stop> {
    let context = ContextArgs {
        env_var: args.env_var.clone(),
        env_var_from_env: args.env_var_from_env.clone(),
        trust: args.trust,
        ..ContextArgs::default()
    };
    let opened: Result<Vec<_>, _> = args
        .workspace
        .iter()
        .map(|target| open(target, &context))
        .collect();
    let sessions = opened?;
    // Un seul gestionnaire de Ctrl+C par processus : celui de la première collection.
    let stop = sessions
        .first()
        .map(|session| session.cancel.clone())
        .unwrap_or_default();
    let workspaces: Vec<Workspace> = sessions.into_iter().map(Session::into_workspace).collect();
    let trees: Vec<_> = workspaces.iter().map(|ws| ws.tree.clone()).collect();
    let mode = args.mode.as_deref().and_then(|mode| {
        [McpMode::ReadOnly, McpMode::Execute, McpMode::Write]
            .into_iter()
            .find(|known| known.as_str() == mode)
    });
    let options = Options {
        mode,
        lang: Some(lang),
        ..Options::default()
    };
    let server = Server::new(workspaces, options);
    let watched: Result<Vec<_>, _> = trees
        .iter()
        .map(|tree| {
            let server = server.clone();
            tree.watch(move |_| server.files_changed())
        })
        .collect();
    let _watchers = watched
        .map_err(|error| CoreError::new("mcp-server-failed").arg("message", error.to_string()))?;
    if args.http {
        let running = server.serve_http(args.port)?;
        if ui.human() {
            ui.line(&ui.text(
                "mcp-listening",
                &[("url", &running.url()), ("token", running.token())],
            ));
        } else {
            ui.data(&json!({ "url": running.url(), "token": running.token() }));
        }
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        return Ok(());
    }
    // La sortie standard appartient au protocole. Ctrl+C n'interrompt pas la lecture
    // de l'entrée : le processus s'arrête, après avoir fermé ce qui est ouvert.
    let closing = server.clone();
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        closing.stop();
        std::process::exit(i32::from(INTERRUPTED));
    });
    Ok(server.serve_stdio()?)
}
