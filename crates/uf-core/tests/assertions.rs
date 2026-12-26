//! Assertions générées et validation `expect:` (plan 27).

use std::sync::Arc;

use uf_core::assertion::{self, AssertionKind};
use uf_core::exec::{Header, ResponseMeta, Timings};
use uf_core::script::*;
use uf_model::expect::Expect;
use uf_model::node::Node;
use uf_model::record::Named;
use uf_model::record::{FromNode, ToNode};

fn response_job(code: &str, body: &str) -> ScriptJob {
    ScriptJob {
        phase: Phase::PostResponse,
        dialect: Dialect::Pm,
        sources: vec![ScriptSource {
            origin: "collection/get.req.yaml".into(),
            code: code.into(),
        }],
        context: ScriptContext {
            response: Some(ScriptResponse {
                code: 200,
                status: "OK".into(),
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: body.into(),
                ..ScriptResponse::default()
            }),
            ..ScriptContext::default()
        },
        limits: Limits::default(),
    }
}

#[test]
fn one_click_assertion_passes_on_the_response_and_fails_when_the_value_changes() {
    let original = r#"{"user":{"id":42,"name":"Ada","tags":["a","b"]}}"#;
    let generated = assertion::generate(
        "$.user.id",
        AssertionKind::Equal,
        Some(&serde_json::Value::from(42)),
    );
    assert!(generated.starts_with("pm.test("));
    assert!(generated.contains("pm.expect(pm.response.json().user.id).to.eql(42)"));
    let host: Arc<dyn ScriptHost> = Arc::new(NoHost);

    let original_result = run_once(&response_job(&generated, original), &host);
    assert!(
        original_result.errors.is_empty(),
        "{:?}",
        original_result.errors
    );
    assert_eq!(original_result.tests.len(), 1);
    assert!(
        original_result.tests[0].passed,
        "{:?}",
        original_result.tests
    );

    let changed = r#"{"user":{"id":43,"name":"Ada","tags":["a","b"]}}"#;
    let changed_result = run_once(&response_job(&generated, changed), &host);
    assert!(
        !changed_result.tests[0].passed,
        "l'assertion doit échouer si la valeur change"
    );
}

#[test]
fn generated_assertions_cover_each_kind_and_append_to_post_response() {
    let body = r#"{"name":"Widget","items":[1,2],"nothing":null}"#;
    let host: Arc<dyn ScriptHost> = Arc::new(NoHost);
    let kinds = [
        (AssertionKind::Type, serde_json::json!("string"), "$.name"),
        (AssertionKind::Exists, serde_json::Value::Null, "$.items"),
        (AssertionKind::Regex, serde_json::json!("^Wid"), "$.name"),
        (AssertionKind::Length, serde_json::json!(2), "$.items"),
    ];
    for (kind, value, path) in kinds {
        let generated = assertion::generate(path, kind, Some(&value));
        let result = run_once(&response_job(&generated, body), &host);
        assert!(result.errors.is_empty(), "{kind:?}: {:?}", result.errors);
        assert!(result.tests[0].passed, "{kind:?}: {:?}", result.tests);
    }

    let mut scripts: Option<uf_model::collection::Scripts> = None;
    assertion::append(&mut scripts, "first");
    assertion::append(&mut scripts, "second");
    let scripts = scripts.unwrap();
    assert_eq!(scripts.post_response.as_deref(), Some("first\nsecond"));
}

#[test]
fn expect_validation_reports_status_headers_and_deadline() {
    let meta = ResponseMeta {
        status: 201,
        reason: "Created".into(),
        version: "HTTP/1.1".into(),
        headers: vec![Header::new("Content-Type", "application/json")],
        size: 2.0,
        timings: Timings {
            total: 42.0,
            ..Timings::default()
        },
        remote_ip: None,
        url: "http://example.test".into(),
        redirects: 0,
        on_disk: false,
        compressed_size: None,
        set_cookies: Vec::new(),
        tls_unverified: false,
        llm: None,
        ..ResponseMeta::default()
    };
    let expect = Expect {
        status: vec![200, 201],
        headers: Named(vec![("content-type".into(), "application/json".into())]),
        max_time_ms: Some(50.0),
        schema: None,
        extra: Default::default(),
    };
    let tests = assertion::validate_expect(&expect, &meta, b"{}");
    assert_eq!(tests.len(), 3);
    assert!(tests.iter().all(|test| test.passed), "{tests:?}");

    let failing = Expect {
        status: vec![200],
        headers: Named(vec![("X-Missing".into(), "yes".into())]),
        max_time_ms: Some(10.0),
        schema: None,
        extra: Default::default(),
    };
    let tests = assertion::validate_expect(&failing, &meta, b"{}");
    assert_eq!(tests.len(), 3);
    assert!(tests.iter().all(|test| !test.passed));
    assert!(tests[0].error.as_deref().unwrap().contains("200"));
}

#[test]
fn expect_roundtrips_through_the_canonical_yaml() {
    let text = "expect:\n  status: [200, 201]\n  headers:\n    Content-Type: application/json\n  maxTimeMs: 500\n";
    let Node::Map(mut map) = uf_store::yaml::parse(text).unwrap().root else {
        panic!("mapping attendu")
    };
    let node = map.take("expect").unwrap();
    let expect = Expect::from_node(node.clone(), "expect").unwrap();
    assert_eq!(expect.status, vec![200, 201]);
    assert_eq!(expect.headers.0[0].0, "Content-Type");
    assert_eq!(expect.max_time_ms, Some(500.0));
    assert_eq!(
        Expect::from_node(expect.to_node(), "expect").unwrap(),
        expect
    );
}
