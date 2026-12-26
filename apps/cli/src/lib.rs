//! CLI `ufetch` (plan 34) : aucune logique métier ici, tout est dans `uf-core`.
//!
//! Priorité d'une option : ligne de commande, `UFETCH_<OPTION>`, profils `-p`
//! (le dernier l'emporte), profil par défaut, paramètres de l'application.

pub mod args;
mod commands;
pub mod profile;
pub mod schema;
mod session;
mod ui;

use std::ffi::OsString;
use std::process::ExitCode;

use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{ArgMatches, Command, FromArgMatches};
use uf_core::CoreError;
use uf_core::i18n::{Lang, Localizer};
use uf_core::settings::{SettingsFiles, SettingsStore};

use args::{Cli, OutputFormat};
use profile::{Profile, Values};
use ui::Ui;

/// Codes de sortie.
pub const FAILED: u8 = 1;
pub const USAGE: u8 = 2;
pub const INTERRUPTED: u8 = 130;

/// Arrêt d'une commande : l'erreur à afficher, s'il y en a une, et le code.
#[derive(Debug)]
pub struct Stop {
    pub error: Option<CoreError>,
    pub code: u8,
}

impl From<CoreError> for Stop {
    fn from(error: CoreError) -> Self {
        Self {
            error: Some(error),
            code: FAILED,
        }
    }
}

impl Stop {
    /// Option ou profil invalide : rien n'a été envoyé.
    pub fn usage(error: CoreError) -> Self {
        Self {
            error: Some(error),
            code: USAGE,
        }
    }

    /// Échec déjà affiché (tests, comparaison…).
    pub fn code(code: u8) -> Self {
        Self { error: None, code }
    }
}

/// Erreur d'analyse, sans les textes anglais de clap.
pub(crate) fn usage_error(error: &clap::Error) -> CoreError {
    let get = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => Some(text.clone()),
        Some(ContextValue::Strings(texts)) => Some(texts.join(", ")),
        _ => None,
    };
    // `--iterations <iterations>` → `--iterations`.
    let short = |text: String| match text.split_once(' ') {
        Some((option, _)) if option.starts_with('-') => option.to_owned(),
        _ => text,
    };
    let option = short(get(ContextKind::InvalidArg).unwrap_or_default());
    let known = |kind| get(kind).unwrap_or_else(|| "none".into());
    match error.kind() {
        ErrorKind::UnknownArgument => CoreError::new("cli-option-unknown")
            .arg("option", option)
            .arg("suggestion", known(ContextKind::SuggestedArg)),
        ErrorKind::InvalidValue
        | ErrorKind::ValueValidation
        | ErrorKind::NoEquals
        | ErrorKind::TooManyValues
        | ErrorKind::TooFewValues
        | ErrorKind::WrongNumberOfValues => CoreError::new("cli-value-invalid")
            .arg("option", option)
            .arg("value", get(ContextKind::InvalidValue).unwrap_or_default())
            .arg("allowed", known(ContextKind::ValidValue)),
        ErrorKind::MissingRequiredArgument => {
            CoreError::new("cli-argument-missing").arg("option", option)
        }
        ErrorKind::ArgumentConflict => CoreError::new("cli-option-conflict")
            .arg("option", option)
            .arg("other", known(ContextKind::PriorArg)),
        ErrorKind::InvalidSubcommand => CoreError::new("cli-command-unknown")
            .arg(
                "command",
                get(ContextKind::InvalidSubcommand).unwrap_or_default(),
            )
            .arg("suggestion", known(ContextKind::SuggestedSubcommand)),
        ErrorKind::MissingSubcommand => CoreError::new("cli-command-missing"),
        _ => CoreError::new("cli-usage").arg("message", error.kind().to_string()),
    }
}

/// Premier passage, avant l'analyse : ce dont l'analyseur a besoin pour exister.
#[derive(Debug, Default)]
struct Scan {
    command: Vec<String>,
    profiles: Vec<String>,
    lang: Option<String>,
    /// `configure --command <commande>`.
    configured: Option<String>,
    from: Option<String>,
    format: Option<String>,
}

/// Lit la commande, `--profile` et `--lang` sans rien exiger du reste.
fn scan(root: &Command, words: &[OsString]) -> Scan {
    // Options qui consomment le mot suivant, toutes commandes confondues : un
    // drapeau n'accepte sa valeur qu'après `=`.
    let mut taking: Vec<String> = Vec::new();
    let mut stack = vec![root];
    while let Some(command) = stack.pop() {
        for arg in command.get_arguments() {
            if arg.get_action().takes_values() && !profile::is_flag(arg) {
                taking.extend(arg.get_long().map(|long| format!("--{long}")));
                taking.extend(arg.get_short().map(|short| format!("-{short}")));
            }
        }
        stack.extend(command.get_subcommands());
    }
    let mut out = Scan::default();
    let mut current = root;
    let mut words = words.iter().skip(1).map(|word| word.to_string_lossy());
    while let Some(word) = words.next() {
        if word == "--" {
            break;
        }
        if !word.starts_with('-') || word == "-" {
            if let Some(next) = current.find_subcommand(word.as_ref()) {
                out.command.push(next.get_name().to_owned());
                current = next;
            }
            continue;
        }
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            // `-pci.yaml` : valeur collée à une option courte.
            None if !word.starts_with("--") && word.chars().count() > 2 => {
                let at = word.char_indices().nth(2).map_or(word.len(), |(at, _)| at);
                (word[..at].to_owned(), Some(word[at..].to_owned()))
            }
            None => (word.into_owned(), None),
        };
        if !taking.contains(&name) {
            continue;
        }
        let Some(value) = value.or_else(|| words.next().map(|word| word.into_owned())) else {
            break;
        };
        match name.as_str() {
            "--profile" | "-p" => out.profiles.push(value),
            "--lang" => out.lang = Some(value),
            "--command" => out.configured = Some(value),
            "--from" => out.from = Some(value),
            "--output-format" => out.format = Some(value),
            _ => {}
        }
    }
    let env = |name: &str| std::env::var(format!("{}{name}", args::ENV_PREFIX)).ok();
    if out.profiles.is_empty() {
        out.profiles
            .extend(env("PROFILE").filter(|name| !name.is_empty()));
    }
    out.lang = out.lang.or_else(|| env("LANG"));
    out.format = out.format.or_else(|| env("OUTPUT_FORMAT"));
    out
}

/// Langue demandée, sinon celle des paramètres, sinon celle du système.
pub(crate) fn language(wanted: Option<&str>) -> Lang {
    wanted
        .and_then(|code| Lang::ALL.into_iter().find(|lang| lang.code() == code))
        .unwrap_or_else(|| {
            let store = SettingsStore::new(SettingsFiles::system());
            Lang::from_settings(&store.resolve().settings)
        })
}

/// Commande et options résolues, profils compris.
#[derive(Debug)]
pub struct Parsed {
    pub cli: Cli,
    pub matches: ArgMatches,
    /// Commande visée par `configure`, analysée avec ses options.
    pub configured: Vec<String>,
}

/// Résultat d'une analyse arrêtée avant l'exécution.
#[derive(Debug)]
pub enum Halt {
    /// `--help`, `--version` : texte à afficher.
    Shown(String),
    Stop(Stop),
}

impl From<CoreError> for Halt {
    fn from(error: CoreError) -> Self {
        Halt::Stop(Stop::usage(error))
    }
}

/// Lit la commande, ses options et ses profils. `default` : profil par défaut
/// de l'utilisateur, s'il existe.
pub fn parse(
    mut words: Vec<OsString>,
    localizer: &Localizer,
    default: Option<&std::path::Path>,
) -> Result<Parsed, Halt> {
    let mut root = args::command(localizer);
    let mut found = scan(&root, &words);
    let mut configured = Vec::new();
    if found.command == ["configure"] {
        configured = commands::configure::target(&root, &found.configured, &found.from)?;
        root = commands::configure::extend(root, &configured)?;
    } else {
        let profiles = found
            .profiles
            .iter()
            .map(|name| Profile::read(&profile::locate(name)))
            .collect::<Result<Vec<_>, _>>()?;
        if found.command.is_empty()
            && let Some(profile) = profiles.iter().rfind(|p| !p.command.is_empty())
        {
            found.command.clone_from(&profile.command);
            let at = 1.min(words.len());
            words.splice(at..at, profile.command.iter().map(OsString::from));
        }
        let mut values = Values::new();
        if !found.command.is_empty()
            && let Some(file) = default.filter(|file| file.is_file())
        {
            values.extend(Profile::read(file)?.values(&root, &found.command, true)?);
        }
        for profile in &profiles {
            values.extend(profile.values(&root, &found.command, false)?);
        }
        root = profile::apply(root, &found.command, &values);
    }
    let matches = root.try_get_matches_from(words).map_err(|error| {
        use ErrorKind::{DisplayHelp, DisplayHelpOnMissingArgumentOrSubcommand, DisplayVersion};
        match error.kind() {
            DisplayHelp | DisplayVersion | DisplayHelpOnMissingArgumentOrSubcommand => {
                Halt::Shown(error.render().to_string())
            }
            _ => Halt::from(usage_error(&error)),
        }
    })?;
    let cli = Cli::from_arg_matches(&matches).map_err(|error| usage_error(&error))?;
    Ok(Parsed {
        cli,
        matches,
        configured,
    })
}

/// `ufetch merge-driver %O %A %B %P`, lancé par git : absent de l'aide. Code 1 s'il
/// reste des conflits, 129 en cas d'erreur (git abandonne alors le merge du fichier).
fn merge_driver(args: &[OsString]) -> ExitCode {
    const FAILED: u8 = 129;
    let [base, ours, theirs, path] = args else {
        eprintln!("usage: ufetch merge-driver %O %A %B %P");
        return ExitCode::from(FAILED);
    };
    let path = path.to_string_lossy();
    match uf_core::git_semantic::merge_driver(base.as_ref(), ours.as_ref(), theirs.as_ref(), &path)
    {
        Ok(conflicts) => ExitCode::from(u8::from(conflicts)),
        Err(error) => {
            let localizer = Localizer::new(language(None));
            eprintln!("{}", localizer.error(&error));
            ExitCode::from(FAILED)
        }
    }
}

pub fn main(words: Vec<OsString>) -> ExitCode {
    if let Some(code) = uf_core::git::askpass::helper(&words) {
        return code;
    }
    if words.get(1).is_some_and(|word| word == "merge-driver") {
        return merge_driver(&words[2..]);
    }
    // La langue sert aussi à l'aide : elle doit être connue avant l'analyse.
    let early = scan(&args::command(&Localizer::new(Lang::En)), &words);
    let localizer = Localizer::new(language(early.lang.as_deref()));
    let parsed = match parse(words, &localizer, Some(&profile::default_file())) {
        Ok(parsed) => parsed,
        Err(Halt::Shown(text)) => {
            print!("{text}");
            return ExitCode::SUCCESS;
        }
        Err(Halt::Stop(stop)) => {
            let format = match early.format.as_deref() {
                Some("json" | "jsonl") => OutputFormat::Jsonl,
                _ => OutputFormat::Human,
            };
            let ui = Ui::new(localizer, format, false);
            return finish(&ui, stop);
        }
    };
    let global = &parsed.cli.global;
    let localizer = match &global.lang {
        Some(lang) => Localizer::new(language(Some(lang))),
        None => localizer,
    };
    let mut ui = Ui::new(localizer, global.output_format, global.no_color);
    ui.quiet = global.quiet;
    ui.verbose = global.verbose;
    match commands::dispatch(&ui, parsed) {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => finish(&ui, stop),
    }
}

fn finish(ui: &Ui, stop: Stop) -> ExitCode {
    if let Some(error) = &stop.error {
        ui.error(error);
    }
    ExitCode::from(stop.code)
}
