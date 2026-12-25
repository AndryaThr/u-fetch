//! Une fonction par commande : elle lit ses options et appelle `uf-core`.

pub mod configure;
mod convert;
mod docs;
mod files;
mod load;
mod manage;
mod mcp;
mod mock;
mod plugins;
mod run;
mod scan;
mod schedule;
mod secrets;
mod send;
mod serve;

use std::path::Path;

use uf_core::CoreError;

use crate::args::Action;
use crate::ui::Ui;
use crate::{Parsed, Stop};

pub fn dispatch(ui: &Ui, parsed: Parsed) -> Result<(), Stop> {
    match &parsed.cli.action {
        Action::Send(args) => send::send(ui, args),
        Action::Run(args) => run::run(ui, args),
        Action::Load(args) => load::load(ui, args),
        Action::Import(args) => convert::import(ui, args),
        Action::Export(args) => convert::export(ui, args),
        Action::Convert(args) => convert::convert(ui, args),
        Action::Docs(args) => docs::docs(ui, args),
        Action::Fmt(args) => files::fmt(ui, args),
        Action::Migrate(args) => files::migrate(ui, args),
        Action::Configure(args) => configure::run(ui, args, &parsed),
        Action::Settings(action) => manage::settings(ui, action),
        Action::Collections(action) => manage::collections(ui, action),
        Action::Mcp(args) => mcp::mcp(ui, args, crate::language(parsed.cli.global.lang.as_deref())),
        Action::Mock(args) => mock::mock(ui, args),
        Action::Serve(args) => serve::serve(ui, args),
        Action::Scan(args) => scan::scan(ui, args),
        Action::Schedule(action) => schedule::schedule(ui, action, &parsed.cli.global.profile),
        Action::Plugins(action) => plugins::plugins(ui, action),
        Action::Secrets(action) => secrets::secrets(ui, action),
        Action::Completions(args) => {
            let mut command = crate::args::command(&ui.words);
            let mut out = Vec::new();
            clap_complete::generate(args.shell, &mut command, "ufetch", &mut out);
            ui.raw(&out);
            Ok(())
        }
    }
}

pub fn io_error(path: &Path, error: &std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", error.to_string())
}

/// Écrit `text` dans `path`, dont le dossier est créé au besoin.
pub fn write(path: &Path, text: &[u8]) -> Result<(), CoreError> {
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|error| io_error(dir, &error))?;
    }
    std::fs::write(path, text).map_err(|error| io_error(path, &error))
}
