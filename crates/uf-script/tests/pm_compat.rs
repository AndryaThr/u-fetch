//! Suite `pm-compat` (plan 26) : scripts Postman réels et résultats attendus
//! (`tests/pm-compat/cases/*.yaml`). Échoue sous le seuil de réussite ; les
//! écarts connus sont listés dans `tests/pm-compat/KNOWN.md`.
//!
//! Un fichier contient `cases:`, une liste de cas :
//! ```yaml
//! - name: …
//!   phase: prerequest | test        # défaut : test
//!   dialect: pm | insomnia | bru | jetbrains
//!   variables: { environment: { k: v }, collection: …, global: …, data: … }
//!   request: { method, url, headers: { k: v }, body }
//!   response: { code, headers: { k: v }, body }
//!   script: |
//!     …
//!   expected:
//!     tests: { "nom du test": pass | fail | skip }
//!     variables: { "environment.k": v, "global.k": "<unset>" }
//!     logs: [ "…" ]
//!     request: { method, url, headers: { k: v }, body }
//!     next: "Nom" | "<stop>"
//!     skip: true
//!     error: true                 # le script lève une erreur
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;

use uf_model::node::{Map, Node};
use uf_script::*;

/// Seuil de la phase P2 (objectif 99 % en P6).
const THRESHOLD: f64 = 0.99;

const UNSET: &str = "<unset>";

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pm-compat/cases")
}

fn text(node: Option<&Node>) -> Option<String> {
    match node? {
        Node::Scalar(s) => Some(s.text.clone()),
        _ => None,
    }
}

fn map(node: Option<&Node>) -> Vec<(String, String)> {
    match node {
        Some(Node::Map(m)) => {
            m.0.iter()
                .map(|(k, v)| (k.clone(), text(Some(v)).unwrap_or_default()))
                .collect()
        }
        _ => Vec::new(),
    }
}

fn as_map(node: Option<&Node>) -> Map {
    match node {
        Some(Node::Map(m)) => m.clone(),
        _ => Map::new(),
    }
}

fn default_response() -> ScriptResponse {
    ScriptResponse {
        code: 200,
        status: "OK".into(),
        headers: vec![
            ("Content-Type".into(), "application/json; charset=utf-8".into()),
            ("X-Request-Id".into(), "abc".into()),
            ("Set-Cookie".into(), "session=s1; Path=/; HttpOnly".into()),
        ],
        body: r#"{"id":1,"name":"Widget","price":9.5,"tags":["a","b"],"nested":{"deep":{"value":true}},"items":[{"id":1,"qty":2},{"id":2,"qty":5}]}"#.into(),
        response_time: 42.0,
        response_size: 120,
        body_base64: None,
    }
}

fn request(spec: &Map, phase: Phase) -> ScriptRequest {
    let mut request = ScriptRequest {
        id: Some("req-1".into()),
        name: Some("Get product".into()),
        url: "https://api.test/products/1?x=1".into(),
        method: "GET".into(),
        header: vec![ScriptPair {
            key: "Accept".into(),
            value: "application/json".into(),
            disabled: false,
        }],
        body: None,
    };
    let _ = phase;
    if let Some(method) = text(spec.get("method")) {
        request.method = method;
    }
    if let Some(url) = text(spec.get("url")) {
        request.url = url;
    }
    if spec.get("headers").is_some() {
        request.header = map(spec.get("headers"))
            .into_iter()
            .map(|(key, value)| ScriptPair {
                key,
                value,
                disabled: false,
            })
            .collect();
    }
    if let Some(body) = text(spec.get("body")) {
        request.body = Some(ScriptBody {
            mode: Some("raw".into()),
            raw: Some(body),
            ..ScriptBody::default()
        });
    }
    if spec.get("urlencoded").is_some() {
        request.body = Some(ScriptBody {
            mode: Some("urlencoded".into()),
            urlencoded: map(spec.get("urlencoded"))
                .into_iter()
                .map(|(key, value)| ScriptPair {
                    key,
                    value,
                    disabled: false,
                })
                .collect(),
            ..ScriptBody::default()
        });
    }
    request
}

fn response(spec: &Map) -> ScriptResponse {
    let mut response = default_response();
    if let Some(code) = text(spec.get("code")) {
        response.code = code.parse().expect("code");
        response.status = String::new();
    }
    if let Some(status) = text(spec.get("status")) {
        response.status = status;
    }
    if spec.get("headers").is_some() {
        response.headers = map(spec.get("headers"));
    }
    if let Some(body) = text(spec.get("body")) {
        response.response_size = body.len() as u64;
        response.body = body;
    }
    response
}

struct Case {
    file: String,
    name: String,
    job: ScriptJob,
    expected: Map,
}

fn load_cases() -> Vec<Case> {
    let mut files: Vec<_> = std::fs::read_dir(cases_dir())
        .expect("tests/pm-compat/cases")
        .map(|e| e.expect("entrée").path())
        .filter(|p| p.extension().is_some_and(|e| e == "yaml"))
        .collect();
    files.sort();
    let mut cases = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).expect("lecture");
        let doc =
            uf_store::yaml::parse(&source).unwrap_or_else(|e| panic!("{}: {e:?}", file.display()));
        let Node::Map(root) = doc.root else {
            panic!("{}: racine", file.display())
        };
        let Some(Node::Seq(list)) = root.get("cases") else {
            panic!("{}: cases", file.display())
        };
        for item in list {
            let Node::Map(case) = item else { panic!("cas") };
            let name = text(case.get("name")).expect("name");
            let phase = match text(case.get("phase")).as_deref() {
                Some("prerequest") => Phase::PreRequest,
                _ => Phase::PostResponse,
            };
            let variables = as_map(case.get("variables"));
            let context = ScriptContext {
                variables: Scopes {
                    local: Vec::new(),
                    data: map(variables.get("data")),
                    environment: map(variables.get("environment")),
                    collection: map(variables.get("collection")),
                    global: map(variables.get("global")),
                },
                environment_name: Some("Test env".into()),
                request: request(&as_map(case.get("request")), phase),
                response: (phase == Phase::PostResponse)
                    .then(|| response(&as_map(case.get("response")))),
                cookies: vec![ScriptCookie {
                    name: "session".into(),
                    value: "s1".into(),
                    domain: Some("api.test".into()),
                    path: Some("/".into()),
                }],
                info: ScriptInfo {
                    iteration: 0,
                    iteration_count: 1,
                    request_name: Some("Get product".into()),
                    request_id: Some("req-1".into()),
                    location: vec!["Shop".into(), "Get product".into()],
                },
                steps: Default::default(),
                realtime: Default::default(),
            };
            let job = ScriptJob {
                phase,
                dialect: Dialect::parse(text(case.get("dialect")).as_deref()),
                sources: vec![ScriptSource {
                    origin: "case".into(),
                    code: text(case.get("script")).expect("script"),
                }],
                context,
                limits: Limits::default(),
            };
            cases.push(Case {
                file: file.file_name().unwrap().to_string_lossy().into_owned(),
                name,
                job,
                expected: as_map(case.get("expected")),
            });
        }
    }
    cases
}

/// Hôte de test : `pm.sendRequest` répond en écho, bibliothèque locale `lib/math`.
struct EchoHost;

impl ScriptHost for EchoHost {
    fn send(&self, request: &SendRequest) -> Result<SendResponse, String> {
        if request.url.contains("unreachable") {
            return Err("connect ECONNREFUSED".into());
        }
        let echo = serde_json::json!({
            "method": request.method,
            "url": request.url,
            "headers": request.headers.iter().map(|(k, v)| (k.to_lowercase(), serde_json::Value::from(v.clone()))).collect::<serde_json::Map<_, _>>(),
            "body": request.body,
        });
        Ok(ScriptResponse {
            code: 200,
            status: "OK".into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: echo.to_string(),
            response_time: 1.0,
            ..ScriptResponse::default()
        })
    }

    fn local_library(&self, path: &str) -> Option<String> {
        (path == "lib/math").then(|| "module.exports = { add: (a, b) => a + b };".into())
    }
}

/// Différences entre le résultat et l'attendu (vide : cas réussi).
fn check(case: &Case, result: &ScriptResult) -> Vec<String> {
    let mut problems = Vec::new();
    let expected = &case.expected;
    let wants_error = text(expected.get("error")).as_deref() == Some("true");
    if wants_error != !result.errors.is_empty() {
        problems.push(format!("errors: {:?}", result.errors));
    }
    for (name, outcome) in map(expected.get("tests")) {
        match result.tests.iter().find(|t| t.name == name) {
            None => problems.push(format!("test absent: {name}")),
            Some(t) => {
                let actual = if t.skipped {
                    "skip"
                } else if t.passed {
                    "pass"
                } else {
                    "fail"
                };
                if actual != outcome {
                    problems.push(format!(
                        "test {name}: {actual} ({:?}), attendu {outcome}",
                        t.error
                    ));
                }
            }
        }
    }
    if let Some(Node::Map(tests)) = expected.get("tests")
        && tests.0.len() != result.tests.len()
    {
        problems.push(format!(
            "{} tests, attendu {}",
            result.tests.len(),
            tests.0.len()
        ));
    }
    for (key, value) in map(expected.get("variables")) {
        let (scope, name) = key.split_once('.').expect("scope.nom");
        let mut scopes = case.job.context.variables.clone();
        scopes.apply(&result.changes);
        let list = match scope {
            "environment" => &scopes.environment,
            "collection" => &scopes.collection,
            "global" => &scopes.global,
            _ => panic!("portée {scope}"),
        };
        let actual = list
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str());
        let wanted = (value != UNSET).then_some(value.as_str());
        if actual != wanted {
            problems.push(format!("{key}: {actual:?}, attendu {wanted:?}"));
        }
    }
    if let Some(Node::Seq(logs)) = expected.get("logs") {
        let wanted: Vec<String> = logs.iter().filter_map(|l| text(Some(l))).collect();
        let actual: Vec<&str> = result.logs.iter().map(|l| l.message.as_str()).collect();
        if actual != wanted {
            problems.push(format!("logs: {actual:?}, attendu {wanted:?}"));
        }
    }
    if let Some(Node::Map(spec)) = expected.get("request") {
        match &result.request {
            None => problems.push("requête absente".into()),
            Some(request) => {
                if let Some(method) = text(spec.get("method"))
                    && request.method != method
                {
                    problems.push(format!("méthode {}, attendu {method}", request.method));
                }
                if let Some(url) = text(spec.get("url"))
                    && request.url != url
                {
                    problems.push(format!("url {}, attendu {url}", request.url));
                }
                if spec.get("headers").is_some() {
                    let actual: Vec<(String, String)> = request
                        .header
                        .iter()
                        .filter(|h| !h.disabled)
                        .map(|h| (h.key.clone(), h.value.clone()))
                        .collect();
                    let wanted = map(spec.get("headers"));
                    if actual != wanted {
                        problems.push(format!("headers {actual:?}, attendu {wanted:?}"));
                    }
                }
                if let Some(body) = text(spec.get("body")) {
                    let actual = request.body.as_ref().and_then(|b| b.raw.clone());
                    if actual.as_deref() != Some(body.as_str()) {
                        problems.push(format!("body {actual:?}, attendu {body:?}"));
                    }
                }
            }
        }
    }
    if let Some(next) = text(expected.get("next")) {
        let wanted = if next == "<stop>" {
            Some(None)
        } else {
            Some(Some(next))
        };
        if result.next_request != wanted {
            problems.push(format!(
                "next {:?}, attendu {wanted:?}",
                result.next_request
            ));
        }
    }
    if text(expected.get("skip")).as_deref() == Some("true") && !result.skip {
        problems.push("skipRequest attendu".into());
    }
    problems
}

#[test]
fn pm_compat() {
    let cases = load_cases();
    assert!(!cases.is_empty());
    let host: Arc<dyn ScriptHost> = Arc::new(EchoHost);
    let pool = ScriptPool::new(None);
    let mut failures = Vec::new();
    for case in &cases {
        let result = pool.run(case.job.clone(), host.clone());
        let problems = check(case, &result);
        if !problems.is_empty() {
            failures.push(format!(
                "{} / {} : {}",
                case.file,
                case.name,
                problems.join(" ; ")
            ));
        }
    }
    let rate = 1.0 - failures.len() as f64 / cases.len() as f64;
    println!(
        "pm-compat : {}/{} ({:.1} %)",
        cases.len() - failures.len(),
        cases.len(),
        rate * 100.0
    );
    for failure in &failures {
        println!("  ÉCHEC {failure}");
    }
    assert!(
        rate >= THRESHOLD,
        "pm-compat {:.1} % < {:.0} %\n{}",
        rate * 100.0,
        THRESHOLD * 100.0,
        failures.join("\n")
    );
}
