//! Fichiers tirés des options : `schemas/profile.schema.json` et la liste des
//! options de chaque page de la doc. `UF_UPDATE_GENERATED=1` les réécrit
//! (`cargo xtask gen`).

use std::path::{Path, PathBuf};

use clap::{Arg, Command};
use serde_json::Value;
use uf_core::i18n::{Lang, Localizer};
use ufetch::args::{command, find, paths};
use ufetch::profile::{is_flag, key_of};

const START: &str = "<!-- options -->";
const END: &str = "<!-- /options -->";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check(file: &Path, wanted: &str) {
    let current = std::fs::read_to_string(file)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if current == wanted {
        return;
    }
    assert!(
        std::env::var_os("UF_UPDATE_GENERATED").is_some(),
        "{} n'est plus à jour : lancer `cargo xtask gen`",
        file.display()
    );
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, wanted).unwrap();
}

fn schema() -> Value {
    ufetch::schema::profile(&command(&Localizer::new(Lang::En)))
}

#[test]
fn profile_schema_is_up_to_date() {
    let text = serde_json::to_string_pretty(&schema()).unwrap() + "\n";
    check(&repo().join("schemas/profile.schema.json"), &text);
}

/// Règles de secrets du formulaire du site, avec les drapeaux de JavaScript.
#[test]
fn site_secret_rules_are_up_to_date() {
    let rules: Vec<Value> = uf_core::secret_scan::RULES
        .iter()
        .map(|rule| {
            let (flags, pattern) = match rule.pattern.strip_prefix("(?") {
                Some(rest) if rest.starts_with(['i', 's']) => {
                    rest.split_once(')').expect("drapeaux fermés")
                }
                _ => ("", rule.pattern),
            };
            serde_json::json!({ "id": rule.id, "pattern": pattern, "flags": flags })
        })
        .collect();
    let text = serde_json::to_string_pretty(&rules).unwrap() + "\n";
    check(&repo().join("apps/docs/src/secret-rules.json"), &text);
}

fn text(words: &Localizer, id: &str) -> String {
    words
        .message(id, None)
        .unwrap_or_else(|| panic!("{id} manque"))
}

fn option(arg: &Arg) -> String {
    let long = key_of(arg);
    if arg.is_positional() {
        return format!("`{long}`");
    }
    let value = match arg.get_value_names() {
        Some(names) if !is_flag(arg) => format!(" <{}>", names[0]),
        _ => String::new(),
    };
    let short = arg
        .get_short()
        .map(|short| format!("`-{short}`, "))
        .unwrap_or_default();
    format!("{short}`--{long}{value}`")
}

/// Arguments et options de la commande `path`, une ligne chacun.
fn options(words: &Localizer, root: &Command, path: &[String]) -> String {
    let command = find(root, path).unwrap();
    let mut out = format!(
        "{}\n",
        command
            .get_about()
            .map(ToString::to_string)
            .unwrap_or_default()
    );
    let own = || command.get_arguments().filter(|arg| !arg.is_hide_set());
    for (heading, positional) in [("cli-help-arguments", true), ("cli-help-options", false)] {
        let lines: Vec<String> = own()
            .filter(|arg| arg.is_positional() == positional)
            .map(|arg| {
                let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
                format!("- {}{}{help}\n", option(arg), colon(words))
            })
            .collect();
        if !lines.is_empty() {
            let heading = text(words, heading);
            out.push_str(&format!(
                "\n**{}**\n\n{}",
                heading.trim_end_matches('\u{a0}'),
                lines.concat()
            ));
        }
    }
    out
}

/// Deux-points de la langue : « Utilisation : » a une espace insécable.
fn colon(words: &Localizer) -> &'static str {
    let french = text(words, "cli-help-usage").ends_with("\u{a0}:");
    if french { "\u{a0}: " } else { ": " }
}

/// Section générée de la page `name` : la commande et ses sous-commandes.
fn section(words: &Localizer, root: &Command, name: &str) -> String {
    let all = paths(root);
    let own: Vec<&Vec<String>> = all.iter().filter(|path| path[0] == name).collect();
    if own.len() == 1 {
        return options(words, root, own[0]);
    }
    own.iter()
        .map(|path| {
            format!(
                "### `ufetch {}`\n\n{}",
                path.join(" "),
                options(words, root, path)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn docs_sync() {
    for lang in Lang::ALL {
        let words = Localizer::new(lang);
        let root = command(&words);
        let dir = repo()
            .join("apps/docs/content")
            .join(lang.code())
            .join("docs/cli");
        let globals: String = root
            .get_arguments()
            .map(|arg| {
                let help = arg.get_help().unwrap();
                format!("- {}{}{help}\n", option(arg), colon(&words))
            })
            .collect();
        let names = root.get_subcommands().map(|sub| sub.get_name().to_owned());
        let pages = names.map(|name| (name.clone(), section(&words, &root, &name)));
        for (name, wanted) in pages.chain([("index".to_owned(), globals)]) {
            let file = dir.join(format!("{name}.md"));
            let page = std::fs::read_to_string(&file)
                .unwrap_or_else(|_| panic!("{} manque", file.display()))
                .replace("\r\n", "\n");
            let (before, rest) = page
                .split_once(START)
                .expect("début de la section des options");
            let (_, after) = rest.split_once(END).expect("fin de la section des options");
            check(&file, &format!("{before}{START}\n\n{wanted}\n{END}{after}"));
        }
    }
}

/// Chaque exemple de profil de la doc est accepté par le schéma.
#[test]
fn documented_profiles_match_the_schema() {
    let validator = jsonschema::validator_for(&schema()).unwrap();
    let mut seen = 0;
    for lang in Lang::ALL {
        let dir = repo()
            .join("apps/docs/content")
            .join(lang.code())
            .join("docs/cli");
        for file in std::fs::read_dir(dir).unwrap() {
            let file = file.unwrap().path();
            let page = std::fs::read_to_string(&file)
                .unwrap()
                .replace("\r\n", "\n");
            for block in page.split("```yaml\n").skip(1) {
                let text = block.split("```").next().unwrap();
                if !text.contains("profile.schema.json") {
                    continue;
                }
                let root = uf_store::yaml::parse(text).unwrap().root;
                let value = plain(&root);
                let errors: Vec<String> = validator
                    .iter_errors(&value)
                    .map(|e| e.to_string())
                    .collect();
                assert!(errors.is_empty(), "{} : {errors:?}\n{text}", file.display());
                seen += 1;
            }
        }
    }
    assert!(seen >= 3, "{seen} exemples");
    let wrong = serde_json::json!({ "command": "run", "itertions": 3 });
    assert!(!validator.is_valid(&wrong));
}

fn plain(node: &uf_model::node::Node) -> Value {
    uf_core::settings::to_json(node)
}

/// Aucune commande ni option sans explication, dans chaque langue.
#[test]
fn every_command_and_option_is_explained() {
    fn walk(command: &Command, path: &str, missing: &mut Vec<String>) {
        if command
            .get_about()
            .is_none_or(|about| about.to_string().is_empty())
        {
            missing.push(path.to_owned());
        }
        for arg in command.get_arguments() {
            if arg
                .get_help()
                .is_none_or(|help| help.to_string().is_empty())
            {
                missing.push(format!("{path} {}", arg.get_id()));
            }
        }
        for sub in command.get_subcommands() {
            walk(sub, &format!("{path} {}", sub.get_name()), missing);
        }
    }
    for lang in Lang::ALL {
        let mut missing = Vec::new();
        walk(&command(&Localizer::new(lang)), lang.code(), &mut missing);
        assert!(missing.is_empty(), "{missing:#?}");
    }
}
