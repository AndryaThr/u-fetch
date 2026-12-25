//! Commandes et options. Les textes d'aide viennent de `locales/*/cli.ftl`
//! (`cli-command-<commande>`, `cli-option-<option>`), posés par [`command`].

use std::path::PathBuf;
use std::time::Duration;

use clap::builder::{BoolishValueParser, PossibleValuesParser, TypedValueParser};
use clap::{
    Arg, ArgAction, Args, Command, CommandFactory, Parser, Subcommand, ValueEnum, ValueHint,
};
use uf_core::i18n::Localizer;

/// Préfixe des variables d'environnement qui remplacent une option :
/// `--delay-request` → `UFETCH_DELAY_REQUEST`.
pub const ENV_PREFIX: &str = "UFETCH_";

/// Les options communes viennent après celles de la commande.
const GLOBAL_ORDER: usize = 1000;

/// `nom=valeur`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    pub name: String,
    pub value: String,
}

impl Pair {
    pub fn text(&self) -> String {
        format!("{}={}", self.name, self.value)
    }
}

fn pair(text: &str) -> Result<Pair, String> {
    match text.split_once('=') {
        Some((name, value)) if !name.trim().is_empty() => Ok(Pair {
            name: name.trim().to_owned(),
            value: value.to_owned(),
        }),
        _ => Err(String::new()),
    }
}

/// `Nom: valeur`, comme cURL, ou `nom=valeur`.
fn header(text: &str) -> Result<Pair, String> {
    let at = text.find([':', '=']).ok_or_else(String::new)?;
    pair(&format!("{}={}", &text[..at], text[at + 1..].trim_start()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Human,
    Json,
    Jsonl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Reporter {
    Cli,
    Json,
    Junit,
    Html,
}

impl Reporter {
    pub fn code(self) -> &'static str {
        match self {
            Reporter::Cli => "cli",
            Reporter::Json => "json",
            Reporter::Junit => "junit",
            Reporter::Html => "html",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Scope {
    User,
    Collection,
}

/// Notre format, proposé par `convert` en plus de ceux de l'export.
pub const OURS: &str = "ufetch";

fn export_formats() -> impl Iterator<Item = &'static str> {
    uf_core::convert::EXPORTS.iter().map(|format| format.code())
}

/// Un format d'export connu, ou `plugin:<id>` : ces formats-là dépendent de la
/// machine et ne sont pas énumérés.
#[derive(Debug, Clone)]
struct ExportFormat(Vec<&'static str>);

impl TypedValueParser for ExportFormat {
    type Value = String;

    fn parse_ref(
        &self,
        command: &Command,
        arg: Option<&Arg>,
        value: &std::ffi::OsStr,
    ) -> Result<String, clap::Error> {
        match value.to_str() {
            Some(text) if text.starts_with(uf_core::plugins::PREFIX) => Ok(text.to_owned()),
            _ => PossibleValuesParser::new(&self.0).parse_ref(command, arg, value),
        }
    }

    fn possible_values(
        &self,
    ) -> Option<Box<dyn Iterator<Item = clap::builder::PossibleValue> + '_>> {
        Some(Box::new(
            self.0.iter().map(clap::builder::PossibleValue::new),
        ))
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "ufetch",
    version,
    disable_help_flag = true,
    disable_version_flag = true
)]
#[command(disable_help_subcommand = true, subcommand_required = true)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,
    #[command(subcommand)]
    pub action: Action,
}

#[derive(Debug, Args)]
pub struct Global {
    #[arg(short, long, global = true, value_hint = ValueHint::AnyPath)]
    pub profile: Vec<String>,
    #[arg(long, global = true, value_parser = PossibleValuesParser::new(["en", "fr", "es"]))]
    pub lang: Option<String>,
    #[arg(long, global = true, value_enum, default_value = "human")]
    pub output_format: OutputFormat,
    #[arg(long, global = true)]
    pub no_color: bool,
    #[arg(short, long, global = true)]
    pub quiet: bool,
    #[arg(short, long, global = true)]
    pub verbose: bool,
}

#[derive(Debug, Subcommand)]
pub enum Action {
    Send(Box<SendArgs>),
    Run(Box<RunArgs>),
    Load(Box<LoadArgs>),
    Import(ImportArgs),
    Export(ExportArgs),
    Convert(ConvertArgs),
    Docs(DocsArgs),
    Fmt(FmtArgs),
    Migrate(MigrateArgs),
    Configure(ConfigureArgs),
    #[command(subcommand)]
    Settings(SettingsAction),
    #[command(subcommand)]
    Collections(CollectionsAction),
    #[command(subcommand)]
    Plugins(PluginsAction),
    #[command(subcommand)]
    Secrets(SecretsAction),
    Mcp(McpArgs),
    #[command(subcommand)]
    Schedule(ScheduleAction),
    Mock(MockArgs),
    Serve(ServeArgs),
    Scan(ScanArgs),
    Completions(CompletionsArgs),
}

/// Contexte d'un envoi : environnement, variables et autorisations.
#[derive(Debug, Default, Args)]
pub struct ContextArgs {
    #[arg(short, long, value_hint = ValueHint::AnyPath)]
    pub environment: Option<String>,
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    pub globals: Option<PathBuf>,
    #[arg(long, value_parser = pair)]
    pub env_var: Vec<Pair>,
    #[arg(long, value_parser = pair)]
    pub env_var_from_env: Vec<Pair>,
    #[arg(long, value_parser = pair)]
    pub global_var: Vec<Pair>,
    #[arg(long)]
    pub timeout_request: Option<u64>,
    #[arg(short = 'k', long)]
    pub insecure: bool,
    #[arg(long)]
    pub trust: bool,
    #[arg(long)]
    pub persist_variables: bool,
    #[arg(long)]
    pub update_snapshots: bool,
}

#[derive(Debug, Args)]
pub struct SendArgs {
    #[arg(value_hint = ValueHint::AnyPath)]
    pub request: String,
    #[arg(short, long, value_hint = ValueHint::AnyPath)]
    pub collection: Option<String>,
    #[command(flatten)]
    pub context: ContextArgs,
    #[arg(short = 'H', long, value_parser = header)]
    pub header: Vec<Pair>,
    #[arg(short, long)]
    pub include: bool,
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    pub output: Option<PathBuf>,
    #[arg(long, value_parser = duration)]
    pub duration: Option<Duration>,
    #[arg(long)]
    pub messages: Option<usize>,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(value_hint = ValueHint::AnyPath, default_value = ".")]
    pub target: String,
    #[command(flatten)]
    pub context: ContextArgs,
    #[arg(short = 'n', long, alias = "iteration-count")]
    pub iterations: Option<u32>,
    #[arg(short = 'd', long, value_hint = ValueHint::FilePath)]
    pub iteration_data: Option<PathBuf>,
    #[arg(long, default_value = "0")]
    pub delay_request: u32,
    #[arg(long)]
    pub bail: bool,
    #[arg(short, long, value_enum, value_delimiter = ',', default_value = "cli")]
    pub reporters: Vec<Reporter>,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub reporter_json_export: Option<PathBuf>,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub reporter_junit_export: Option<PathBuf>,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub reporter_html_export: Option<PathBuf>,
    /// Dossier où écrire les rapports horodatés (planificateur).
    #[arg(long, value_hint = ValueHint::DirPath)]
    pub report_dir: Option<PathBuf>,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub export_environment: Option<PathBuf>,
    #[arg(long, value_parser = pair)]
    pub input: Vec<Pair>,
    #[arg(long, value_parser = pair)]
    pub input_from_env: Vec<Pair>,
    #[arg(long, conflicts_with = "resume")]
    pub from_step: Option<String>,
    #[arg(long)]
    pub resume: bool,
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    pub output: Option<PathBuf>,
    /// Relance la cible à chaque changement ou à intervalle fixe.
    #[arg(long)]
    pub watch: bool,
    /// Dossier ou fichier externe à surveiller en plus de la collection.
    #[arg(long, value_hint = ValueHint::AnyPath)]
    pub watch_path: Vec<PathBuf>,
    /// Intervalle de relance du mode watch : 500ms, 10s, 2m…
    #[arg(long, value_parser = duration)]
    pub interval: Option<Duration>,
}

/// Durée d'un intervalle : nombre entier suivi de `ms`, `s`, `m` ou `h`
/// (sans unité, des secondes). Zéro et les formes invalides sont refusés.
pub fn duration(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    let at = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(at);
    let value: u64 = number.parse().map_err(|_| String::new())?;
    let factor = match unit {
        "" | "s" => 1_000,
        "ms" => 1,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => return Err(String::new()),
    };
    let ms = value
        .checked_mul(factor)
        .filter(|ms| *ms > 0)
        .ok_or_else(String::new)?;
    Ok(Duration::from_millis(ms))
}

/// `30s:50` : cible atteinte à la fin du palier.
fn stage(text: &str) -> Result<(Duration, f64), String> {
    let (length, target) = text.split_once(':').ok_or_else(String::new)?;
    let target: f64 = target.trim().parse().map_err(|_| String::new())?;
    if !target.is_finite() || target < 0.0 {
        return Err(String::new());
    }
    Ok((duration(length)?, target))
}

#[derive(Debug, Args)]
pub struct LoadArgs {
    #[arg(value_hint = ValueHint::AnyPath)]
    pub target: String,
    #[command(flatten)]
    pub context: ContextArgs,
    #[arg(short = 'u', long)]
    pub vus: Option<u32>,
    #[arg(short = 'd', long, value_parser = duration)]
    pub duration: Option<Duration>,
    #[arg(short = 'n', long)]
    pub iterations: Option<u64>,
    #[arg(short, long)]
    pub rate: Option<f64>,
    #[arg(short, long, value_parser = stage)]
    pub stage: Vec<(Duration, f64)>,
    #[arg(long)]
    pub threads: Option<u32>,
    #[arg(long)]
    pub max_error_rate: Option<f64>,
    #[arg(long)]
    pub max_p50: Option<f64>,
    #[arg(long)]
    pub max_p90: Option<f64>,
    #[arg(long)]
    pub max_p99: Option<f64>,
    #[arg(long)]
    pub min_rps: Option<f64>,
    #[arg(long)]
    pub label: Option<String>,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub reporter_json_export: Option<PathBuf>,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub reporter_html_export: Option<PathBuf>,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub compare: Option<PathBuf>,
    #[arg(long, default_value = "10")]
    pub tolerance: f64,
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub export_k6: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct McpArgs {
    #[arg(short, long, value_hint = ValueHint::AnyPath, default_value = ".")]
    pub workspace: Vec<String>,
    #[arg(long, value_parser = PossibleValuesParser::new(["read-only", "execute", "write"]))]
    pub mode: Option<String>,
    #[arg(long)]
    pub http: bool,
    #[arg(long, default_value_t = uf_mcp::DEFAULT_PORT)]
    pub port: u16,
    #[arg(long, value_parser = pair)]
    pub env_var: Vec<Pair>,
    #[arg(long, value_parser = pair)]
    pub env_var_from_env: Vec<Pair>,
    #[arg(long)]
    pub trust: bool,
}

#[derive(Debug, Args)]
pub struct MockArgs {
    #[arg(short, long, value_hint = ValueHint::AnyPath, default_value = ".")]
    pub collection: String,
    #[arg(long, default_value_t = uf_mock::DEFAULT_PORT)]
    pub port: u16,
    #[arg(long, default_value = uf_mock::DEFAULT_HOST)]
    pub host: String,
    #[arg(long)]
    pub record: Option<String>,
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    #[arg(long, default_value_t = uf_agent::DEFAULT_PORT)]
    pub port: u16,
    #[arg(long)]
    pub allow_origin: Vec<String>,
    #[arg(long)]
    pub relay: bool,
    #[arg(long, requires = "relay", default_value = "0.0.0.0")]
    pub host: std::net::IpAddr,
    #[arg(long, requires = "relay")]
    pub allowed_hosts: Vec<String>,
    #[arg(long, requires = "relay", value_hint = ValueHint::FilePath)]
    pub tokens: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    #[arg(value_hint = ValueHint::AnyPath)]
    pub source: String,
    #[arg(long, value_hint = ValueHint::AnyPath)]
    pub into: Option<String>,
    #[arg(long, value_hint = ValueHint::DirPath, conflicts_with = "into")]
    pub directory: Option<PathBuf>,
    #[arg(long)]
    pub strict: bool,
    #[arg(long)]
    pub fetch_schemas: bool,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    #[arg(value_hint = ValueHint::AnyPath, default_value = ".")]
    pub target: String,
    #[arg(long, value_parser = ExportFormat(export_formats().collect()), default_value = "postman")]
    pub format: String,
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct ConvertArgs {
    #[arg(value_hint = ValueHint::AnyPath)]
    pub source: String,
    #[arg(long, value_parser = ExportFormat([OURS].into_iter().chain(export_formats()).collect()), default_value = OURS)]
    pub format: String,
    #[arg(short, long, value_hint = ValueHint::AnyPath)]
    pub output: PathBuf,
    #[arg(long)]
    pub strict: bool,
}

#[derive(Debug, Args)]
pub struct DocsArgs {
    #[arg(value_hint = ValueHint::AnyPath, default_value = ".")]
    pub target: String,
    /// Dossier du site généré.
    #[arg(short, long, value_hint = ValueHint::DirPath, default_value = "docs")]
    pub output: PathBuf,
}

#[derive(Debug, Subcommand)]
pub enum ScheduleAction {
    Add(ScheduleAddArgs),
    List,
    Disable { id: String },
    Enable { id: String },
    Remove { id: String },
    Runs { id: String },
}

#[derive(Debug, Args)]
pub struct ScheduleAddArgs {
    /// Cible : collection, dossier ou automatisation.
    #[arg(value_hint = ValueHint::AnyPath)]
    pub target: String,
    /// Expression cron à 5 champs (minute heure jour mois jour-semaine).
    #[arg(long, conflicts_with = "every")]
    pub cron: Option<String>,
    /// Intervalle : 15m, 1h…
    #[arg(long, conflicts_with = "cron")]
    pub every: Option<String>,
    #[arg(short, long)]
    pub environment: Option<String>,
}

#[derive(Debug, Args)]
pub struct FmtArgs {
    #[arg(value_hint = ValueHint::AnyPath, default_value = ".")]
    pub target: String,
    #[arg(long)]
    pub check: bool,
}

#[derive(Debug, Args)]
pub struct MigrateArgs {
    #[arg(value_hint = ValueHint::AnyPath, default_value = ".")]
    pub target: String,
}

/// Les options de la commande visée s'ajoutent à l'analyse (`lib::parse`).
#[derive(Debug, Args)]
pub struct ConfigureArgs {
    #[arg(value_hint = ValueHint::FilePath, required_unless_present = "default")]
    pub file: Option<PathBuf>,
    #[arg(long)]
    pub command: Option<String>,
    #[arg(long, value_hint = ValueHint::AnyPath)]
    pub from: Option<String>,
    #[arg(long, conflicts_with = "file")]
    pub default: bool,
}

#[derive(Debug, Args)]
pub struct ScopeArgs {
    #[arg(long, value_enum, default_value = "user")]
    pub scope: Scope,
    #[arg(short, long, value_hint = ValueHint::AnyPath, default_value = ".")]
    pub collection: String,
}

#[derive(Debug, Subcommand)]
pub enum SettingsAction {
    List(ScopeArgs),
    Get {
        key: String,
        #[command(flatten)]
        at: ScopeArgs,
    },
    Set {
        key: String,
        value: String,
        #[command(flatten)]
        at: ScopeArgs,
    },
    Reset {
        key: Option<String>,
        #[command(flatten)]
        at: ScopeArgs,
    },
    Edit(ScopeArgs),
    Path(ScopeArgs),
}

#[derive(Debug, Args)]
pub struct NameArgs {
    #[arg(value_hint = ValueHint::AnyPath)]
    pub collection: String,
}

#[derive(Debug, Subcommand)]
pub enum CollectionsAction {
    List,
    Add {
        #[arg(value_hint = ValueHint::DirPath)]
        directory: PathBuf,
    },
    New {
        name: String,
        #[arg(long, value_hint = ValueHint::DirPath)]
        directory: Option<PathBuf>,
    },
    Clone {
        url: String,
        #[arg(long, value_hint = ValueHint::DirPath)]
        directory: Option<PathBuf>,
    },
    Remove {
        #[command(flatten)]
        name: NameArgs,
        #[arg(long)]
        delete_files: bool,
    },
    Fav(NameArgs),
    Unfav(NameArgs),
    Trust(NameArgs),
    Untrust(NameArgs),
    Tag {
        #[command(flatten)]
        name: NameArgs,
        tags: Vec<String>,
    },
    Export {
        #[arg(short, long, value_hint = ValueHint::FilePath)]
        output: Option<PathBuf>,
    },
    Import {
        #[arg(value_hint = ValueHint::FilePath)]
        file: PathBuf,
        #[arg(long, value_hint = ValueHint::DirPath)]
        directory: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum PluginsAction {
    List {
        #[arg(short, long, value_hint = ValueHint::AnyPath)]
        collection: Option<String>,
    },
    Install {
        /// Dossier, `plugin.yaml` ou archive ZIP.
        #[arg(value_hint = ValueHint::AnyPath)]
        source: PathBuf,
        #[arg(long)]
        grant: Vec<String>,
    },
    Remove {
        id: String,
    },
    Enable {
        id: String,
        #[arg(short, long, value_hint = ValueHint::AnyPath)]
        collection: Option<String>,
    },
    Disable {
        id: String,
        #[arg(short, long, value_hint = ValueHint::AnyPath)]
        collection: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct SecretArgs {
    #[arg(short, long, value_hint = ValueHint::AnyPath, default_value = ".")]
    pub collection: String,
    #[arg(short, long)]
    pub environment: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum SecretsAction {
    List(SecretArgs),
    Set {
        name: String,
        #[command(flatten)]
        at: SecretArgs,
        #[arg(long)]
        from_env: Option<String>,
        #[arg(long)]
        team: bool,
    },
    Delete {
        name: String,
        #[command(flatten)]
        at: SecretArgs,
        #[arg(long)]
        team: bool,
    },
    /// Édition des secrets d'équipe dans `$VISUAL` / `$EDITOR`.
    Edit {
        environment: String,
        #[command(flatten)]
        at: AtArgs,
    },
    #[command(subcommand)]
    Recipients(RecipientsAction),
}

#[derive(Debug, Args)]
pub struct AtArgs {
    #[arg(short, long, value_hint = ValueHint::AnyPath, default_value = ".")]
    pub collection: String,
}

#[derive(Debug, Subcommand)]
pub enum RecipientsAction {
    List(AtArgs),
    Add {
        name: String,
        public_key: String,
        #[command(flatten)]
        at: AtArgs,
    },
    Remove {
        public_key: String,
        #[command(flatten)]
        at: AtArgs,
    },
}

#[derive(Debug, Args)]
pub struct ScanArgs {
    /// Fichiers ou dossiers à scanner ; par défaut, le dossier courant.
    #[arg(value_hint = ValueHint::AnyPath)]
    pub paths: Vec<PathBuf>,
    /// Ne scanner que les fichiers indexés dans git.
    #[arg(long)]
    pub staged: bool,
}

#[derive(Debug, Args)]
pub struct CompletionsArgs {
    #[arg(value_enum)]
    pub shell: clap_complete::Shell,
}

/// Commandes d'aide d'un argument : `cli-option-<nom>`, ou la variante propre à
/// une commande, `cli-option-<commande>-<nom>`.
fn help_id(command: &str, arg: &Arg) -> [String; 2] {
    let name = arg
        .get_long()
        .map_or_else(|| arg.get_id().as_str().replace('_', "-"), str::to_owned);
    [
        format!("cli-option-{command}-{name}"),
        format!("cli-option-{name}"),
    ]
}

fn text(words: &Localizer, id: &str) -> Option<String> {
    words.message(id, None)
}

/// Un drapeau accepte aussi `--option=false`, pour annuler celui d'un profil.
fn describe(words: &Localizer, command: &str, arg: Arg) -> Arg {
    let flag = matches!(arg.get_action(), ArgAction::SetTrue);
    let mut arg = if flag {
        arg.action(ArgAction::Set)
            .num_args(0..=1)
            .require_equals(true)
            .default_missing_value("true")
            .default_value("false")
            .value_parser(BoolishValueParser::new().map(|on: bool| on))
            .value_name("true|false")
    } else {
        arg
    };
    let help = help_id(command, &arg)
        .iter()
        .find_map(|id| text(words, id))
        .unwrap_or_default();
    let values: Vec<String> = arg
        .get_possible_values()
        .iter()
        .map(|value| value.get_name().to_owned())
        .collect();
    let default: Vec<String> = arg
        .get_default_values()
        .iter()
        .map(|value| value.to_string_lossy().into_owned())
        .collect();
    if !flag {
        // Nom affiché dans l'aide, identique à la clé d'un profil.
        let name = if values.is_empty() {
            crate::profile::key_of(&arg)
        } else {
            values.join("|")
        };
        arg = arg.value_name(name);
    }
    if arg.is_global_set() {
        arg = arg.display_order(GLOBAL_ORDER);
    }
    let help = match default.join(",") {
        default if flag || default.is_empty() => help,
        default => format!("{help} [{default}]"),
    };
    let heading = if arg.is_positional() {
        "cli-help-arguments"
    } else {
        "cli-help-options"
    };
    if let Some(long) = arg.get_long() {
        let name = long.replace('-', "_").to_uppercase();
        arg = arg.env(format!("{ENV_PREFIX}{name}"));
    }
    arg.help(help)
        .help_heading(text(words, heading).unwrap_or_default())
        .hide_env(true)
        .hide_default_value(true)
        .hide_possible_values(true)
}

/// Nom d'une commande imbriquée dans les clés Fluent : `collections-add`.
fn joined(path: &[String]) -> String {
    if path.is_empty() {
        return "ufetch".into();
    }
    path.join("-")
}

fn describe_command(words: &Localizer, path: &[String], command: Command) -> Command {
    let id = joined(path);
    let about = text(words, &format!("cli-command-{id}")).unwrap_or_default();
    let usage = text(words, "cli-help-usage").unwrap_or_default();
    let commands = text(words, "cli-help-commands").unwrap_or_default();
    let command_word = text(words, "cli-help-command").unwrap_or_default();
    let names: Vec<String> = command
        .get_subcommands()
        .map(|sub| sub.get_name().to_owned())
        .collect();
    let mut command = command
        .about(about)
        .help_template(format!(
            "{{about-with-newline}}\n{usage} {{usage}}\n\n{{all-args}}"
        ))
        .disable_help_flag(true)
        .disable_help_subcommand(true)
        .subcommand_help_heading(commands)
        .subcommand_value_name(command_word)
        .mut_args(|arg| describe(words, &id, arg));
    for name in names {
        let mut path = path.to_vec();
        path.push(name.clone());
        command = command.mut_subcommand(name, |sub| describe_command(words, &path, sub));
    }
    command
}

/// Analyseur complet, avec l'aide dans la langue de `words`.
pub fn command(words: &Localizer) -> Command {
    let flag = |id: &'static str, short: char, action| {
        Arg::new(id)
            .short(short)
            .long(id)
            .action(action)
            .help(text(words, &format!("cli-option-{id}")).unwrap_or_default())
            .help_heading(text(words, "cli-help-options").unwrap_or_default())
            .display_order(GLOBAL_ORDER)
    };
    describe_command(words, &[], Cli::command())
        .bin_name("ufetch")
        .arg(flag("help", 'h', ArgAction::Help).global(true))
        .arg(flag("version", 'V', ArgAction::Version))
}

/// Sous-commande au chemin `path`.
pub fn find<'a>(root: &'a Command, path: &[String]) -> Option<&'a Command> {
    path.iter()
        .try_fold(root, |command, name| command.find_subcommand(name))
}

/// Chemins de toutes les commandes exécutables (`run`, `collections add`…).
pub fn paths(root: &Command) -> Vec<Vec<String>> {
    fn walk(command: &Command, path: &[String], out: &mut Vec<Vec<String>>) {
        if command.get_subcommands().next().is_none() {
            out.push(path.to_vec());
        }
        for sub in command.get_subcommands() {
            let mut path = path.to_vec();
            path.push(sub.get_name().to_owned());
            walk(sub, &path, out);
        }
    }
    let mut out = Vec::new();
    walk(root, &[], &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_watch_intervals() {
        assert_eq!(duration("500ms"), Ok(Duration::from_millis(500)));
        assert_eq!(duration("10s"), Ok(Duration::from_secs(10)));
        assert_eq!(duration("10"), Ok(Duration::from_secs(10)));
        assert_eq!(duration("2m"), Ok(Duration::from_secs(120)));
        assert_eq!(duration("1h"), Ok(Duration::from_secs(3600)));
        for bad in [
            "",
            "0",
            "0s",
            "abc",
            "10x",
            "-5s",
            "1.5s",
            "999999999999999999999h",
        ] {
            assert!(duration(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn parses_watch_flags() {
        let matches = Cli::try_parse_from([
            "ufetch",
            "run",
            ".",
            "--watch",
            "--watch-path",
            "./src",
            "--watch-path",
            "./lib",
            "--interval",
            "10s",
        ])
        .unwrap();
        let Action::Run(args) = matches.action else {
            panic!("commande run attendue");
        };
        assert!(args.watch);
        assert_eq!(
            args.watch_path,
            [PathBuf::from("./src"), PathBuf::from("./lib")]
        );
        assert_eq!(args.interval, Some(Duration::from_secs(10)));
    }
}
