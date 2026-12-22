//! Exécuteur d'automatisations avec un hôte simulé : ordre, sorties, temps,
//! erreurs, reconnexion, secrets et pilotage (plan 31), boucles et groupes (plan 32).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::automation::{Automation, Step};
use uf_runner::automation::{
    Attempt, AutoEvent, AutomationReport, Call, Checkpoint, Control, Launch, Outcome, RunContext,
    StepExecutor, StepState, WaitReason, check, references, run,
};
use uf_runner::extract::Response;
use uf_runner::output::{Opening, OutputFile};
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
    files: HashMap<String, String>,
    written: Written,
    checkpoints: RefCell<Vec<Option<Checkpoint>>>,
    /// Page demandée à chaque envoi d'une étape paginée.
    pages: RefCell<Vec<String>>,
    scripts_read: bool,
}

/// Fichiers écrits : contenu, et vrai une fois en place.
type Written = Rc<RefCell<BTreeMap<String, (String, bool)>>>;

struct Memory {
    files: Written,
    name: String,
    text: Vec<u8>,
}

impl Memory {
    fn store(&self, done: bool) {
        let text = String::from_utf8(self.text.clone()).unwrap();
        self.files
            .borrow_mut()
            .insert(self.name.clone(), (text, done));
    }
}

impl OutputFile for Memory {
    fn write(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        self.text.extend_from_slice(bytes);
        Ok(())
    }

    fn sync(&mut self) -> Result<u64, CoreError> {
        self.store(false);
        Ok(self.text.len() as u64)
    }

    fn truncate(&mut self, length: u64) -> Result<(), CoreError> {
        self.text.truncate(length as usize);
        Ok(())
    }

    fn commit(self: Box<Self>) -> Result<(), CoreError> {
        self.store(true);
        Ok(())
    }

    fn abandon(self: Box<Self>, keep: bool) {
        if !keep {
            self.files.borrow_mut().remove(&self.name);
        }
    }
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
        if call.step.paginate.is_some() {
            let shown = |name: &str| {
                let token = format!("steps.{id}.page.{name}");
                call.context.render(&token).map_or("-".into(), |v| v.0)
            };
            self.pages
                .borrow_mut()
                .push(["number", "offset", "cursor", "url"].map(shown).join(" "));
        }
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

    fn open(&self, file: &str) -> Result<Box<dyn std::io::Read>, CoreError> {
        match self.files.get(file) {
            Some(text) => Ok(Box::new(std::io::Cursor::new(text.clone().into_bytes()))),
            None => Err(CoreError::new("automation-loop-file-missing").arg("file", file)),
        }
    }

    fn save(&self, name: &str, value: &str, secret: bool) -> Result<(), CoreError> {
        self.saved
            .borrow_mut()
            .push((name.into(), value.into(), secret));
        Ok(())
    }

    fn variable(&self, name: &str) -> Result<Option<String>, CoreError> {
        Ok((name == "folder").then(|| "sorties".to_owned()))
    }

    fn create(&self, opening: &Opening<'_>) -> Result<(String, Box<dyn OutputFile>), CoreError> {
        let mut text = Vec::new();
        if let Some(partial) = opening.resume {
            text = self.written.borrow()[opening.file].0.clone().into_bytes();
            text.truncate(partial.bytes as usize);
        }
        let file = Memory {
            files: self.written.clone(),
            name: opening.file.to_owned(),
            text,
        };
        Ok((opening.file.to_owned(), Box::new(file)))
    }

    fn scripts_read_collected(&self, _automation: &Automation) -> bool {
        self.scripts_read
    }

    fn checkpoint(&self, state: Option<&Checkpoint>) -> Result<(), CoreError> {
        self.checkpoints.borrow_mut().push(state.cloned());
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
    assert_eq!(context.steps_json(true)["login"]["token"], "s3cret");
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
    ] {
        assert_eq!(check(&automation(steps)).unwrap_err().code, code, "{steps}");
    }
}

// --- Boucles et groupes (plan 32) ---

/// Valeurs injectées par `with` à chaque envoi, jointes par `|`.
fn injected(fake: &Fake) -> Vec<String> {
    let sent = fake.sent.borrow();
    sent.iter().map(|(_, _, values)| values.join("|")).collect()
}

fn value(context: &RunContext, token: &str) -> String {
    context.render(token).unwrap().0
}

fn summary(report: &AutomationReport, step: &str) -> (u32, u32, Option<u32>) {
    let found = report
        .steps
        .iter()
        .rfind(|r| r.step == step && r.summary.is_some())
        .unwrap();
    let summary = found.summary.unwrap();
    (summary.iterations, summary.failed, summary.collected)
}

fn error_of<'a>(report: &'a AutomationReport, step: &str) -> &'a str {
    let found = report.steps.iter().rfind(|r| r.step == step).unwrap();
    &found.error.as_ref().unwrap().code
}

#[test]
fn for_each_reads_outputs_inputs_lists_and_files() {
    let auto = automation(
        "inputs:
  - { name: ids, default: \"7, 8,9\" }
  - { name: json, default: '[{\"id\":\"x\"}]' }
steps:
  - { id: search, http: { method: GET, url: /s }, extract: { ids: { from: body, path: '$.r[*].id' } } }
  - id: a
    loop: { forEach: \"{{steps.search.ids}}\", as: id }
    http: { method: GET, url: /a }
    with: { v: \"{{loop.id}}/{{loop.index}}/{{loop.count}}\" }
    collect: $.items[*]
  - { id: b, loop: { forEach: \"{{steps.search.body.$.r[*]}}\", maxIterations: 1 }, request: X, with: { v: \"{{loop.item.id}}\" } }
  - { id: c, loop: { forEach: \"{{inputs.ids}}\", as: id }, request: X, with: { v: \"{{loop.id}}\" } }
  - { id: d, loop: { forEach: \"{{inputs.json}}\", as: o }, request: X, with: { v: \"{{loop.o.id}}\" } }
  - { id: e, loop: { forEach: [fr, 01], as: l }, request: X, with: { v: \"{{loop.l}}\" } }
  - { id: f, loop: { forEach: { file: data/c.csv }, as: c }, request: X, with: { v: \"{{loop.c.email}}\" } }
  - { id: g, loop: { forEach: { file: data/c.json }, as: c }, request: X, with: { v: \"{{loop.c.email}}\" } }
  - { id: h, loop: { forEach: \"{{steps.search.body.$.none[*]}}\" }, request: X }
",
    );
    let mut fake = Fake::default()
        .reply("search", |_| {
            Ok(answer(
                200,
                json!({"r": [{"id": 1}, {"id": 2}], "none": []}),
            ))
        })
        .reply("a", |rank| {
            Ok(answer(200, json!({"items": vec![rank; rank + 2]})))
        });
    fake.files = HashMap::from([
        (
            "data/c.csv".into(),
            "id,email\n1,a@x\n2,b@x\n3,c@x\n".into(),
        ),
        ("data/c.json".into(), r#"[{"email":"j@x"}]"#.into()),
    ]);
    let (report, context, events) = play(&auto, &fake);
    assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
    assert_eq!(
        injected(&fake)[1..],
        [
            "1|0|2", "2|1|2", "1", "7", "8", "9", "x", "fr", "01", "a@x", "b@x", "c@x", "j@x"
        ]
    );
    assert_eq!(summary(&report, "a"), (2, 0, Some(5)));
    assert_eq!(summary(&report, "h"), (0, 0, None));
    assert_eq!(value(&context, "steps.a.collected"), "[0,0,1,1,1]");
    assert_eq!(value(&context, "len(steps.a.iterations)"), "2");
    assert_eq!(value(&context, "steps.a.iterations[1].status"), "200");
    let counts: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            AutoEvent::Iteration {
                step, index, count, ..
            } if step == "a" || step == "f" => Some((*index, *count)),
            _ => None,
        })
        .collect();
    // Un fichier lu en flux n'annonce pas son nombre de lignes.
    assert_eq!(
        counts,
        [(0, Some(2)), (1, Some(2)), (0, None), (1, None), (2, None)]
    );
}

#[test]
fn times_while_and_until_stop_where_they_should() {
    let auto = automation(
        "defaults: { onError: continue }
steps:
  - { id: t, loop: { times: 3 }, request: X }
  - { id: w, loop: { while: \"{{ loop.index < 2 }}\", maxIterations: 9 }, request: X }
  - { id: u, loop: { until: \"{{ steps.u.body.$.state == 'done' }}\", maxIterations: 9 }, request: X }
  - { id: l, loop: { until: \"{{ len(steps.l.collected) >= 4 }}\", maxIterations: 9 }, request: X, collect: $.items }
  - { id: b, loop: { times: 9, breakWhen: \"{{ loop.index == 1 }}\" }, request: X }
  - { id: z, loop: { times: 0 }, request: X }
  - { id: x, loop: { until: \"{{ steps.x.status == 500 }}\", maxIterations: 3 }, request: X }
  - { id: y, loop: { while: \"{{ true }}\", maxIterations: 2 }, request: X }
",
    );
    let fake = Fake::default()
        .reply("u", |rank| {
            Ok(answer(
                200,
                json!({"state": if rank == 3 { "done" } else { "running" }}),
            ))
        })
        .reply("l", |_| Ok(answer(200, json!({"items": [1, 2, 3]}))));
    let (report, _, _) = play(&auto, &fake);
    let sent = |id: &str| fake.order().iter().filter(|s| *s == id).count();
    let counts = ["t", "w", "u", "l", "b", "z", "x", "y"].map(sent);
    assert_eq!(counts, [3, 2, 4, 2, 2, 0, 3, 2]);
    assert_eq!(error_of(&report, "x"), "automation-loop-exhausted");
    assert_eq!(error_of(&report, "y"), "automation-loop-exhausted");
    assert_eq!(summary(&report, "u"), (4, 0, None));
    assert_eq!(report.outcome, Outcome::Failed);
    let failed = report.steps.iter().filter(|r| r.state == StepState::Failed);
    assert_eq!(failed.count(), 2);
}

#[test]
fn groups_nest_and_keep_the_detail_of_each_iteration() {
    let auto = automation(
        "steps:
  - id: outer
    loop: { forEach: [fr, en], as: lang }
    group:
      steps:
        - { id: open, request: X, with: { v: \"{{loop.lang}}\" }, extract: { n: { from: body, path: $.n } } }
        - id: inner
          loop: { times: 3 }
          group:
            steps:
              - id: page
                request: X
                with: { v: \"{{loop.parent.lang}}{{loop.index}}{{steps.open.n}}\" }
                collect: $.items[*]
              - { id: second, if: \"{{ loop.index == 2 }}\", request: X }
  - { id: after, request: X, with: { v: \"{{steps.outer.iterations[0].open.n}}{{steps.outer.iterations[1].inner.iterations[2].page.collected[1]}}\" } }
",
    );
    let fake = Fake::default()
        .reply("open", |rank| Ok(answer(200, json!({"n": rank}))))
        .reply("page", |rank| {
            Ok(answer(200, json!({"items": ["a", rank]})))
        });
    let (report, context, _) = play(&auto, &fake);
    assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
    assert_eq!(
        injected(&fake),
        [
            "fr", "fr|0|0", "fr|1|0", "fr|2|0", "", "en", "en|0|1", "en|1|1", "en|2|1", "", "0|5"
        ]
    );
    // Une étape ignorée ne garde rien de l'itération d'avant.
    let second = "steps.outer.iterations[1].inner.iterations[1].second";
    assert_eq!(
        context.render(second).unwrap_err().code,
        "automation-value-missing"
    );
    let page = report.steps.iter().filter(|r| r.step == "page");
    let ranks: Vec<_> = page.map(|r| r.iteration.clone()).collect();
    assert_eq!(ranks[4], [1, 1]);
    let run = report.to_run_report();
    // 2 ouvertures, 6 pages, 6 « second » dont 4 ignorées, la dernière étape ;
    // les bilans de boucle ne comptent pas.
    assert_eq!((run.summary.requests, run.summary.skipped), (15, 4));
    assert!(run.results.iter().any(|r| r.name == "PAGE [2.2]"));
}

#[test]
fn loop_delays_apply_inside_the_loop_only() {
    let auto = automation(
        "defaults: { delayMs: 10 }
steps:
  - { id: a, loop: { times: 3, delayMs: 80 }, request: X }
  - id: g
    loop: { times: 2, delayMs: 60 }
    group:
      steps:
        - { id: b, request: X }
        - { id: c, request: X, delayMs: 120 }
    delayMs: 0
  - { id: d, request: X }
",
    );
    let fake = Fake::default();
    let (_, _, _) = play(&auto, &fake);
    assert_eq!(
        fake.order(),
        ["a", "a", "a", "b", "c", "b", "c", "d"].map(String::from)
    );
    let gaps: Vec<u128> = (0..7).map(|index| fake.gap(index)).collect();
    for (gap, expected) in gaps.iter().zip([80, 80, 10, 60, 60, 60, 0]) {
        assert!((expected..expected + 45).contains(gap), "{gaps:?}");
    }
}

#[test]
fn failed_iterations_stop_skip_or_retry() {
    let play_with = |on_error: &str, failing: fn(usize) -> bool| {
        let auto = automation(&format!(
            "steps:
  - id: a
    loop: {{ forEach: [x, y, z], as: v, onError: {on_error} }}
    request: X
    with: {{ v: \"{{{{loop.v}}}}\" }}
    collect: $.id
  - {{ id: end, request: X }}
"
        ));
        let fake = Fake::default().reply("a", move |rank| {
            if failing(rank) {
                Err(CoreError::new("http-connect"))
            } else {
                Ok(answer(200, json!({"id": rank})))
            }
        });
        let (report, _, events) = play(&auto, &fake);
        (report, injected(&fake).join(","), events)
    };
    let (report, sent, _) = play_with("stop", |rank| rank == 1);
    assert_eq!((sent.as_str(), report.outcome), ("x,y", Outcome::Failed));
    assert_eq!(summary(&report, "a"), (2, 1, Some(1)));

    let (report, sent, _) = play_with("skip", |rank| rank == 1);
    assert_eq!((sent.as_str(), report.outcome), ("x,y,z,", Outcome::Failed));
    assert_eq!(summary(&report, "a"), (3, 1, Some(2)));

    let (report, sent, events) = play_with("retry", |rank| rank == 1);
    assert_eq!(
        (sent.as_str(), report.outcome),
        ("x,y,y,z,", Outcome::Passed)
    );
    assert_eq!(summary(&report, "a"), (3, 0, Some(3)));
    assert_eq!(report.steps.len(), 5);
    assert!(events.iter().any(|event| matches!(
        event,
        AutoEvent::Iteration {
            index: 1,
            attempt: 2,
            ..
        }
    )));

    // Deux échecs de suite : la boucle s'arrête.
    let (report, sent, _) = play_with("retry", |rank| rank == 1 || rank == 2);
    assert_eq!((sent.as_str(), report.outcome), ("x,y,y", Outcome::Failed));
}

#[test]
fn a_loop_logs_in_again_and_can_be_stopped() {
    let auto = automation(&format!(
        "{LOGIN}  - id: g
    loop: {{ until: \"{{{{ false }}}}\", maxIterations: 100000 }}
    group:
      steps:
        - {{ id: list, request: X, with: {{ t: \"{{{{steps.login.token}}}}\" }}, reauth: {{ rerun: login }} }}
"
    ));
    let fake = Fake::default()
        .reply("login", |rank| {
            Ok(answer(200, json!({"token": format!("t{rank}")})))
        })
        .reply("list", |rank| {
            Ok(answer(if rank == 1 { 401 } else { 200 }, json!({})))
        });
    let control = Arc::new(Control::new());
    let driver = control.clone();
    let (report, _) = run(&auto, Launch::default(), &fake, &control, &mut |event| {
        if matches!(event, AutoEvent::Iteration { index: 3, .. }) {
            driver.stop();
        }
    })
    .unwrap();
    assert_eq!(report.outcome, Outcome::Stopped);
    assert_eq!(injected(&fake), ["", "t0", "t0", "", "t1", "t1"]);
    let last = report.steps.last().unwrap();
    assert_eq!(
        (last.step.as_str(), last.state),
        ("g", StepState::Cancelled)
    );
}

#[test]
fn refuses_invalid_loops_and_groups() {
    let step = |fields: &str| format!("steps: [{{ id: a, request: X, {fields} }}]");
    let group = |fields: &str| {
        format!(
            "steps: [{{ id: g, group: {{ steps: [{{ id: a, request: X, {fields} }}] }} }}, {{ id: z, request: X }}]"
        )
    };
    for (steps, code) in [
        (
            step("loop: { while: '{{ true }}' }"),
            "automation-loop-unbounded",
        ),
        (
            step("loop: { until: '{{ true }}', maxIterations: 0 }"),
            "automation-loop-unbounded",
        ),
        (step("loop: { delayMs: 1 }"), "automation-loop-form"),
        (
            step("loop: { times: 1, forEach: [a] }"),
            "automation-loop-form",
        ),
        (
            step("loop: { forEach: [a], as: index }"),
            "automation-loop-name",
        ),
        (
            step("loop: { forEach: ['{{x}}'] }"),
            "automation-loop-list",
        ),
        (
            step("loop: { forEach: { file: a.xlsx } }"),
            "automation-loop-file",
        ),
        (
            step("loop: { forEach: '{{ steps.a.body }}' }"),
            "automation-reference-later",
        ),
        (
            step("loop: { times: 1, breakWhen: '{{ loop.item }}' }"),
            "automation-reference-unknown",
        ),
        (
            step("with: { v: '{{ loop.index }}' }"),
            "automation-reference-unknown",
        ),
        (
            step("loop: { times: 2 }, with: { v: '{{ loop.parent.index }}' }"),
            "automation-reference-unknown",
        ),
        (
            step("with: { v: '{{ steps.a.status }}' }"),
            "automation-reference-later",
        ),
        (step("collect: '$['"), "response-jsonpath-invalid"),
        (step("group: { steps: [] }"), "automation-step-form"),
        (
            "steps: [{ id: g, group: { steps: [] } }]".into(),
            "automation-group-empty",
        ),
        (
            "steps: [{ id: g, retry: { max: 1 }, group: { steps: [{ id: a, request: X }] } }]"
                .into(),
            "automation-group-field",
        ),
        (
            "steps: [{ id: g, group: { steps: [{ id: g, request: X }] } }]".into(),
            "automation-step-duplicate",
        ),
        (
            group("if: '{{ steps.z.status }}'"),
            "automation-reference-later",
        ),
        (
            group("paginate: { type: page }"),
            "automation-pagination-field",
        ),
        (
            "steps: [{ id: a, request: X, loop: { times: 2 } }, { id: b, request: X, reauth: { rerun: a } }]"
                .into(),
            "automation-reauth-step",
        ),
    ] {
        assert_eq!(check(&automation(&steps)).unwrap_err().code, code, "{steps}");
    }
}

#[test]
fn a_bad_source_fails_the_loop_alone() {
    let auto = automation(
        "defaults: { onError: continue }
steps:
  - { id: s, request: X }
  - { id: a, loop: { forEach: \"{{steps.s.body.$.nope}}\" }, request: X }
  - { id: b, loop: { forEach: \"{{steps.s.status}}\" }, request: X }
  - { id: c, loop: { forEach: { file: no.csv } }, request: X }
  - { id: d, loop: { forEach: { file: bad.json } }, request: X }
  - { id: e, request: X, collect: $.x }
",
    );
    let mut fake = Fake::default().reply("e", |_| {
        let mut response = answer(200, json!({}));
        response.body = b"<html>".to_vec();
        Ok(response)
    });
    fake.files = HashMap::from([("bad.json".into(), "[1, oups]".into())]);
    let (report, ..) = play(&auto, &fake);
    let codes = ["a", "b", "c", "d", "e"].map(|step| error_of(&report, step));
    assert_eq!(
        codes,
        [
            "automation-value-missing",
            "automation-loop-list",
            "automation-loop-file-missing",
            "automation-loop-file-invalid",
            "response-not-json"
        ]
    );
    assert_eq!(fake.order(), ["s", "d", "e"]);
}

// --- Pagination et sorties (plan 33) ---

fn page_of(items: &[u32], extra: Value) -> Result<Response, CoreError> {
    let items: Vec<Value> = items
        .iter()
        .map(|id| json!({"id": id, "category": {"name": format!("c{id}")}}))
        .collect();
    let mut body = json!({"items": items});
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().cloned().unwrap_or_default());
    Ok(Response {
        url: "https://api.test/v1/list?page=1".into(),
        ..answer(200, body)
    })
}

/// Trois pages pleines de deux éléments, puis une page d'un seul.
fn four_pages(rank: usize) -> Result<Response, CoreError> {
    let first = rank as u32 * 2 + 1;
    let full = [first, first + 1];
    let (items, next) = match rank {
        0..3 => (&full[..], json!(format!("c{}", rank + 1))),
        _ => (&full[..1], json!(null)),
    };
    let link = format!("</v1/list?cursor={}>; rel=\"next\"", rank + 1);
    let mut response = page_of(items, json!({"next": next, "link": format!("/v1/n{rank}")}))?;
    if rank < 3 {
        response.headers.push(("Link".into(), link));
    }
    Ok(response)
}

fn paged(paginate: &str, rest: &str) -> Automation {
    automation(&format!(
        "steps:
  - id: p
    request: X
    collect: $.items[*]
    paginate: {{ {paginate} }}
{rest}"
    ))
}

const CSV: &str = "outputs:
  - { from: steps.p.collected, file: \"{{folder}}/p.csv\" }
  - { from: steps.p.collected, file: p.json }
  - { from: steps.p.collected, file: p.jsonl }
";

#[test]
fn every_pagination_type_finds_its_next_page() {
    for (paginate, pages) in [
        (
            "type: page, param: page, limit: 2",
            ["1 - - -", "2 - - -", "3 - - -", "4 - - -"],
        ),
        (
            "type: page, param: page, start: 0, step: 5, maxPages: 4",
            ["0 - - -", "5 - - -", "10 - - -", "15 - - -"],
        ),
        (
            "type: offset, param: from, limit: 2",
            ["1 0 - -", "2 2 - -", "3 4 - -", "4 6 - -"],
        ),
        (
            "type: cursor, param: cursor, nextFrom: $.next",
            ["1 - - -", "2 - c1 -", "3 - c2 -", "4 - c3 -"],
        ),
        (
            "type: link-header",
            [
                "1 - - -",
                "2 - - https://api.test/v1/list?cursor=1",
                "3 - - https://api.test/v1/list?cursor=2",
                "4 - - https://api.test/v1/list?cursor=3",
            ],
        ),
        (
            "type: next-url, nextFrom: { from: body, path: $.link }, maxPages: 4",
            [
                "1 - - -",
                "2 - - https://api.test/v1/n0",
                "3 - - https://api.test/v1/n1",
                "4 - - https://api.test/v1/n2",
            ],
        ),
    ] {
        let auto = paged(
            paginate,
            "  - { id: end, request: X, with: { v: \"{{len(steps.p.collected)}}\" } }\n",
        );
        let fake = Fake::default().reply("p", four_pages);
        let (report, context, _) = play(&auto, &fake);
        assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
        assert_eq!(*fake.pages.borrow(), pages, "{paginate}");
        assert_eq!(summary(&report, "p"), (4, 0, Some(7)));
        assert_eq!(
            value(&context, "steps.p.page.number"),
            pages[3].split(' ').next().unwrap()
        );
        assert_eq!(report.steps[2].iteration, [2]);
    }
}

#[test]
fn stop_when_max_pages_and_faulty_servers_end_a_pagination() {
    let run_with = |paginate: &str, reply: fn(usize) -> Result<Response, CoreError>| {
        let fake = Fake::default().reply("p", reply);
        let (report, ..) = play(&paged(paginate, ""), &fake);
        (fake.pages.borrow().len(), report)
    };
    let stop = "type: page, param: page, stopWhen: \"{{ steps.p.page.body.$.next == null }}\"";
    assert_eq!(run_with(stop, four_pages).0, 4);
    let early = "type: page, param: page, stopWhen: \"{{ steps.p.page.number >= 2 }}\"";
    assert_eq!(run_with(early, four_pages).0, 2);
    let short = "type: cursor, param: c, nextFrom: $.next, maxPages: 2";
    assert_eq!(run_with(short, four_pages).0, 2);
    let (_, report) = run_with(short, |rank| {
        let mut response = four_pages(0)?;
        response.status = if rank == 1 { 500 } else { 200 };
        Ok(response)
    });
    let refused = report.steps[1].error.as_ref().unwrap();
    assert_eq!(refused.code, "automation-status-refused");
    let empty = "type: page, param: page, maxPages: 50";
    assert_eq!(run_with(empty, |_| page_of(&[], json!({}))).0, 1);

    for (paginate, expected) in [
        ("type: cursor, param: c, nextFrom: $.next", "stuck"),
        ("type: next-url, nextFrom: $.away", "origin"),
        ("type: next-url, nextFrom: $.bad", "url"),
    ] {
        let (_, report) = run_with(paginate, |_| {
            page_of(
                &[1],
                json!({"next": "same", "away": "https://autre.test/x", "bad": "http://["}),
            )
        });
        assert_eq!(
            error_of(&report, "p"),
            format!("automation-pagination-{expected}")
        );
    }
}

#[test]
fn collected_items_go_straight_to_their_files() {
    let fake = Fake::default().reply("p", four_pages);
    let (report, context, _) = play(&paged("type: page, param: page, limit: 2", CSV), &fake);
    assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
    let written = fake.written.borrow();
    assert!(written.values().all(|(_, done)| *done));
    assert_eq!(
        written["sorties/p.csv"].0,
        "id,category.name\n1,c1\n2,c2\n3,c3\n4,c4\n5,c5\n6,c6\n7,c7\n"
    );
    let json: Value = serde_json::from_str(&written["p.json"].0).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 7);
    assert_eq!(written["p.jsonl"].0.lines().count(), 7);
    let files: Vec<_> = report
        .outputs
        .iter()
        .map(|output| (output.file.as_str(), output.items))
        .collect();
    assert_eq!(
        files,
        [("sorties/p.csv", 7.0), ("p.json", 7.0), ("p.jsonl", 7.0)]
    );
    // Personne d'autre ne les lit : rien n'est resté en mémoire.
    assert!(context.render("steps.p.collected").is_err());

    // Un script qui les lit les garde.
    let fake = Fake {
        scripts_read: true,
        ..Fake::default().reply("p", four_pages)
    };
    let (_, context, _) = play(&paged("type: page, param: page, limit: 2", CSV), &fake);
    assert_eq!(value(&context, "len(steps.p.collected)"), "7");
}

#[test]
fn an_interrupted_pagination_resumes_with_the_same_files() {
    let auto = paged("type: cursor, param: c, nextFrom: $.next", CSV);
    let whole = Fake::default().reply("p", four_pages);
    play(&auto, &whole);
    assert!(whole.checkpoints.borrow().last().unwrap().is_none());

    for failing in 1..4 {
        let first = Fake::default().reply("p", move |rank| {
            if rank == failing {
                Err(CoreError::new("http-connect"))
            } else {
                four_pages(rank)
            }
        });
        let (report, ..) = play(&auto, &first);
        assert_eq!(report.outcome, Outcome::Failed);
        assert!(first.written.borrow().values().all(|(_, done)| !done));
        let checkpoint = first.checkpoints.borrow().last().unwrap().clone().unwrap();
        assert_eq!(checkpoint.pages as usize, failing);

        // L'arrêt brutal a pu laisser une page à moitié écrite.
        for (text, _) in first.written.borrow_mut().values_mut() {
            text.push_str("à moitié");
        }
        let second = Fake {
            written: first.written.clone(),
            ..Fake::default().reply("p", move |rank| four_pages(rank + failing))
        };
        let launch = Launch {
            resume: Some(checkpoint),
            ..Launch::default()
        };
        let (report, _) = run(&auto, launch, &second, &Control::new(), &mut |_| {}).unwrap();
        assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
        assert_eq!(*second.written.borrow(), *whole.written.borrow());
        assert_eq!(summary(&report, "p"), (4, 0, Some(7)));
    }
}

#[test]
fn a_resume_point_never_holds_a_secret() {
    let auto = automation(&format!(
        "{LOGIN}  - id: p
    request: X
    paginate: {{ type: cursor, param: c, nextFrom: $.next }}
"
    ));
    let fake = Fake::default()
        .reply("login", |_| Ok(answer(200, json!({"token": "s3cret"}))))
        .reply("p", |rank| match rank {
            0 => page_of(&[1], json!({"next": "a"})),
            1 => page_of(&[1], json!({"next": "s3cret-2"})),
            _ => Err(CoreError::new("http-connect")),
        });
    play(&auto, &fake);
    let checkpoints = fake.checkpoints.borrow();
    let cursors: Vec<_> = checkpoints
        .iter()
        .map(|state| state.as_ref().and_then(|s| s.position.cursor.clone()))
        .collect();
    assert_eq!(cursors, [None, Some("a".into()), None]);
}

#[test]
fn steps_and_pages_write_their_own_files() {
    let auto = automation(
        "steps:
  - id: login
    request: X
    extract: { token: { from: body, path: $.token, secret: true } }
  - id: g
    loop: { forEach: [fr, ../en], as: lang }
    group:
      steps:
        - id: p
          request: X
          collect: $.items[*]
          paginate: { type: page, param: page, limit: 2 }
          outputs:
            - { from: steps.p.collected, file: \"{{loop.lang}}.csv\", columns: [id], separator: ;, header: false }
            - { from: steps.p.body, file: \"brut/{{loop.lang}}.json\", format: raw, perPage: true }
  - id: echo
    request: X
    extract: { who: { from: body, path: $.who } }
    outputs:
      - { from: steps.echo.body, file: echo.json }
      - { from: steps.echo.who, file: who.txt, format: raw, includeSecrets: true }
outputs:
  - { from: all, file: rapport.json }
",
    );
    let fake = Fake::default()
        .reply("login", |_| Ok(answer(200, json!({"token": "s3cret"}))))
        .reply("p", |rank| four_pages(2 + rank % 2))
        .reply("echo", |_| Ok(answer(200, json!({"who": "s3cret"}))));
    let (report, ..) = play(&auto, &fake);
    assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
    let written = fake.written.borrow();
    let names: Vec<&str> = written.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            ".._en.csv",
            "brut/.._en-1.json",
            "brut/.._en-2.json",
            "brut/fr-1.json",
            "brut/fr-2.json",
            "echo.json",
            "fr.csv",
            "rapport.json",
            "who.txt"
        ]
    );
    assert_eq!(written["fr.csv"].0, "5\n6\n7\n");
    assert_eq!(written["echo.json"].0, "{\n  \"who\": \"••••\"\n}\n");
    assert_eq!(written["who.txt"].0, "s3cret");
    let saved: Value = serde_json::from_str(&written["rapport.json"].0).unwrap();
    assert_eq!(saved["outcome"], "passed");
    assert_eq!(report.outputs.len(), 9);
}

#[test]
fn a_replayed_pagination_forgets_the_failed_attempt() {
    let auto = automation(
        "steps:
  - id: p
    loop: { times: 2, onError: retry }
    request: X
    collect: $.items[*].id
    paginate: { type: page, param: page, limit: 2 }
outputs:
  - { from: steps.p.collected, file: p.csv }
",
    );
    // Première itération : pages 3 et 4. Seconde : page 3, échec, puis 3 et 4.
    let fake = Fake::default().reply("p", |rank| match rank {
        0 | 2 | 4 => four_pages(2),
        3 => Err(CoreError::new("http-connect")),
        _ => four_pages(3),
    });
    let (report, ..) = play(&auto, &fake);
    assert_eq!(report.outcome, Outcome::Passed, "{report:#?}");
    assert_eq!(
        fake.written.borrow()["p.csv"].0,
        "value\n5\n6\n7\n5\n6\n7\n"
    );
}

#[test]
fn invalid_paginations_and_outputs_are_refused() {
    let code = |text: String| {
        let steps = format!("steps:\n  - {{ id: a, request: X }}\n{text}");
        check(&automation(&steps)).unwrap_err().code
    };
    for (paginate, expected) in [
        ("type: page, param: page", "unbounded"),
        ("type: page, param: page, maxPages: 0", "unbounded"),
        ("type: page, maxPages: 1", "field"),
        ("type: page, param: p, step: 0, maxPages: 1", "field"),
        ("type: offset, param: o", "field"),
        ("type: cursor, param: c", "field"),
        (
            "type: next-url, nextFrom: { from: script, code: x }",
            "field",
        ),
        (
            "type: cursor, param: c, nextFrom: $.x, limitParam: l",
            "field",
        ),
    ] {
        let step = format!("  - {{ id: p, request: X, paginate: {{ {paginate} }} }}\n");
        assert_eq!(
            code(step),
            format!("automation-pagination-{expected}"),
            "{paginate}"
        );
    }
    // Un filtre écarte des éléments : une page courte ne prouve plus la fin.
    let filtered = "  - { id: p, request: X, collect: '$.items[?@.ok]', paginate: { type: page, param: page, limit: 2 } }\n";
    assert_eq!(code(filtered.into()), "automation-pagination-unbounded");

    let paged = "  - { id: p, request: X, collect: $.i, paginate: { type: link-header } }\n";
    for (output, expected) in [
        (
            "from: steps.a.collected, file: a.csv",
            "automation-output-from",
        ),
        (
            "from: steps.zz.body, file: a.json",
            "automation-reference-unknown",
        ),
        ("from: inputs.x, file: a.json", "automation-output-from"),
        (
            "from: steps.p.body, file: a.bin",
            "automation-output-format",
        ),
        (
            "from: steps.p.collected, file: a.csv, separator: ab",
            "automation-output-separator",
        ),
        (
            "from: steps.p.collected, file: a.json, mode: append",
            "automation-output-append",
        ),
        (
            "from: steps.a.body, file: a.json, perPage: true",
            "automation-output-per-page",
        ),
        (
            "from: steps.p.collected, file: x/",
            "automation-output-file",
        ),
        (
            "from: steps.p.collected, file: \"{{steps.p.status}}.csv\"",
            "automation-reference-later",
        ),
        (
            "from: all, file: a.json }\n  - { from: all, file: a.json",
            "automation-output-duplicate",
        ),
    ] {
        assert_eq!(
            code(format!("{paged}outputs:\n  - {{ {output} }}\n")),
            expected,
            "{output}"
        );
    }
}
