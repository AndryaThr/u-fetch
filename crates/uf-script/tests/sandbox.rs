//! Comportement du sandbox : API pm.*, limites, erreurs, dialectes.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use uf_script::*;

fn job(phase: Phase, code: &str) -> ScriptJob {
    ScriptJob {
        phase,
        dialect: Dialect::Pm,
        sources: vec![ScriptSource {
            origin: "collection/a.req.yaml".into(),
            code: code.into(),
        }],
        context: ScriptContext {
            variables: Scopes {
                environment: vec![("host".into(), "example.test".into())],
                collection: vec![("id".into(), "42".into())],
                ..Scopes::default()
            },
            environment_name: Some("Dev".into()),
            request: ScriptRequest {
                url: "https://{{host}}/items/{{id}}?q=1".into(),
                method: "GET".into(),
                header: vec![ScriptPair {
                    key: "Accept".into(),
                    value: "application/json".into(),
                    disabled: false,
                }],
                ..ScriptRequest::default()
            },
            response: (phase == Phase::PostResponse).then(|| ScriptResponse {
                code: 200,
                status: "OK".into(),
                headers: vec![
                    ("Content-Type".into(), "application/json".into()),
                    ("Set-Cookie".into(), "sid=abc; Path=/".into()),
                ],
                body: r#"{"id":42,"items":[{"name":"a"},{"name":"b"}]}"#.into(),
                response_time: 12.0,
                ..ScriptResponse::default()
            }),
            ..ScriptContext::default()
        },
        limits: Limits::default(),
    }
}

fn run(job: &ScriptJob) -> ScriptResult {
    run_once(job, &(Arc::new(NoHost) as Arc<dyn ScriptHost>))
}

#[test]
fn pre_request_sets_variables_and_edits_the_request() {
    let result = run(&job(
        Phase::PreRequest,
        r#"
        pm.environment.set("token", "t-" + pm.variables.get("id"));
        pm.request.url.query.add({ key: "page", value: "2" });
        console.log("url", pm.variables.replaceIn(pm.request.url.toString()));
        pm.collectionVariables.unset("id");
        pm.globals.set("n", 3);
        pm.request.headers.add({ key: "X-Trace", value: "1" });
        pm.request.method = "post";
        "#,
    ));
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(
        result.changes,
        vec![
            VarChange {
                scope: "environment".into(),
                name: "token".into(),
                value: Some("t-42".into())
            },
            VarChange {
                scope: "collection".into(),
                name: "id".into(),
                value: None
            },
            VarChange {
                scope: "global".into(),
                name: "n".into(),
                value: Some("3".into())
            },
        ]
    );
    let request = result.request.unwrap();
    assert_eq!(request.method, "POST");
    assert_eq!(request.url, "https://{{host}}/items/{{id}}?q=1&page=2");
    assert!(
        request
            .header
            .iter()
            .any(|h| h.key == "X-Trace" && h.value == "1")
    );
    assert_eq!(
        result.logs[0].message,
        "url https://example.test/items/42?q=1&page=2"
    );
}

#[test]
fn post_response_tests_use_chai_and_response_helpers() {
    let result = run(&job(
        Phase::PostResponse,
        r#"
        pm.test("status", () => pm.response.to.have.status(200));
        pm.test("ok", () => pm.response.to.be.ok);
        pm.test("json", () => {
          const data = pm.response.json();
          pm.expect(data.items).to.have.lengthOf(2);
          pm.expect(data).to.have.property("id", 42);
        });
        pm.test("header", () => pm.response.to.have.header("content-type"));
        pm.test("cookie", () => pm.expect(pm.response.cookies.get("sid")).to.eql("abc"));
        pm.test("fails", () => pm.expect(pm.response.code).to.equal(201));
        pm.test("lodash", () => pm.expect(_.map(pm.response.json().items, "name")).to.eql(["a", "b"]));
        tests["legacy"] = responseCode.code === 200;
        "#,
    ));
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let names: Vec<_> = result
        .tests
        .iter()
        .map(|t| (t.name.as_str(), t.passed))
        .collect();
    assert_eq!(
        names,
        vec![
            ("status", true),
            ("ok", true),
            ("json", true),
            ("header", true),
            ("cookie", true),
            ("fails", false),
            ("lodash", true),
            ("legacy", true),
        ],
        "{:?}",
        result.tests
    );
    let failed = &result.tests[5];
    assert_eq!(failed.error.as_deref(), Some("expected 200 to equal 201"));
    assert_eq!(failed.line, Some(11));
}

#[test]
fn an_infinite_loop_hits_the_timeout() {
    let mut job = job(Phase::PreRequest, "while (true) {}");
    job.limits.timeout = Duration::from_millis(200);
    let started = Instant::now();
    let result = run(&job);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
    assert_eq!(result.errors[0].code, "script-timeout");
}

#[test]
fn endless_allocation_hits_the_memory_limit() {
    let mut job = job(
        Phase::PreRequest,
        "const a = []; while (true) { a.push(new Array(1e5).fill(1)); }",
    );
    job.limits.memory = 16 * 1024 * 1024;
    let result = run(&job);
    assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
    assert_eq!(result.errors[0].code, "script-memory");
}

#[test]
fn errors_carry_their_line_and_origin() {
    let result = run(&job(Phase::PreRequest, "const a = 1;\nnull.foo;\n"));
    assert_eq!(result.errors.len(), 1);
    let error = &result.errors[0];
    assert_eq!(error.code, "script-error");
    assert_eq!(error.line, Some(2));
    assert_eq!(error.origin, "collection/a.req.yaml");
    assert!(error.message.contains("TypeError"), "{}", error.message);

    let syntax = run(&job(Phase::PreRequest, "let x = ;"));
    assert_eq!(syntax.errors.len(), 1);
    assert!(
        syntax.errors[0].message.contains("SyntaxError"),
        "{:?}",
        syntax.errors
    );
}

#[test]
fn timers_and_promises_complete_before_the_result() {
    let result = run(&job(
        Phase::PostResponse,
        r#"
        setTimeout(() => pm.environment.set("late", "yes"), 20);
        pm.test("async", async () => { await Promise.resolve(); pm.expect(1).to.equal(1); });
        pm.test("done", (done) => setTimeout(() => done(), 5));
        "#,
    ));
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(result.tests.len(), 2);
    assert!(result.tests.iter().all(|t| t.passed));
    assert_eq!(result.changes[0].name, "late");
}

#[derive(Default)]
struct Recorder {
    seen: Mutex<Vec<SendRequest>>,
}

impl ScriptHost for Recorder {
    fn send(&self, request: &SendRequest) -> Result<SendResponse, String> {
        self.seen.lock().unwrap().push(request.clone());
        Ok(ScriptResponse {
            code: 201,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: r#"{"token":"abc"}"#.into(),
            ..ScriptResponse::default()
        })
    }

    fn local_library(&self, path: &str) -> Option<String> {
        (path == "lib/util").then(|| "module.exports = { twice: (x) => x * 2 };".into())
    }
}

#[test]
fn send_request_and_local_libraries_go_through_the_host() {
    let recorder = Arc::new(Recorder::default());
    let host: Arc<dyn ScriptHost> = recorder.clone();
    let result = run_once(
        &job(
            Phase::PreRequest,
            r#"
            pm.sendRequest({ url: "https://{{host}}/login", method: "POST",
              header: { "Content-Type": "application/json" },
              body: { mode: "raw", raw: JSON.stringify({ user: "u" }) } }, (err, res) => {
              pm.environment.set("token", res.json().token);
            });
            const res = await pm.sendRequest("https://{{host}}/ping");
            pm.environment.set("code", res.code);
            pm.environment.set("twice", pm.require("lib/util").twice(21));
            "#,
        ),
        &host,
    );
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let seen = recorder.seen.lock().unwrap();
    assert_eq!(seen[0].url, "https://example.test/login");
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].body.as_deref(), Some(r#"{"user":"u"}"#));
    assert_eq!(seen[1].method, "GET");
    let values: Vec<_> = result
        .changes
        .iter()
        .map(|c| (c.name.as_str(), c.value.as_deref()))
        .collect();
    assert!(values.contains(&("token", Some("abc"))));
    assert!(values.contains(&("code", Some("201"))));
    assert!(values.contains(&("twice", Some("42"))));
    assert_eq!(result.sent.len(), 2);
}

#[test]
fn bru_and_jetbrains_dialects() {
    let mut bru = job(
        Phase::PostResponse,
        r#"
        bru.setEnvVar("id", res.getBody().id);
        req.getUrl();
        test("status", () => expect(res.getStatus()).to.equal(200));
        "#,
    );
    bru.dialect = Dialect::Bru;
    let result = run(&bru);
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert!(result.tests[0].passed);
    assert_eq!(result.changes[0].value.as_deref(), Some("42"));

    let mut jb = job(
        Phase::PostResponse,
        r#"
        client.global.set("id", response.body.id);
        client.test("status", () => client.assert(response.status === 200, "bad"));
        "#,
    );
    jb.dialect = Dialect::Jetbrains;
    let result = run(&jb);
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert!(result.tests[0].passed);
    assert_eq!(result.changes[0].scope, "global");
}

#[test]
fn execution_controls_and_libraries() {
    let result = run(&job(
        Phase::PreRequest,
        r#"
        pm.execution.setNextRequest("Login");
        pm.execution.skipRequest();
        const CryptoJSLib = require("crypto-js");
        pm.variables.set("sig", CryptoJSLib.HmacSHA256("a", "k").toString());
        pm.environment.set("sig", pm.variables.get("sig"));
        pm.environment.set("b64", btoa("hi"));
        pm.environment.set("day", require("moment")("2024-01-02").format("DD/MM"));
        pm.environment.set("uuid", require("uuid").v4().length);
        "#,
    ));
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert!(result.skip);
    assert_eq!(result.next_request, Some(Some("Login".into())));
    let get = |n: &str| {
        result
            .changes
            .iter()
            .find(|c| c.name == n)
            .and_then(|c| c.value.clone())
    };
    assert_eq!(get("sig").unwrap().len(), 64);
    assert_eq!(get("b64").as_deref(), Some("aGk="));
    assert_eq!(get("day").as_deref(), Some("02/01"));
    assert_eq!(get("uuid").as_deref(), Some("36"));
}

/// Bibliothèques dont les dépendances sont imposées par `resolutions` (`package.json`).
#[test]
fn html_csv_and_uuid_libraries_work_in_the_engine() {
    let result = run(&job(
        Phase::PreRequest,
        r#"
        const set = (n, v) => pm.environment.set(n, String(v));
        const $ = require("cheerio").load("<ul><li class=a>un<li data-n='2'>deux &amp; <b>trois</b></ul>");
        set("item", $("ul > li:not(.a)[data-n='2']").text());
        set("count", $("li:has(b), li:first-child").length);
        const parse = require("csv-parse/lib/sync");
        set("csv", JSON.stringify(parse('a,b\n1,"x, y"', { columns: true })));
        set("proto", Object.getPrototypeOf(parse("__proto__\nx", { columns: true })[0]) === Object.prototype);
        const uuid = require("uuid");
        set("v5", uuid.v5("a", uuid.v5.DNS));
        set("v4", uuid.validate(uuid.v4()) && uuid.v4() !== uuid.v4());
        "#,
    ));
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let get = |n: &str| {
        let change = result.changes.iter().find(|c| c.name == n);
        change.and_then(|c| c.value.clone()).unwrap_or_default()
    };
    assert_eq!(get("item"), "deux & trois");
    assert_eq!(get("count"), "2");
    assert_eq!(get("csv"), r#"[{"a":"1","b":"x, y"}]"#);
    assert_eq!(get("proto"), "true");
    assert_eq!(get("v5"), "4f3f2898-69e3-5a0d-820a-c4e87987dbce");
    assert_eq!(get("v4"), "true");
}

#[test]
fn the_pool_runs_jobs_on_workers() {
    let pool = ScriptPool::new(Some(2));
    let host: Arc<dyn ScriptHost> = Arc::new(NoHost);
    let results: Vec<_> = (0..4)
        .map(|i| {
            pool.run(
                job(Phase::PreRequest, &format!("pm.environment.set('i', {i})")),
                host.clone(),
            )
        })
        .collect();
    for (i, result) in results.iter().enumerate() {
        assert_eq!(result.changes[0].value, Some(i.to_string()));
    }
}

#[test]
fn lint_reports_the_edited_line() {
    assert!(lint("const a = 1;\nreturn a;", Dialect::Pm).is_empty());
    for (code, line) in [("const a = ;", 1), ("let b = 1;\nconst a = ;", 2)] {
        let diagnostics = lint(code, Dialect::Pm);
        assert_eq!(diagnostics[0].line, Some(line), "{code}");
    }
}

#[test]
fn visualizer_set_keeps_the_template_and_its_data() {
    let result = run(&job(
        Phase::PostResponse,
        r#"pm.visualizer.set("<p>{{name}}</p>", { name: "Ada", items: [1, 2] });
        pm.test("ok", () => {});"#,
    ));
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let visualizer = result.visualizer.unwrap();
    assert_eq!(visualizer.template, "<p>{{name}}</p>");
    assert_eq!(visualizer.data["name"], "Ada");
    assert_eq!(visualizer.data["items"], serde_json::json!([1, 2]));
    let cleared = run(&job(
        Phase::PostResponse,
        "pm.visualizer.set('<p>x</p>', {}); pm.visualizer.clear();",
    ));
    assert!(cleared.visualizer.is_none());
}
