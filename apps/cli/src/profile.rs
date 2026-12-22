//! Profils (plan 34) : un fichier JSON ou YAML dont les clés sont les noms longs
//! des options. Ses valeurs deviennent les défauts de l'analyseur : la ligne de
//! commande et `UFETCH_*` l'emportent donc sans autre règle.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::{Arg, ArgAction, Command, ValueHint};
use uf_core::CoreError;
use uf_core::collections::expand_home;
use uf_core::secrets::resembles_secret;
use uf_model::node::{Map, Node, Scalar};
use uf_store::yaml::{self, Document};

use crate::args::{Pair, find, paths};

/// Clés qui ne sont pas des options.
const RESERVED: [&str; 2] = ["$schema", "command"];
/// Options sans effet dans un profil.
const EXCLUDED: [&str; 3] = ["profile", "help", "version"];

/// Valeurs d'un profil, par identifiant d'argument.
pub type Values = BTreeMap<String, Vec<String>>;

/// Profil lu, pas encore validé.
#[derive(Debug)]
pub struct Profile {
    file: PathBuf,
    /// `command:`, découpée (`collections add`).
    pub command: Vec<String>,
    entries: Map,
    lines: Vec<(String, usize)>,
}

/// Dossier des profils de l'utilisateur.
fn directory() -> PathBuf {
    uf_core::paths::config_dir().join("profiles")
}

pub fn default_file() -> PathBuf {
    directory().join("default.profile.yaml")
}

/// Fichier du profil `name` : un chemin, ou le nom d'un profil de l'utilisateur.
pub fn locate(name: &str) -> PathBuf {
    let path = expand_home(name);
    let bare = !name.contains(['/', '\\', '.']);
    if bare && !path.is_file() {
        return directory().join(format!("{name}.profile.yaml"));
    }
    path
}

/// Nom d'un argument dans un profil : option longue, ou nom affiché dans l'aide.
pub fn key_of(arg: &Arg) -> String {
    arg.get_long()
        .map_or_else(|| arg.get_id().as_str().replace('_', "-"), str::to_owned)
}

/// Arguments qu'un profil peut régler pour la commande `path`.
pub fn arguments<'a>(root: &'a Command, path: &[String]) -> Vec<&'a Arg> {
    let own = find(root, path)
        .into_iter()
        .flat_map(Command::get_arguments);
    own.chain(root.get_arguments().filter(|arg| arg.is_global_set()))
        .filter(|arg| !EXCLUDED.contains(&key_of(arg).as_str()))
        .collect()
}

pub fn is_flag(arg: &Arg) -> bool {
    arg.get_value_parser().type_id() == TypeId::of::<bool>()
}

pub fn is_pair(arg: &Arg) -> bool {
    arg.get_value_parser().type_id() == TypeId::of::<Pair>()
}

/// Option répétable, ou argument positionnel qui accepte plusieurs valeurs.
pub fn is_list(arg: &Arg) -> bool {
    matches!(arg.get_action(), ArgAction::Append)
}

fn io(path: &Path, error: &std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", error.to_string())
}

/// Nom le plus proche de `word`, s'il ressemble assez à une faute de frappe.
pub fn closest<'a>(word: &str, names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    names
        .into_iter()
        .map(|name| (strsim::damerau_levenshtein(word, name), name))
        .filter(|(distance, name)| *distance <= 2.max(name.len() / 3))
        .min()
        .map(|(_, name)| name)
}

impl Profile {
    pub fn read(file: &Path) -> Result<Self, CoreError> {
        let name = file.display().to_string();
        let text = std::fs::read_to_string(file).map_err(|error| io(file, &error))?;
        let invalid = |message: String| {
            CoreError::new("cli-profile-invalid")
                .arg("file", name.as_str())
                .arg("message", message)
        };
        let is_json = file.extension().is_some_and(|ext| ext == "json");
        let root = if is_json {
            let text = text.trim_start_matches('\u{feff}');
            let value: serde_json::Value =
                serde_json::from_str(text).map_err(|e| invalid(e.to_string()))?;
            uf_core::settings::from_json(&value)
        } else {
            yaml::parse(&text).map_err(|e| invalid(e.to_string()))?.root
        };
        let Node::Map(entries) = root else {
            return Err(invalid("mapping".into()));
        };
        let command = match entries.get("command") {
            Some(Node::Scalar(command)) => {
                command.text.split_whitespace().map(str::to_owned).collect()
            }
            _ => Vec::new(),
        };
        Ok(Self {
            file: file.to_path_buf(),
            command,
            entries,
            lines: yaml::key_lines(&text),
        })
    }

    /// Profil construit en mémoire (`ufetch configure`), avant son écriture.
    pub fn new(file: &Path, command: &[String], entries: Map) -> Self {
        Self {
            file: file.to_path_buf(),
            command: command.to_vec(),
            entries,
            lines: Vec::new(),
        }
    }

    pub fn entries(&self) -> &Map {
        &self.entries
    }

    /// Erreur sur la clé `key`, avec le fichier et la ligne.
    fn error(&self, code: &str, key: &str) -> CoreError {
        let line = self.lines.iter().find(|(name, _)| name == key);
        CoreError::new(code)
            .arg("file", self.file.display().to_string())
            .arg("line", line.map_or(0, |(_, line)| *line))
            .arg("key", key)
    }

    /// Contrôle toutes les clés pour la commande `path`. `lenient` (profil par
    /// défaut) laisse de côté les options d'une autre commande.
    pub fn values(
        &self,
        root: &Command,
        path: &[String],
        lenient: bool,
    ) -> Result<Values, CoreError> {
        let known = arguments(root, path);
        let mut out = Values::new();
        if !self.command.is_empty() && self.command != path {
            if lenient {
                return Ok(out);
            }
            if find(root, &self.command).is_none() {
                return Err(self
                    .error("cli-profile-command", "command")
                    .arg("value", self.command.join(" ")));
            }
            return Err(self
                .error("cli-profile-other-command", "command")
                .arg("command", self.command.join(" "))
                .arg("wanted", path.join(" ")));
        }
        for (key, node) in &self.entries.0 {
            if RESERVED.contains(&key.as_str()) {
                continue;
            }
            let Some(arg) = known.iter().find(|arg| key_of(arg) == *key) else {
                let owner = paths(root)
                    .into_iter()
                    .find(|other| arguments(root, other).iter().any(|a| key_of(a) == *key));
                match owner {
                    Some(_) if lenient => continue,
                    Some(owner) => {
                        return Err(self
                            .error("cli-profile-key-elsewhere", key)
                            .arg("command", owner.join(" "))
                            .arg("wanted", path.join(" ")));
                    }
                    None => {
                        let names: Vec<String> = known.iter().map(|arg| key_of(arg)).collect();
                        let near = closest(key, names.iter().map(String::as_str));
                        return Err(self
                            .error("cli-profile-key-unknown", key)
                            .arg("suggestion", near.unwrap_or("none")));
                    }
                }
            };
            let values = self.texts(arg, key, node)?;
            self.check(root, path, arg, key, &values)?;
            out.insert(arg.get_id().to_string(), values);
        }
        Ok(out)
    }

    /// Textes d'une valeur, tels que les donnerait la ligne de commande.
    fn texts(&self, arg: &Arg, key: &str, node: &Node) -> Result<Vec<String>, CoreError> {
        let wrong = |expected: &str| {
            self.error("cli-profile-type", key)
                .arg("expected", expected)
        };
        let scalar = |node: &Node| match node {
            Node::Scalar(Scalar { text, .. }) => Some(text.clone()),
            _ => None,
        };
        let list = |items: &[Node]| items.iter().map(scalar).collect::<Option<Vec<_>>>();
        let values = match node {
            Node::Scalar(value) if is_flag(arg) => {
                if !(value.plain && matches!(value.text.as_str(), "true" | "false")) {
                    return Err(wrong("boolean"));
                }
                vec![value.text.clone()]
            }
            _ if is_flag(arg) => return Err(wrong("boolean")),
            Node::Map(map) if is_pair(arg) => map
                .0
                .iter()
                .map(|(name, value)| Some(format!("{name}={}", scalar(value)?)))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| wrong("object"))?,
            Node::Seq(items) if is_list(arg) => list(items).ok_or_else(|| wrong("list"))?,
            Node::Scalar(value) => vec![value.text.clone()],
            _ if is_pair(arg) => return Err(wrong("object")),
            _ if is_list(arg) => return Err(wrong("list")),
            _ => return Err(wrong("text")),
        };
        let values: Vec<String> = values
            .into_iter()
            .map(|value| self.resolve(arg, value))
            .collect();
        let secret = values.iter().any(|value| {
            // Un nom évocateur suffit pour une variable qui a une valeur en clair.
            let named = is_pair(arg)
                && !key.ends_with("-from-env")
                && value.split_once('=').is_some_and(|(name, value)| {
                    uf_core::convert::ir::looks_secret(name)
                        && !value.is_empty()
                        && !value.contains("{{")
                });
            let text = match value.split_once('=') {
                Some((_, value)) if is_pair(arg) => value,
                _ => value,
            };
            named || (arg.get_value_hint() == ValueHint::Unknown && resembles_secret(text))
        });
        if secret {
            return Err(self.error("cli-profile-secret", key));
        }
        Ok(values)
    }

    /// Un chemin d'un profil part de son dossier ; un nom de collection reste tel quel.
    fn resolve(&self, arg: &Arg, value: String) -> String {
        let hint = arg.get_value_hint();
        if !matches!(
            hint,
            ValueHint::AnyPath | ValueHint::FilePath | ValueHint::DirPath
        ) {
            return value;
        }
        let base = self.file.parent().unwrap_or(Path::new(""));
        let path = base.join(expand_home(&value));
        let named = hint == ValueHint::AnyPath && !value.starts_with(['.', '~']) && !path.exists();
        if named {
            return value;
        }
        path.to_string_lossy().into_owned()
    }

    /// Fait lire la valeur par l'analyseur lui-même, pour signaler sa ligne.
    fn check(
        &self,
        root: &Command,
        path: &[String],
        arg: &Arg,
        key: &str,
        values: &[String],
    ) -> Result<(), CoreError> {
        let owner = if arg.is_global_set() {
            Some(root)
        } else {
            find(root, path)
        };
        let command = owner
            .cloned()
            .unwrap_or_default()
            .no_binary_name(true)
            .subcommand_required(false)
            .mut_args(|arg| arg.required(false));
        let words = values.iter().map(|value| match arg.get_long() {
            Some(long) => format!("--{long}={value}"),
            None => value.clone(),
        });
        let positional = arg.is_positional().then(|| "--".to_owned());
        let args: Vec<OsString> = positional
            .into_iter()
            .chain(words)
            .map(Into::into)
            .collect();
        let Err(error) = command.try_get_matches_from(args) else {
            return Ok(());
        };
        let error = crate::usage_error(&error);
        let about_this = matches!(error.args.get("option"),
            Some(uf_core::ErrorArg::Text(option)) if option.contains(key));
        if error.code != "cli-value-invalid" || !about_this {
            return Ok(());
        }
        let mut out = self.error("cli-profile-value", key);
        for name in ["value", "allowed"] {
            if let Some(value) = error.args.get(name) {
                out.args.insert(name.to_owned(), value.clone());
            }
        }
        Err(out)
    }
}

/// Pose `values` en valeurs par défaut de la commande `path`.
pub fn apply(root: Command, path: &[String], values: &Values) -> Command {
    fn set(arg: Arg, values: &Values) -> Arg {
        match values.get(arg.get_id().as_str()) {
            Some(values) => arg.default_values(values.clone()).required(false),
            None => arg,
        }
    }
    fn walk(command: Command, path: &[String], values: &Values) -> Command {
        match path.split_first() {
            None => command.mut_args(|arg| set(arg, values)),
            Some((name, rest)) => {
                command.mut_subcommand(name.clone(), |sub| walk(sub, rest, values))
            }
        }
    }
    let root = root.mut_args(|arg| {
        if arg.is_global_set() {
            set(arg, values)
        } else {
            arg
        }
    });
    if path.is_empty() {
        root
    } else {
        walk(root, path, values)
    }
}

/// Écrit un profil, en JSON ou en YAML selon son extension.
pub fn write(file: &Path, command: &[String], entries: &Map) -> Result<(), CoreError> {
    let mut root = Map::new();
    if !command.is_empty() {
        root.push("command", Node::string(command.join(" ")));
    }
    for (key, value) in &entries.0 {
        if key != "command" {
            root.push(key.clone(), value.clone());
        }
    }
    let root = Node::Map(root);
    let text = if file.extension().is_some_and(|ext| ext == "json") {
        let value = uf_core::settings::to_json(&root);
        serde_json::to_string_pretty(&value).unwrap_or_default() + "\n"
    } else {
        yaml::emit(&Document {
            header: String::new(),
            root,
        })
    };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|error| io(dir, &error))?;
    }
    std::fs::write(file, text).map_err(|error| io(file, &error))
}
