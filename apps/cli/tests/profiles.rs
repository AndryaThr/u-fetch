//! Profils : mêmes effets que les options, priorité, erreurs localisées.

use std::ffi::OsString;
use std::path::Path;

use clap::{Arg, Command, ValueHint};
use serde_json::{Map, Value, json};
use uf_core::CoreError;
use uf_core::i18n::{Lang, Localizer};
use ufetch::args::{command, paths};
use ufetch::profile::{arguments, is_flag, is_list, is_pair, key_of};
use ufetch::{Halt, Parsed, USAGE, parse};

fn root() -> Command {
    command(&Localizer::new(Lang::En))
}

fn parsed(words: &[String], default: Option<&Path>) -> Result<Parsed, CoreError> {
    let words = std::iter::once("ufetch".to_owned()).chain(words.iter().cloned());
    let words: Vec<OsString> = words.map(OsString::from).collect();
    match parse(words, &Localizer::new(Lang::En), default) {
        Ok(parsed) => Ok(parsed),
        Err(Halt::Stop(stop)) => {
            assert_eq!(stop.code, USAGE);
            Err(stop.error.unwrap())
        }
        Err(Halt::Shown(text)) => panic!("aide affichée : {text}"),
    }
}

/// Configuration résolue, sans la liste des profils qui l'ont produite.
fn resolved(words: &[String]) -> String {
    let mut parsed = parsed(words, None).unwrap_or_else(|e| panic!("{words:?} : {e:?}"));
    parsed.cli.global.profile.clear();
    format!("{:?}", parsed.cli)
}

/// Valeur d'exemple d'une option : ligne de commande et profil.
fn sample(arg: &Arg, dir: &Path) -> (Vec<String>, Value) {
    if is_flag(arg) {
        return (vec!["true".into()], json!(true));
    }
    if is_pair(arg) {
        return (
            vec!["alpha=1".into(), "beta=deux".into()],
            json!({ "alpha": 1, "beta": "deux" }),
        );
    }
    let possible = arg.get_possible_values();
    let texts: Vec<String> = if !possible.is_empty() {
        let last = possible.iter().rev().take(2);
        last.map(|value| value.get_name().to_owned()).collect()
    } else if [
        "timeout-request",
        "iterations",
        "delay-request",
        "messages",
        "port",
        "vus",
        "rate",
        "threads",
        "max-error-rate",
        "max-p50",
        "max-p90",
        "max-p99",
        "min-rps",
        "tolerance",
    ]
    .contains(&key_of(arg).as_str())
    {
        return (vec!["7".into()], json!(7));
    } else if key_of(arg) == "host" {
        return (vec!["127.0.0.1".into()], json!("127.0.0.1"));
    } else if key_of(arg) == "stage" {
        vec!["10s:5".into(), "1m:0".into()]
    } else if ["interval", "duration"].contains(&key_of(arg).as_str()) {
        return (vec!["10s".into()], json!("10s"));
    } else {
        match arg.get_value_hint() {
            ValueHint::FilePath | ValueHint::DirPath | ValueHint::AnyPath => {
                vec![
                    dir.join("un").display().to_string(),
                    dir.join("deux").display().to_string(),
                ]
            }
            _ => vec!["un".into(), "deux".into()],
        }
    };
    if is_list(arg) {
        (texts.clone(), json!(texts))
    } else {
        (vec![texts[0].clone()], json!(texts[0]))
    }
}

fn words_of(path: &[String], samples: &[(&Arg, Vec<String>)]) -> Vec<String> {
    let mut words = path.to_vec();
    for (arg, values) in samples.iter().filter(|(arg, _)| !arg.is_positional()) {
        words.extend(
            values
                .iter()
                .map(|value| format!("--{}={value}", key_of(arg))),
        );
    }
    words.push("--".into());
    for (_, values) in samples.iter().filter(|(arg, _)| arg.is_positional()) {
        words.extend(values.iter().cloned());
    }
    words
}

#[test]
fn every_command_reads_the_same_values_from_options_json_and_yaml() {
    let root = root();
    let dir = tempfile::tempdir().unwrap();
    let mut seen = 0;
    for path in paths(&root) {
        if path == ["configure"] {
            continue;
        }
        // Une option à la fois, avec les arguments obligatoires : certaines
        // s'excluent (`--into` et `--directory`).
        let all = arguments(&root, &path);
        for tested in &all {
            let of_relay = ["host", "allowed-hosts", "tokens"].contains(&key_of(tested).as_str());
            let used: Vec<&Arg> = all
                .iter()
                .filter(|arg| {
                    arg.is_required_set()
                        || arg.get_id() == tested.get_id()
                        || of_relay && arg.get_id() == "relay"
                })
                .copied()
                .collect();
            let samples: Vec<(&Arg, Vec<String>, Value)> = used
                .iter()
                .map(|arg| {
                    let (words, value) = sample(arg, dir.path());
                    (*arg, words, value)
                })
                .collect();
            let words: Vec<(&Arg, Vec<String>)> = samples
                .iter()
                .map(|(arg, words, _)| (*arg, words.clone()))
                .collect();
            let expected = resolved(&words_of(&path, &words));

            let mut profile = Map::new();
            profile.insert("command".into(), json!(path.join(" ")));
            for (arg, _, value) in &samples {
                profile.insert(key_of(arg), value.clone());
            }
            for name in ["p.json", "p.yaml"] {
                let file = dir.path().join(name);
                let value = Value::Object(profile.clone());
                let text = if name.ends_with("json") {
                    value.to_string()
                } else {
                    let node = uf_core::settings::from_json(&value);
                    uf_store::yaml::emit(&uf_store::yaml::Document {
                        header: String::new(),
                        root: node,
                    })
                };
                std::fs::write(&file, &text).unwrap();
                let mut from_profile = path.clone();
                from_profile.extend(["-p".into(), file.display().to_string()]);
                assert_eq!(resolved(&from_profile), expected, "{path:?} {name}\n{text}");
                // La commande peut aussi venir du profil.
                assert_eq!(resolved(&from_profile[path.len()..]), expected, "{path:?}");
            }
            seen += 1;
        }
    }
    assert!(seen > 150, "{seen} options vérifiées");
}

fn run(words: &[&str], default: Option<&Path>) -> ufetch::args::RunArgs {
    let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    match parsed(&words, default).unwrap().cli.action {
        ufetch::args::Action::Run(args) => *args,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_command_line_beats_profiles_and_the_last_profile_wins() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    };
    let default = file(
        "default.yaml",
        "iterations: 1\ndelay-request: 1\nbail: true\ncheck: true\ninput: {a: \"1\"}\n",
    );
    let first = file(
        "first.yaml",
        "iterations: 2\ntimeout-request: 2\nreporters: [cli, junit]\ninput: {b: \"2\"}\n",
    );
    let last = file("last.json", r#"{ "iterations": 3, "reporters": "json" }"#);
    let default = Some(Path::new(&default));

    // `check` appartient à une autre commande : ignoré dans le profil par défaut.
    let args = run(&["run"], default);
    assert_eq!(
        (args.iterations, args.delay_request, args.bail),
        (Some(1), 1, true)
    );
    let args = run(&["run", "-p", &first], default);
    assert_eq!((args.iterations, args.delay_request), (Some(2), 1));
    assert_eq!(
        args.input.len(),
        1,
        "une liste est remplacée, pas complétée"
    );
    let args = run(&["run", "-p", &first, "-p", &last], default);
    assert_eq!(args.iterations, Some(3));
    assert_eq!(args.context.timeout_request, Some(2));
    assert_eq!(args.reporters, [ufetch::args::Reporter::Json]);
    let args = run(
        &["run", "-p", &last, "--iterations", "4", "--bail=false"],
        default,
    );
    assert_eq!((args.iterations, args.bail), (Some(4), false));
}

#[track_caller]
fn refused(text: &str, words: &[&str], code: &str, line: f64) -> CoreError {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p.yaml");
    std::fs::write(&file, text).unwrap();
    let mut words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    words.extend(["-p".into(), file.display().to_string()]);
    let error = parsed(&words, None).unwrap_err();
    assert_eq!(error.code, code, "{error:?}");
    assert_eq!(
        error.args.get("line"),
        Some(&uf_core::ErrorArg::Number(line)),
        "{error:?}"
    );
    error
}

#[test]
fn a_wrong_key_points_to_its_line() {
    let error = refused(
        "command: run\nitertions: 3\n",
        &["run"],
        "cli-profile-key-unknown",
        2.0,
    );
    let text = Localizer::new(Lang::En).error(&error);
    assert!(text.contains("p.yaml:2"), "{text}");
    assert!(text.contains("iterations"), "{text}");
    refused(
        "bail: true\ncheck: true\n",
        &["run"],
        "cli-profile-key-elsewhere",
        2.0,
    );
    refused("command: fmt\n", &["run"], "cli-profile-other-command", 1.0);
    refused("command: rnu\n", &["run"], "cli-profile-command", 1.0);
    refused("bail: sometimes\n", &["run"], "cli-profile-type", 1.0);
    refused("iterations: many\n", &["run"], "cli-profile-value", 1.0);
    refused(
        "reporters: [cli, pdf]\n",
        &["run"],
        "cli-profile-value",
        1.0,
    );
}

#[test]
fn a_secret_in_a_profile_is_refused() {
    let token = format!("ghp_{}", "a1B2".repeat(9));
    refused(
        &format!("bail: true\nenv-var:\n  anything: {token}\n"),
        &["run"],
        "cli-profile-secret",
        2.0,
    );
    refused(
        "env-var:\n  password: hunter2\n",
        &["run"],
        "cli-profile-secret",
        1.0,
    );
    // Une référence n'est pas un secret.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p.yaml");
    std::fs::write(&file, "env-var-from-env:\n  password: SHOP_PASSWORD\n").unwrap();
    let args = run(&["run", "-p", &file.display().to_string()], None);
    assert_eq!(args.context.env_var_from_env[0].value, "SHOP_PASSWORD");
}

#[test]
fn paths_start_from_the_folder_of_the_profile() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("api")).unwrap();
    let file = dir.path().join("p.yaml");
    std::fs::write(&file, "target: api\niteration-data: data.csv\n").unwrap();
    let args = run(&["run", "-p", &file.display().to_string()], None);
    assert_eq!(Path::new(&args.target), dir.path().join("api"));
    assert_eq!(args.iteration_data, Some(dir.path().join("data.csv")));
    // Un nom de collection n'est pas un chemin.
    std::fs::write(&file, "target: Shop\n").unwrap();
    assert_eq!(
        run(&["run", "-p", &file.display().to_string()], None).target,
        "Shop"
    );
}
