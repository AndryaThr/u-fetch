//! `ufetch` contre le backend de test : envois, collections, automatisations,
//! codes de sortie et sorties machine.

mod common;

use common::Cli;
use uf_testkit::TestServer;

/// Collection avec une requête qui passe, une qui échoue et un environnement.
fn shop(cli: &Cli, url: &str) {
    cli.write("shop/ufetch.yaml", "format: 1\nid: SHOP\nname: Shop\n");
    cli.write(
        "shop/collection/_folder.yaml",
        &format!("format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {url}\n"),
    );
    cli.write(
        "shop/collection/good/_folder.yaml",
        "format: 1\nid: GOOD\nname: Good\n",
    );
    cli.write(
        "shop/collection/good/echo.req.yaml",
        concat!(
            "format: 1\nid: R1\nname: Echo\nmethod: GET\n",
            "url: \"{{baseUrl}}/anything?who={{who}}\"\nexpect:\n  status:\n    - 200\n",
        ),
    );
    cli.write(
        "shop/collection/bad.req.yaml",
        concat!(
            "format: 1\nid: R2\nname: Bad\nmethod: GET\nurl: \"{{baseUrl}}/status/500\"\n",
            "expect:\n  status:\n    - 200\n",
        ),
    );
    cli.write(
        "shop/environments/staging.yaml",
        concat!(
            "format: 1\nid: E1\nname: staging\nvariables:\n  - name: who\n    value: staging\n",
            "  - name: uf-cli-test-key\n    secret: true\n",
        ),
    );
}

#[test]
fn send_prints_the_body_and_reports_failures() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    let sent = cli
        .run(&["send", "good/echo", "-c", "shop", "-e", "staging"])
        .expect(0);
    assert_eq!(
        sent.json()["query"]["who"],
        "staging",
        "seul le corps est sur stdout"
    );
    assert!(sent.err.contains("200 OK"), "{sent:#?}");

    let words = [
        "send",
        "R1",
        "-c",
        "shop",
        "--env-var",
        "who=cli",
        "-H",
        "X-Test: yes",
    ];
    let sent = cli
        .run(&[&words[..], &["--output-format", "json"]].concat())
        .expect(0);
    let result = sent.json();
    assert_eq!(result["response"]["status"], 200);
    let body: serde_json::Value = serde_json::from_str(result["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["query"]["who"], "cli");
    assert_eq!(body["headers"]["x-test"], "yes");

    let failed = cli.run(&["send", "Bad", "-c", "shop"]).expect(1);
    assert!(failed.err.contains('✗'), "{failed:#?}");
    let unknown = cli.run(&["send", "good/ecoh", "-c", "shop"]).expect(1);
    assert!(unknown.err.contains("good/echo"), "{unknown:#?}");
    // Un secret sans valeur, demandé par la requête, arrête l'envoi.
    let words = ["send", "good/echo", "-c", "shop", "-e", "staging"];
    let missing = cli.run(&[&words[..], &["-H", "X-Key: {{uf-cli-test-key}}"]].concat());
    let missing = missing.expect(1);
    assert!(missing.err.contains("uf-cli-test-key"), "{missing:#?}");
}

#[test]
fn run_sends_the_target_only_and_writes_reports() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    let who = ["--env-var", "who=me"];
    let good = cli
        .run(&[&["run", "shop/collection/good"], &who[..]].concat())
        .expect(0);
    assert!(
        good.out.contains("Echo") && !good.out.contains("Bad"),
        "{good:#?}"
    );
    cli.write("data.csv", "who\nana\nbob\n");
    let words = [
        "run",
        "shop/collection/good",
        "-d",
        "data.csv",
        "--output-format",
        "json",
    ];
    let report = cli.run(&words).expect(0).json();
    assert_eq!(
        report["summary"]["passed"], 2,
        "une itération par ligne : {report}"
    );

    let words = [
        "run",
        "shop",
        "--reporters",
        "cli",
        "--reporter-junit-export",
        "out/junit.xml",
    ];
    let all = cli.run(&[&words[..], &who[..]].concat()).expect(1);
    assert!(all.out.contains("Bad"), "{all:#?}");
    assert!(cli.read("out/junit.xml").contains("<testsuite"));

    let words = ["run", "shop", "--output-format", "jsonl"];
    let lines = cli.run(&[&words[..], &who[..]].concat()).expect(1);
    let events: Vec<serde_json::Value> = lines
        .out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(events.len() >= 4, "{events:#?}");

    let french = cli
        .run(&[&["run", "shop", "--lang", "fr"], &who[..]].concat())
        .expect(1);
    assert!(french.out.contains("réussies"), "{french:#?}");
}

#[test]
fn a_snapshot_that_differs_fails_the_run() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    let golden = "shop/collection/good/echo.snapshots/golden.yaml";
    cli.write(
        golden,
        concat!(
            "format: 1\nid: S1\nname: golden\nresponse:\n  status: 200\n",
            "  body: '{\"query\":{\"who\":\"before\"}}'\nignore:\n",
            "  - $.headers\n  - $.url\n",
        ),
    );
    let words = ["run", "shop/collection/good", "--env-var", "who=now"];
    cli.run(&words).expect(1);
    assert!(cli.read(golden).contains("before"), "la référence reste");
    cli.run(&[&words[..], &["--update-snapshots"]].concat())
        .expect(0);
    assert!(cli.read(golden).contains("now"));
    cli.run(&words).expect(0);
}

#[test]
fn scripts_need_a_permission() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    cli.write(
        "shop/collection/good/echo.req.yaml",
        concat!(
            "format: 1\nid: R1\nname: Echo\nmethod: GET\nurl: \"{{baseUrl}}/anything\"\n",
            "scripts:\n  postResponse: |\n    pm.environment.set(\"made\", \"by-script\");\n",
            "    pm.test(\"script\", () => pm.response.to.have.status(200));\n",
        ),
    );
    let target = "shop/collection/good";
    cli.run(&["run", target]).expect(1);
    let words = [
        "run",
        target,
        "--trust",
        "-e",
        "staging",
        "--export-environment",
        "env.json",
    ];
    cli.run(&words).expect(0);
    let exported: serde_json::Value = serde_json::from_str(&cli.read("env.json")).unwrap();
    let values = exported["values"].as_array().unwrap();
    let find = |key: &str| values.iter().find(|v| v["key"] == key).map(|v| &v["value"]);
    assert_eq!(find("made").unwrap(), "by-script");
    assert_eq!(find("who").unwrap(), "staging");
    // L'autorisation peut durer.
    cli.run(&["collections", "add", "shop"]).expect(0);
    cli.run(&["run", target]).expect(1);
    cli.run(&["collections", "trust", "shop"]).expect(0);
    cli.run(&["run", "Shop/collection/good"]).expect(0);
}

#[test]
fn a_postman_collection_runs_without_being_converted() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    let collection = serde_json::json!({
        "info": {
            "name": "Catalog",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json",
        },
        "item": [{
            "name": "Echo",
            "request": { "method": "GET", "url": "{{baseUrl}}/anything?who={{who}}" },
            "event": [{ "listen": "test", "script": { "exec": [
                "pm.test('who', () => pm.expect(pm.response.json().query.who).to.eql('newman'))",
            ] } }],
        }],
    });
    cli.write("catalog.json", &collection.to_string());
    let environment = serde_json::json!({
        "name": "Local",
        "_postman_variable_scope": "environment",
        "values": [
            { "key": "baseUrl", "value": server.url(), "enabled": true },
            { "key": "who", "value": "newman", "enabled": true },
        ],
    });
    cli.write("local.json", &environment.to_string());
    let words = ["run", "catalog.json", "-e", "local.json"];
    cli.run(&words).expect(1);
    let ran = cli.run(&[&words[..], &["--trust"]].concat()).expect(0);
    assert!(ran.out.contains("Echo"), "{ran:#?}");
    let left: Vec<_> = std::fs::read_dir(cli.work()).unwrap().collect();
    assert_eq!(left.len(), 2, "aucun fichier laissé : {left:?}");
}

/// Une enveloppe SOAP écrite à la main dans Postman reste une requête XML ordinaire.
#[test]
fn a_raw_soap_request_of_postman_executes_once_imported() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    let corpus = "../../crates/uf-convert/tests/corpus/postman/catalogue.postman_collection.json";
    let mut collection: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(corpus).unwrap()).unwrap();
    let items = collection["item"].as_array_mut().unwrap();
    items.retain(|item| item["request"]["url"] == "{{baseUrl}}/soap");
    assert_eq!(items.len(), 1);
    // Le corps du corpus est vide : une opération que le serveur connaît.
    let raw = items[0]["request"]["body"]["raw"].as_str().unwrap();
    let product = "<soap:Body><GetProductRequest xmlns=\"urn:catalog\"><id>2</id></GetProductRequest></soap:Body>";
    let raw = raw.replace("<soap:Body/>", product);
    items[0]["request"]["body"]["raw"] = raw.into();
    items[0]["event"] = serde_json::json!([{ "listen": "test", "script": { "exec": [
        "pm.test('soap', () => {",
        "  pm.response.to.have.status(200);",
        "  pm.expect(pm.response.text()).to.include('GetProductResponse');",
        "})",
    ] } }]);
    collection["variable"] = serde_json::json!([{ "key": "baseUrl", "value": server.url() }]);
    cli.write("soap.json", &collection.to_string());
    let args = ["run", "soap.json", "--trust", "--output-format", "json"];
    let ran = cli.run(&args).expect(0);
    assert_eq!(ran.json()["summary"]["tests"], 1, "{ran:#?}");
}

const PAGES: &str = "format: 1
id: A1
name: Export
inputs:
  - name: size
    default: \"50\"
steps:
  - id: login
    http: { method: POST, url: \"{{baseUrl}}/auth/login\", body: { type: json, content: '{\"username\":\"demo\",\"password\":\"demo\"}' } }
    extract: { token: { from: body, path: $.token, secret: true } }
  - id: products
    http: { method: GET, url: \"{{baseUrl}}/products?size={{inputs.size}}\", headers: [{ name: Authorization, value: \"Bearer {{steps.login.token}}\" }] }
    paginate: { type: page, param: page, start: 1, maxPages: 4 }
    delayMs: 300
    collect: $.items[*]
outputs:
  - { from: steps.products.collected, file: exports/products.jsonl }
";

#[test]
fn an_automation_runs_and_writes_its_output() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    cli.write("shop/automations/export.auto.yaml", PAGES);
    let words = [
        "run",
        "shop/automations/export.auto.yaml",
        "--input",
        "size=10",
    ];
    let ran = cli.run(&[&words[..], &["--output", "products.csv"]].concat());
    let ran = ran.expect(0);
    assert!(ran.out.contains("products.csv"), "{ran:#?}");
    assert_eq!(
        cli.read("products.csv").lines().count(),
        41,
        "4 pages de 10 et l'en-tête"
    );
    let refused = cli.run(&[&words[..], &["-n", "2"]].concat()).expect(2);
    assert!(refused.err.contains("--iterations"), "{refused:#?}");
    let refused = cli.run(&["run", "shop", "--resume"]).expect(2);
    assert!(refused.err.contains("--resume"), "{refused:#?}");
}

/// Ctrl+C sur le processus lancé (Unix) : rapport, code 130, puis reprise.
#[cfg(unix)]
#[test]
fn ctrl_c_stops_an_automation_that_can_resume() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    cli.write("shop/automations/export.auto.yaml", PAGES);
    let words = [
        "run",
        "shop/automations/export.auto.yaml",
        "--input",
        "size=10",
    ];
    let child = cli
        .command(&words)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(700));
    let pid = child.id().to_string();
    let killed = std::process::Command::new("kill")
        .args(["-INT", &pid])
        .status()
        .unwrap();
    assert!(killed.success());
    let start = Instant::now();
    let stopped = common::Ran::from(child.wait_with_output().unwrap()).expect(130);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(stopped.err.contains("--resume"), "{stopped:#?}");
    cli.run(&[&words[..], &["--resume"]].concat()).expect(0);
    let lines = cli.read("shop/exports/products.jsonl");
    let ids: std::collections::BTreeSet<&str> = lines.lines().collect();
    assert_eq!(
        (lines.lines().count(), ids.len()),
        (40, 40),
        "ni trou ni doublon"
    );
}

/// Requêtes reçues par le serveur : méthode, chemin, query, en-têtes utiles, body.
fn received(server: &TestServer) -> Vec<serde_json::Value> {
    let log = server.admin("GET", "/log?path=/anything/*", None).unwrap();
    let log: serde_json::Value = serde_json::from_str(&log.body).unwrap();
    log["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let headers = &entry["headers"];
            serde_json::json!([
                entry["method"],
                entry["path"],
                entry["query"],
                headers["authorization"],
                headers["x-nonce"],
                entry["body"],
            ])
        })
        .collect()
}

/// Un `.http` de JetBrains, scripts compris, envoie les requêtes attendues ;
/// converti en Postman, il envoie les mêmes et passe les mêmes tests.
#[test]
fn a_jetbrains_http_file_runs_and_survives_conversion() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    cli.write(
        "api.http",
        concat!(
            "### Login\n",
            "< {% request.variables.set(\"nonce\", \"n-1\") %}\n",
            "POST {{host}}/anything/login\n",
            "Content-Type: application/json\n",
            "X-Nonce: {{nonce}}\n\n",
            "{\"user\": \"{{user}}\"}\n\n",
            "> {%\n",
            "  client.test(\"logged in\", function () {\n",
            "    client.assert(response.status === 200, \"status\");\n",
            "  });\n",
            "  client.global.set(\"token\", \"t-\" + response.body.method);\n",
            "%}\n\n",
            "### Me\n",
            "GET {{host}}/anything/me?full=1\n",
            "Authorization: Bearer {{token}}\n\n",
            "> {%\n",
            "  client.test(\"me\", function () {\n",
            "    client.assert(response.body.query.full === \"1\");\n",
            "  });\n",
            "%}\n",
        ),
    );
    let env = serde_json::json!({ "dev": { "host": server.url(), "user": "ana" } });
    cli.write("http-client.env.json", &env.to_string());

    let run = |target: &str, environment: &str| {
        server.admin("DELETE", "/log", None).unwrap();
        let words = [
            "run",
            target,
            "-e",
            environment,
            "--trust",
            "--output-format",
            "json",
        ];
        let report = cli.run(&words).expect(0).json();
        (report["summary"].clone(), received(&server))
    };
    let (summary, sent) = run("api.http", "dev");
    assert_eq!(
        sent,
        [
            serde_json::json!([
                "POST",
                "/anything/login",
                {},
                null,
                "n-1",
                "{\"user\": \"ana\"}"
            ]),
            serde_json::json!(["GET", "/anything/me", {"full": "1"}, "Bearer t-POST", null, ""]),
        ]
    );

    let words = [
        "convert",
        "api.http",
        "--format",
        "postman",
        "-o",
        "out/api.json",
        "--strict",
    ];
    cli.run(&words).expect(0);
    let environment = std::fs::read_dir(cli.work().join("out"))
        .unwrap()
        .flatten()
        .map(|entry| entry.path().display().to_string())
        .find(|path| path.contains("environment"))
        .expect("environnement exporté");
    let (converted, again) = run("out/api.json", &environment);
    assert_eq!(again, sent);
    for count in ["requests", "passed", "failed", "tests", "failedTests"] {
        assert_eq!(converted[count], summary[count], "{summary} / {converted}");
    }
}

/// `run --watch` : exécution initiale, relance sur modification, arrêt propre.
/// Ctrl+C (code 130) est vérifié sous Unix ; sous Windows le test tue le
/// processus après les relances (le gestionnaire Ctrl+C est celui du CLI).
#[test]
fn watch_reruns_on_change_and_stops() {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    fn received(server: &TestServer) -> usize {
        let log = server.admin("GET", "/log?path=/anything", None).unwrap();
        let value: serde_json::Value = serde_json::from_str(&log.body).unwrap();
        value["entries"].as_array().unwrap().len()
    }

    fn wait_for(server: &TestServer, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while received(server) < count {
            assert!(Instant::now() < deadline, "exécution watch attendue");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    let mut child = cli
        .command(&[
            "run",
            "shop/collection/good",
            "--watch",
            "--env-var",
            "who=me",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let out_thread = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        text
    });
    let err_thread = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = err.read_to_string(&mut text);
        text
    });

    wait_for(&server, 1);
    let path = "shop/collection/good/echo.req.yaml";
    let current = cli.read(path);
    cli.write(path, &format!("{current}# relance watch\n"));
    wait_for(&server, 2);
    // Une seule relance par modification : le backend ne voit rien de plus.
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(received(&server), 2, "aucune relance surnuméraire");

    #[cfg(unix)]
    {
        let killed = std::process::Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(killed.success());
    }
    #[cfg(not(unix))]
    child.kill().unwrap();
    let status = child.wait().unwrap();
    #[cfg(unix)]
    assert_eq!(status.code(), Some(130));
    #[cfg(not(unix))]
    assert!(!status.success());
    let out = out_thread.join().unwrap();
    let err = err_thread.join().unwrap();
    assert!(
        out.contains("requests") && out.matches("requests").count() >= 2,
        "un bilan par exécution : {out:?} / {err:?}"
    );
    assert!(!err.contains("panicked"), "{err:?}");
    // Après la fin du processus, plus aucune requête.
    let last = received(&server);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(received(&server), last, "aucune exécution orpheline");
}

/// Une session temps réel s'exécute sans interface : messages d'ouverture, scripts,
/// condition de fin, puis les messages reçus sur stdout (plan 41).
#[test]
fn a_realtime_session_is_sent_and_run() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    shop(&cli, server.url());
    let ws = server.url().replacen("http", "ws", 1);
    cli.write(
        "shop/collection/live/_folder.yaml",
        "format: 1\nid: LIVE\nname: Live\n",
    );
    cli.write(
        "shop/collection/live/chat.ws.yaml",
        &format!(
            "format: 1\nid: W1\nname: Chat\nurl: {ws}/ws/echo\nmessages:\n  - name: hello\n    type: json\n    content: '{{\"hello\":\"{{{{who}}}}\"}}'\nonOpen:\n  - message: hello\n",
        ),
    );
    cli.write(
        "shop/collection/live/ticks.sse.yaml",
        &format!(
            "format: 1\nid: S1\nname: Ticks\nmethod: GET\nurl: \"{}/sse?count=3&interval=10\"\n",
            server.url()
        ),
    );
    let sent = cli
        .run(&[
            "send",
            "live/chat",
            "-c",
            "shop",
            "-e",
            "staging",
            "--messages",
            "1",
        ])
        .expect(0);
    assert_eq!(sent.json(), serde_json::json!([{ "hello": "staging" }]));
    let ran = cli
        .run(&["run", "shop/collection/live", "-e", "staging"])
        .expect(0);
    assert!(
        ran.out.contains("Ticks") || ran.err.contains("Ticks"),
        "{ran:#?}"
    );
}
