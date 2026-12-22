//! `ufetch configure` : écrit un profil validé.

use std::any::TypeId;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::parser::ValueSource;
use clap::{Arg, Command, ValueHint};
use uf_core::CoreError;
use uf_core::collections::expand_home;
use uf_model::node::{Map, Node};

use crate::args::{ConfigureArgs, find};
use crate::profile::{self, Profile, arguments, is_flag, is_list, is_pair, key_of};
use crate::ui::Ui;
use crate::{Parsed, Stop};

/// Commande que règle le profil : `--command`, sinon celle du profil de départ.
pub fn target(
    root: &Command,
    command: &Option<String>,
    from: &Option<String>,
) -> Result<Vec<String>, CoreError> {
    let path: Vec<String> = match (command, from) {
        (Some(command), _) => command.split_whitespace().map(str::to_owned).collect(),
        (None, Some(from)) => Profile::read(&profile::locate(from))?.command,
        (None, None) => return Ok(Vec::new()),
    };
    if !crate::args::paths(root).contains(&path) || path == ["configure"] {
        return Err(CoreError::new("cli-command-unknown")
            .arg("command", path.join(" "))
            .arg("suggestion", "none"));
    }
    Ok(path)
}

/// Ajoute à `configure` les options de la commande `path`. Un argument sans
/// option (`target`) se donne par son nom : `--target`.
pub fn extend(root: Command, path: &[String]) -> Result<Command, CoreError> {
    let Some(target) = find(&root, path).filter(|_| !path.is_empty()) else {
        return Ok(root);
    };
    let own: Vec<String> = find(&root, &["configure".to_owned()])
        .into_iter()
        .flat_map(Command::get_arguments)
        .map(|arg| arg.get_id().to_string())
        .collect();
    let extra: Vec<Arg> = target
        .get_arguments()
        .filter(|arg| !own.contains(&arg.get_id().to_string()))
        .map(|arg| {
            let key = key_of(arg);
            arg.clone().long(key).required(false)
        })
        .collect();
    Ok(root.mut_subcommand("configure", |sub| sub.args(extra)))
}

/// Chemin donné depuis le dossier courant, réécrit depuis celui du profil.
fn relative(value: &str, profile: &Path) -> String {
    let (Ok(path), Ok(file)) = (
        std::path::absolute(expand_home(value)),
        std::path::absolute(profile),
    ) else {
        return value.to_owned();
    };
    let base = file.parent().unwrap_or(Path::new(""));
    match path.strip_prefix(base) {
        Ok(inside) => {
            let parts = inside.components().map(|p| p.as_os_str().to_string_lossy());
            let inside = parts.collect::<Vec<_>>().join("/");
            if inside.is_empty() {
                ".".into()
            } else {
                format!("./{inside}")
            }
        }
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

fn node(arg: &Arg, values: &[OsString], file: &Path) -> Node {
    let hint = arg.get_value_hint();
    let text = |value: &OsString| {
        let value = value.to_string_lossy().into_owned();
        let path = match hint {
            ValueHint::FilePath | ValueHint::DirPath => true,
            ValueHint::AnyPath => value.starts_with(['.', '~']) || expand_home(&value).exists(),
            _ => false,
        };
        if path { relative(&value, file) } else { value }
    };
    let kind = arg.get_value_parser().type_id();
    let number = kind == TypeId::of::<u32>() || kind == TypeId::of::<u64>();
    let one = |value: &OsString| {
        if is_flag(arg) || number {
            Node::plain(text(value))
        } else {
            Node::string(text(value))
        }
    };
    if is_pair(arg) {
        let mut map = Map::new();
        for value in values {
            let value = value.to_string_lossy();
            let (name, value) = value.split_once('=').unwrap_or((value.as_ref(), ""));
            map.take(name);
            map.push(name, Node::string(value));
        }
        Node::Map(map)
    } else if is_list(arg) {
        Node::Seq(values.iter().map(one).collect())
    } else {
        values.last().map_or(Node::Seq(Vec::new()), one)
    }
}

pub fn run(ui: &Ui, args: &ConfigureArgs, parsed: &Parsed) -> Result<(), Stop> {
    let root = crate::args::command(&ui.words);
    let file: PathBuf = match &args.file {
        Some(file) if !args.default => expand_home(&file.to_string_lossy()),
        _ => profile::default_file(),
    };
    let from = args.from.as_deref().map(profile::locate);
    let base = from.or_else(|| file.is_file().then(|| file.clone()));
    let base = base.map(|path| Profile::read(&path)).transpose()?;
    let command = if parsed.configured.is_empty() {
        base.as_ref().map(|p| p.command.clone()).unwrap_or_default()
    } else {
        parsed.configured.clone()
    };
    if command.is_empty() {
        return Err(Stop::usage(CoreError::new("cli-configure-command")));
    }
    let mut entries = base.map(|p| p.entries().clone()).unwrap_or_default();
    let Some(("configure", matches)) = parsed.matches.subcommand() else {
        return Err(Stop::code(crate::FAILED));
    };
    for arg in arguments(&root, &command) {
        let id = arg.get_id().as_str();
        let given = matches.try_contains_id(id).unwrap_or(false)
            && matches.value_source(id) == Some(ValueSource::CommandLine);
        if !given {
            continue;
        }
        let values: Vec<OsString> = matches
            .get_raw(id)
            .into_iter()
            .flatten()
            .map(ToOwned::to_owned)
            .collect();
        let key = key_of(arg);
        entries.take(&key);
        entries.push(key, node(arg, &values, &file));
    }
    Profile::new(&file, &command, entries.clone())
        .values(&root, &command, false)
        .map_err(Stop::usage)?;
    profile::write(&file, &command, &entries)?;
    let value = uf_core::settings::to_json(&Node::Map(entries));
    ui.data(&serde_json::json!({
        "file": file.display().to_string(),
        "command": command.join(" "),
        "options": value,
    }));
    ui.line(&ui.text(
        "configured",
        &[
            ("file", &file.display().to_string()),
            ("command", &command.join(" ")),
        ],
    ));
    for (key, value) in value.as_object().into_iter().flatten() {
        if key != "command" && key != "$schema" {
            ui.line(&format!("  {key}: {value}"));
        }
    }
    Ok(())
}
