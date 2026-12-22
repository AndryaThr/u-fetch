//! Exécuteur d'automatisations avec un hôte simulé : ordre, sorties, temps,
//! erreurs, reconnexion, secrets et pilotage (plan 31).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::automation::{Automation, Step};
use uf_runner::automation::{
    Attempt, AutoEvent, AutomationReport, Call, Control, Launch, Outcome, RunContext, StepExecutor,
    StepState, WaitReason, check, references, run,
};
use uf_runner::extract::Response;
use uf_store::file::{Item, Kind, read};

fn automation(steps: &str) -> Automation {
    let text = format!("format: 1\nid: A\nname: Auto\n{steps}");
    match read(Kind::Automation, &text).unwrap().item {
        Item::Automation(automation) => automation,
        _ => unreachable!(),
    }
}

type Reply = Box<dyn Fn(usize) -> Result<Response, CoreError>>;

/// Hôte simulé : une réponse par étape, selon le rang de l'envoi.
#[derive(Default)]
struct Fake {
    replies: HashMap<String, Reply>,
    /// Étape, instant de départ et valeurs injectées.
    sent: RefCell<Vec<(String, Instant, Vec<String>)>>,
    saved: RefCell<Vec<(String, String, bool)>>,
    /// Secrets annoncés par `on_response`, par envoi.
    announced: RefCell<Vec<Vec<String>>>,
    outputs: Vec<(String, String)>,
}

impl Fake {
    fn reply(
        mut self,
        step: &str,
        reply: impl Fn(usize) -> Result<Response, CoreError> + 'static,
    ) -> Self {
        self.replies.insert(step.into(), Box::new(reply));
        self
    }

    fn order(&self) -> Vec<String> {
        self.sent
            .borrow()
            .iter()
            .map(|(id, ..)| id.clone())
            .collect()
    }

    fn gap(&self, index: usize) -> u128 {
        let sent = self.sent.borrow();
        (sent[index + 1].1 - sent[index].1).as_millis()
    }
}

fn answer(status: u16, body: Value) -> Response {
    Response {
        status,
        body: body.to_string().into_bytes(),
        duration_ms: 5.0,
        ..Response::default()
    }
}

impl StepExecutor for Fake {
    fn name(&self, step: &Step) -> String {
        step.id.to_uppercase()
    }

    fn run(
        &self,
        call: &Call<'_>,
        on_response: &mut dyn FnMut(&Response) -> Vec<String>,
    ) -> Attempt {
        let id = call.step.id.clone();
        let rank = self.order().iter().filter(|sent| **sent == id).count();
        let mut values = Vec::new();
        for (_, template) in &call.step.with.0 {
            for token in references(template) {
                match call.context.render(&token) {
                    Ok((text, _)) => values.push(text),
                    Err(error) => {
                        return Attempt {
                            error: Some(error),
                            ..Attempt::default()
                        };
                    }
                }
            }
        }
        self.sent
            .borrow_mut()
            .push((id.clone(), Instant::now(), values));
        let reply = self
            .replies
            .get(&id)
            .map_or_else(|| Ok(answer(200, json!({}))), |reply| reply(rank));
        match reply {
            Ok(response) => {
                self.announced.borrow_mut().push(on_response(&response));
                Attempt {
                    outputs: self.outputs.clone(),
                    ..Attempt::default()
                }
            }
            Err(error) => Attempt {
                error: Some(error),
                ..Attempt::default()
            },
        }
    }

    fn script(
        &self,
        code: &str,
        _response: &Response,
        _context: &RunContext,
    ) -> Result<Option<Value>, CoreError> {
        Ok(Some(json!(format!("script:{code}"))))
    }

    fn save(&self, name: &str, value: &str, secret: bool) -> Result<(), CoreError> {
        self.saved
            .borrow_mut()
            .push((name.into(), value.into(), secret));
        Ok(())
    }
}

fn play(automation: &Automation, fake: &Fake) -> (AutomationReport, RunContext, Vec<AutoEvent>) {
    let mut events = Vec::new();
    let (report, context) = run(
        automation,
        Launch::default(),
        fake,
        &Control::new(),
        &mut |e| events.push(e.clone()),
    )
    .unwrap();
    (report, context, events)
}

const LOGIN: &str = "steps:
  - id: login
    http: { method: POST, url: /login }
    extract:
      token: { from: body, path: $.token, secret: true }
";

#[test]
fn outputs_reach_the_next_step_and_secrets_stay_masked() {
    let auto = automation(&format!(
        "{LOGIN}  - id: list
    http: {{ method: GET, url: /list }}
    with: {{ auth: \"Bearer {{{{steps.login.token}}}}\" }}
    extract:
      echo: {{ from: body, path: $.echo }}
      made: {{ from: script, code: x, saveTo: environment }}
"
    ));
    let mut fake = Fake::default()
        .reply("login", |_| Ok(answer(200, json!({"token": "s3cret"}))))
        .reply("list", |_| Ok(answer(200, json!({"echo": "vu s3cret"}))));
    fake.outputs = vec![("count".into(), "3".into())];
    let (report, context, events) = play(&auto, &fake);
    assert_eq!(report.outcome, Outcome::Passed, "{report:?}");
    assert_eq!(fake.sent.borrow()[1].2, ["s3cret"]);
    // L'hôte connaît le secret avant d'écrire l'historique de l'étape de login.
    assert_eq!(fake.announced.borrow()[0], ["s3cret"]);
    let text = serde_json::to_string(&events).unwrap();
    assert!(!text.contains("s3cret"), "{text}");
    let list = &report.steps[1];
    assert_eq!(list.extracts[0].value, "vu ••••");
    assert_eq!(
        *fake.saved.borrow(),
        [("made".to_owned(), "script:x".to_owned(), false)]
    );
    let count = list.extracts.iter().find(|e| e.name == "count").unwrap();
    assert_eq!(count.value, "3");
    // Le contexte, lui, garde la vraie valeur pour les étapes suivantes.
    assert_eq!(
        context.render("steps.login.token").unwrap(),
        ("s3cret".into(), true)
    );
    assert_eq!(context.steps_json()["login"]["token"], "s3cret");
    assert_eq!(report.to_run_report().summary.passed, 2);
}

#[test]
fn delays_run_from_the_end_of_a_response_and_yield_to_retry_after() {
    let auto = automation(
        "defaults: { delayMs: 80, onError: continue }
steps:
  - { id: a, http: { method: GET, url: /a } }
  - { id: b, http: { method: GET, url: /b }, delayMs: { min: 20, max: 40 } }
  - { id: c, http: { method: GET, url: /c }, delayBeforeMs: 60, delayMs: 0 }
  - { id: d, http: { method: GET, url: /d } }
  - { id: e, http: { method: GET, url: /e } }
",
    );
    let fake = Fake::default().reply("d", |_| {
        let mut response = answer(429, json!({}));
        response.headers = vec![("Retry-After".into(), "1".into())];
        Ok(response)
    });
    let (_, _, events) = play(&auto, &fake);
    assert!((80..130).contains(&fake.gap(0)), "{}", fake.gap(0));
    assert!((80..150).contains(&fake.gap(1)), "{}", fake.gap(1));
    assert!(fake.gap(2) < 40, "{}", fake.gap(2));
    assert!((1000..1080).contains(&fake.gap(3)), "{}", fake.gap(3));
    let waits = events.iter().filter(|e| {
        matches!(
            e,
            AutoEvent::Waiting {
                reason: WaitReason::Delay,
                ..
            }
        )
    });
    assert_eq!(waits.count(), 3);
}

#[test]
fn retries_back_off_then_fail_on_a_refused_status() {
    let steps = |max: u32| {
        automation(&format!(
            "steps:
  - id: a
    http: {{ method: GET, url: /a }}
    retry: {{ max: {max}, backoffMs: 40, factor: 2, onStatus: [503], onTimeout: true }}
"
        ))
    };
    let fake = Fake::default().reply("a", |rank| match rank {
        0 => Ok(answer(503, json!({}))),
        1 => Err(CoreError::new("http-timeout")),
        _ => Ok(answer(200, json!({}))),
    });
    let (report, ..) = play(&steps(3), &fake);
    assert_eq!(report.outcome, Outcome::Passed);
    assert_eq!(report.steps[0].attempts, 3);
    assert!((40..90).contains(&fake.gap(0)), "{}", fake.gap(0));
    assert!((80..130).contains(&fake.gap(1)), "{}", fake.gap(1));

    let fake = Fake::default().reply("a", |_| Ok(answer(503, json!({}))));
    let (report, ..) = play(&steps(1), &fake);
    assert_eq!(report.steps[0].attempts, 2);
    assert_eq!(
        report.steps[0].error.as_ref().unwrap().code,
        "automation-status-refused"
    );
}

#[test]
fn reauth_replays_the_login_once_per_request() {
    let auto = automation(&format!(
        "{LOGIN}  - id: list
    http: {{ method: GET, url: /list }}
    with: {{ auth: \"{{{{steps.login.token}}}}\" }}
    reauth: {{ rerun: login }}
"
    ));
    let login = |rank: usize| Ok(answer(200, json!({"token": format!("t{rank}")})));
    let fake = Fake::default().reply("login", login).reply("list", |rank| {
        Ok(answer(if rank == 0 { 401 } else { 200 }, json!({})))
    });
    let (report, ..) = play(&auto, &fake);
    assert_eq!(report.outcome, Outcome::Passed, "{report:?}");
    assert_eq!(fake.order(), ["login", "list", "login", "list"]);
    // La requête rejouée porte le nouveau jeton.
    assert_eq!(fake.sent.borrow()[3].2, ["t1"]);
    assert!(report.steps[1].rerun);

    let fake = Fake::default()
        .reply("login", login)
        .reply("list", |_| Ok(answer(401, json!({}))));
    let (report, ..) = play(&auto, &fake);
    assert_eq!(fake.order(), ["login", "list", "login", "list"]);
    assert_eq!(report.outcome, Outcome::Failed);
}

#[test]
fn failures_stop_or_continue_and_conditions_skip() {
    let auto = automation(
        "steps:
  - { id: slow, http: { method: GET, url: /a }, onError: continue }
  - { id: no, if: '{{ steps.slow.status == 200 }}', http: { method: GET, url: /b } }
  - id: missing
    http: { method: GET, url: /c }
    extract: { x: { from: header, name: X-Nope } }
  - { id: never, http: { method: GET, url: /d } }
",
    );
    let fake = Fake::default().reply("slow", |_| Err(CoreError::new("http-timeout")));
    let (report, ..) = play(&auto, &fake);
    let states: Vec<_> = report.steps.iter().map(|s| s.state).collect();
    assert_eq!(
        states,
        [StepState::Timeout, StepState::Skipped, StepState::Failed]
    );
    assert_eq!(
        report.steps[2].error.as_ref().unwrap().code,
        "automation-extract-missing"
    );
    assert_eq!(fake.order(), ["slow", "missing"]);
}

#[test]
fn rate_limit_and_max_duration_bound_the_run() {
    let auto = automation(
        "defaults: { rateLimit: { requests: 2, perSeconds: 0.2 } }
steps:
  - { id: a, http: { method: GET, url: /a } }
  - { id: b, http: { method: GET, url: /b } }
  - { id: c, http: { method: GET, url: /c } }
",
    );
    let fake = Fake::default();
    play(&auto, &fake);
    assert!(fake.gap(0) < 40);
    assert!((150..260).contains(&fake.gap(1)), "{}", fake.gap(1));

    let auto = automation(
        "defaults: { delayMs: 5000 }
maxDurationMs: 100
steps:
  - { id: a, http: { method: GET, url: /a } }
  - { id: b, http: { method: GET, url: /b } }
",
    );
    let fake = Fake::default();
    let start = Instant::now();
    let (report, ..) = play(&auto, &fake);
    assert_eq!(report.outcome, Outcome::Expired);
    assert_eq!(fake.order(), ["a"]);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn pause_single_step_and_stop_drive_the_run() {
    let auto = automation(
        "steps:
  - { id: a, http: { method: GET, url: /a } }
  - { id: b, http: { method: GET, url: /b } }
  - { id: c, http: { method: GET, url: /c }, delayBeforeMs: 60000 }
",
    );
    let control = Arc::new(Control::new());
    control.pause();
    let fake = Fake::default();
    let driver = control.clone();
    let mut paused = Vec::new();
    let start = Instant::now();
    let (report, _) = run(&auto, Launch::default(), &fake, &control, &mut |event| {
        match event {
            AutoEvent::Paused { step } => {
                paused.push(step.clone());
                // `a` seule, puis reprise.
                if step == "a" {
                    driver.step();
                } else {
                    driver.resume();
                }
            }
            // L'arrêt interrompt l'attente d'une minute.
            AutoEvent::Waiting { .. } => driver.stop(),
            _ => {}
        }
    })
    .unwrap();
    assert_eq!(paused, ["a", "b"]);
    assert_eq!(fake.order(), ["a", "b"]);
    assert_eq!(report.outcome, Outcome::Stopped);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn relaunches_from_a_step_with_remembered_outputs() {
    let auto = automation(&format!(
        "inputs: [{{ name: size, default: \"5\" }}, {{ name: key, secret: true }}]
{LOGIN}  - id: list
    http: {{ method: GET, url: /list }}
    with: {{ a: \"{{{{steps.login.token}}}}\", b: \"{{{{inputs.size}}}}\", c: \"{{{{inputs.key}}}}\" }}
"
    ));
    let fake = Fake::default().reply("login", |_| Ok(answer(200, json!({"token": "t"}))));
    let launch = |from: Option<&str>, context: RunContext| Launch {
        inputs: HashMap::from([("key".to_owned(), "k1".to_owned())]),
        from_step: from.map(str::to_owned),
        context,
        ..Launch::default()
    };
    let go = |launch| run(&auto, launch, &fake, &Control::new(), &mut |_| {});
    let (_, context) = go(launch(None, RunContext::default())).unwrap();
    assert!(context.secrets().contains(&"k1".to_owned()));
    let (report, _) = go(launch(Some("list"), context)).unwrap();
    assert_eq!(report.steps.len(), 1);
    assert_eq!(fake.order(), ["login", "list", "list"]);
    assert_eq!(fake.sent.borrow()[2].2, ["t", "5", "k1"]);

    // Sans sorties mémorisées, la référence manque : l'étape échoue sans partir.
    let (report, _) = go(launch(Some("list"), RunContext::default())).unwrap();
    assert_eq!(
        report.steps[0].error.as_ref().unwrap().code,
        "automation-value-missing"
    );
    let error = go(Launch::default()).unwrap_err();
    assert_eq!(error.code, "automation-input-missing");
}

#[test]
fn refuses_invalid_automations() {
    let one = "{ id: a, http: { method: GET, url: /a } }";
    for (steps, code) in [
        ("", "automation-empty"),
        (
            "steps: [{ id: 'a b', request: X }]",
            "automation-step-id-invalid",
        ),
        (
            &format!("steps: [{one}, {one}]"),
            "automation-step-duplicate",
        ),
        ("steps: [{ id: a }]", "automation-step-form"),
        (
            "steps: [{ id: a, http: { method: GET, url: /a }, override: { url: /b } }]",
            "automation-override-orphan",
        ),
        (
            "steps: [{ id: a, request: X, if: '{{ steps.b.status }}' }, { id: b, request: X }]",
            "automation-reference-later",
        ),
        (
            "steps: [{ id: a, request: X, if: '{{ inputs.nope }}' }]",
            "automation-reference-unknown",
        ),
        (
            "steps: [{ id: a, request: X, if: '{{ 1 + 1 }}' }]",
            "automation-expression-invalid",
        ),
        (
            "steps: [{ id: a, request: X, extract: { status: { from: status } } }]",
            "automation-extract-name",
        ),
        (
            "steps: [{ id: a, request: X, extract: { x: { from: header } } }]",
            "automation-extractor-incomplete",
        ),
        (
            "steps: [{ id: a, request: X, reauth: { rerun: a } }]",
            "automation-reauth-step",
        ),
        (
            "steps: [{ id: a, request: X, paginate: { type: page } }]",
            "automation-unsupported",
        ),
        (
            &format!("steps: [{one}]\noutputs: []"),
            "automation-unsupported",
        ),
    ] {
        assert_eq!(check(&automation(steps)).unwrap_err().code, code, "{steps}");
    }
}
