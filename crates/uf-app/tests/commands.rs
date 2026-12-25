//! Appel des commandes par leur nom, comme le font les hôtes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};
use uf_app::command::{AppBuilder, Args, Channel, Command, WriteFile, command};
use uf_app::{App, Host, State};
use uf_core::CoreError;

struct NoHost;

impl Host for NoHost {
    fn pick_file(&self, _: &str, _: &[&str]) -> Option<PathBuf> {
        None
    }
    fn pick_folder(&self) -> Option<PathBuf> {
        None
    }
    fn save_file(&self, _: &str, _: WriteFile<'_>) -> Result<Option<String>, CoreError> {
        Ok(None)
    }
    fn open_window(&self, _: &str) -> Result<(), CoreError> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

struct Counter(u32);

/// Compte jusqu'à `up_to` à partir de l'état.
#[command]
async fn count(app: App, up_to: u32, on_step: Channel<u32>) -> Result<u32, CoreError> {
    let from = app.state::<Counter>().0;
    for step in from..up_to {
        let _ = on_step.send(step);
    }
    if up_to < from {
        return Err(CoreError::new("too-low"));
    }
    Ok(up_to - from)
}

#[command]
fn counter(state: State<'_, Counter>, extra: Option<u32>) -> u32 {
    state.0 + extra.unwrap_or(0)
}

fn app() -> App {
    AppBuilder::default()
        .manage(Counter(3))
        .build(Arc::new(NoHost))
}

fn call(command: Command, args: Value) -> (Result<String, CoreError>, Vec<String>) {
    let received = Arc::new(Mutex::new(Vec::new()));
    let sink = received.clone();
    let Value::Object(values) = args else {
        panic!("arguments")
    };
    let args = Args::new(
        values,
        Box::new(move |value| {
            value.as_u64()?;
            let sink = sink.clone();
            Some(Arc::new(move |text| {
                sink.lock().expect("verrou").push(text);
                true
            }))
        }),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let reply = runtime.block_on((command.run)(app(), args));
    let received = received.lock().expect("verrou").clone();
    (reply, received)
}

#[test]
fn arguments_come_from_json_and_messages_go_to_the_channel() {
    let (reply, messages) = call(count::command(), json!({ "upTo": 5, "onStep": 1 }));
    assert_eq!(reply.expect("réponse"), "2");
    assert_eq!(messages, ["3", "4"]);
}

#[test]
fn a_command_error_reaches_the_caller() {
    let (reply, _) = call(count::command(), json!({ "upTo": 1, "onStep": 1 }));
    assert_eq!(reply.expect_err("erreur").code, "too-low");
}

#[test]
fn a_missing_optional_argument_is_none() {
    assert_eq!(call(counter::command(), json!({})).0.expect("réponse"), "3");
    let (reply, _) = call(counter::command(), json!({ "extra": 4 }));
    assert_eq!(reply.expect("réponse"), "7");
}

#[test]
fn a_bad_argument_is_an_error_that_names_it() {
    for args in [json!({ "upTo": "x", "onStep": 1 }), json!({ "upTo": 5 })] {
        let error = call(count::command(), args).0.expect_err("erreur");
        assert_eq!(error.code, "command-argument-invalid");
    }
}

#[test]
fn command_names_are_unique() {
    let mut names = Map::new();
    for command in uf_app::commands() {
        assert!(
            names.insert(command.name.into(), Value::Null).is_none(),
            "{}",
            command.name
        );
    }
}
