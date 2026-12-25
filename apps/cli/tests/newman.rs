//! Parité avec Newman : les mêmes requêtes reçues par le backend de test, et les
//! mêmes tests réussis (plans 30, 33 et 35). Newman vient de npm : ces tests ne
//! tournent que par `cargo xtask e2e`, qui l'installe et pose `UFETCH_NEWMAN`.

mod common;

use std::path::Path;
use std::process::Command;

use common::Cli;
use serde_json::{Value, json};
use uf_testkit::TestServer;

const CORPUS: &str = "../../crates/uf-convert/tests/corpus/postman";

/// Ajoutés par le client, sans rapport avec la requête décrite.
const CLIENT_HEADERS: &[&str] = &[
    "accept",
    "accept-encoding",
    "cache-control",
    "connection",
    "content-length",
    "host",
    "postman-token",
    "user-agent",
];

/// Requêtes reçues depuis la dernière remise à zéro, comparables d'un client à
/// l'autre : jetons et séparateurs multipart numérotés dans l'ordre.
fn received(server: &TestServer) -> Vec<Value> {
    let log = server.admin("GET", "/log", None).unwrap();
    let log: Value = serde_json::from_str(&log.body).unwrap();
    let mut seen: Vec<String> = Vec::new();
    let mut number = |text: &str| {
        let found = seen.iter().position(|one| one == text);
        let index = found.unwrap_or_else(|| {
            seen.push(text.to_owned());
            seen.len() - 1
        });
        format!("#{index}")
    };
    let entries = log["entries"].as_array().unwrap();
    let mut out = Vec::new();
    for entry in entries {
        let mut headers = entry["headers"].as_object().unwrap().clone();
        // Signature AWS datée, vérifiée au plan 28 ; l'empreinte du body à part n'est
        // exigée que par S3.
        headers.retain(|name, _| {
            !CLIENT_HEADERS.contains(&name.as_str()) && !name.starts_with("x-amz-")
        });
        let mut body = entry["body"].as_str().unwrap_or_default().to_owned();
        headers.sort_keys();
        for (name, value) in &mut headers {
            let text = value.as_str().unwrap_or_default();
            // Un jeton ou une session par connexion : seule leur réutilisation compte.
            if name == "cookie" || name == "authorization" && text.starts_with("Bearer ") {
                *value = json!(number(text));
            } else if text.starts_with("AWS4-HMAC-SHA256") {
                *value = json!(text.split('/').next());
            } else if text.starts_with("OAuth ") || text.starts_with("Hawk ") {
                *value = json!(unsigned(text));
            } else if let Some((kind, boundary)) = text.split_once("boundary=") {
                body = body.replace(boundary.trim_matches('"'), "BOUNDARY");
                *value = json!(kind);
            }
        }
        out.push(json!({
            "method": entry["method"],
            "path": entry["path"],
            "query": entry["query"],
            "status": entry["status"],
            "headers": headers,
            "body": body,
        }));
    }
    out
}

/// Paramètres d'une signature, sans ce qui change à chaque envoi : heure, nonce et
/// donc empreinte. Les signatures elles-mêmes sont vérifiées au plan 28.
fn unsigned(header: &str) -> Vec<String> {
    let (scheme, params) = header.split_once(' ').unwrap();
    let mut params: Vec<_> = params
        .split(',')
        .map(|param| {
            let param = param.trim();
            match param.split_once('=') {
                Some((name, _))
                    if ["ts", "nonce", "mac"].contains(&name)
                        || ["_nonce", "_timestamp", "_signature"]
                            .iter()
                            .any(|end| name.ends_with(end)) =>
                {
                    name.to_owned()
                }
                _ => param.to_owned(),
            }
        })
        .collect();
    params.sort();
    params.insert(0, scheme.to_owned());
    params
}

/// Lance Newman dans `cli.work()` ; rend les compteurs `[tests, échecs]`.
fn newman(cli: &Cli, args: &[&str]) -> [u64; 2] {
    let script = std::env::var("UFETCH_NEWMAN").expect("lancer par `cargo xtask e2e`");
    let out = Command::new("node")
        .arg(script)
        .arg("run")
        .args(args)
        .args(["-r", "json", "--reporter-json-export", "newman.json"])
        .current_dir(cli.work())
        .output()
        .unwrap();
    let report = cli.read("newman.json");
    let report: Value = serde_json::from_str(&report).unwrap();
    let failures = &report["run"]["failures"];
    let script_errors = report["run"]["stats"]["scripts"]["failed"].as_u64();
    assert_eq!(script_errors, Some(0), "{failures:#} {out:?}");
    let counts = &report["run"]["stats"]["assertions"];
    [
        counts["total"].as_u64().unwrap(),
        counts["failed"].as_u64().unwrap(),
    ]
}

fn same(name: &str, ours: &[Value], theirs: &[Value]) {
    for (index, (a, b)) in ours.iter().zip(theirs).enumerate() {
        assert_eq!(a, b, "{name}, requête {index} : u-fetch puis Newman");
    }
    assert_eq!(ours.len(), theirs.len(), "{name}");
}

/// Collections du corpus Postman que Newman sait lire et sans service tiers.
#[test]
#[ignore = "Newman : cargo xtask e2e"]
fn the_corpus_sends_the_same_requests() {
    let server = TestServer::start().unwrap();
    let base = format!("{}/anything", server.url());
    for name in ["catalogue", "scripts", "v20"] {
        let cli = Cli::new();
        let path = Path::new(CORPUS).join(format!("{name}.postman_collection.json"));
        let mut text = std::fs::read_to_string(path).unwrap();
        for host in [
            "https://api.example.test",
            "http://localhost:3000",
            "http://localhost",
            "https://h.test",
        ] {
            text = text.replace(&format!("\"{host}"), &format!("\"{base}"));
        }
        // AWS sans clés : Newman signe avec « undefined », nous refusons.
        let keys = r#"{"key":"accessKey","value":"AK"},{"key":"secretKey","value":"SK"},"#;
        let text = text.replace("\"awsv4\": [", &format!("\"awsv4\": [{keys}"));
        // Newman lit tout le disque ; nous, seulement le dossier de la collection.
        cli.write(
            "c.json",
            &text.replace("/home/someone/doc.pdf", "files/doc.pdf"),
        );
        cli.write("files/doc.pdf", "PDF");
        cli.write("data.bin", "BIN");
        server.reset().unwrap();
        let args = ["run", "c.json", "--trust", "--output-format", "json"];
        let ran = cli.run(&args);
        let summary = ran.json()["summary"].clone();
        let ours = received(&server);
        server.reset().unwrap();
        let tests = newman(&cli, &["c.json"]);
        same(name, &ours, &received(&server));
        assert!(!ours.is_empty(), "{name}");
        assert_eq!(
            json!([summary["tests"], summary["failedTests"]]),
            json!(tests),
            "{name}"
        );
    }
}

/// Toutes les méthodes de la collection `auth` que Newman applique lui-même : il ne
/// sait ni demander un jeton OAuth 2, ni lire le coffre de Postman. NTLM (testé
/// contre Samba) : Newman attend un premier refus, nous négocions d'emblée comme cURL.
#[test]
#[ignore = "Newman : cargo xtask e2e"]
fn the_auth_methods_sign_the_same_requests() {
    let server = TestServer::start().unwrap();
    let path = Path::new(CORPUS).join("auth.postman_collection.json");
    let mut collection: Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let items = collection["item"].as_array_mut().unwrap();
    items.retain(|item| {
        let kind = item["request"]["auth"]["type"].as_str().unwrap();
        !["oauth2", "vaultauth", "ntlm"].contains(&kind)
    });
    assert_eq!(items.len(), 4);
    // « s » n'est pas du base64 : Newman signe avec une clé vide, nous refusons.
    for param in items[3]["request"]["auth"]["jwt"].as_array_mut().unwrap() {
        if param["key"] == "secret" {
            param["value"] = json!("c2VjcmV0");
        }
    }
    let text = collection
        .to_string()
        .replace("https://h.test", &format!("{}/anything", server.url()))
        .replace("{{aws}}", "SK");
    let cli = Cli::new();
    cli.write("c.json", &text);
    server.reset().unwrap();
    cli.run(&["run", "c.json"]).expect(0);
    let ours = received(&server);
    server.reset().unwrap();
    newman(&cli, &["c.json"]);
    same("auth", &ours, &received(&server));
}

/// Le cas de référence des automatisations, exporté : connexion, puis chaque page.
#[test]
#[ignore = "Newman : cargo xtask e2e"]
fn an_exported_automation_sends_the_same_requests() {
    let server = TestServer::start_with_env(&[("PRODUCT_COUNT", "95")]).unwrap();
    for (name, url, paginate) in [
        (
            "page",
            "/products?size=10&page=1",
            "type: page, param: page, limit: 10",
        ),
        (
            "offset",
            "/products/offset",
            "type: offset, param: offset, limitParam: limit, limit: 10",
        ),
        (
            "cursor",
            "/products/cursor?limit=10",
            "type: cursor, param: cursor, nextFrom: $.meta.next_cursor",
        ),
        (
            "next",
            "/products/next?size=10",
            "type: next-url, nextFrom: $.links.next",
        ),
        ("link", "/products/link?size=10", "type: link-header"),
    ] {
        let collect = if name == "link" { "$[*]" } else { "$.items[*]" };
        let cli = Cli::new();
        cli.write("shop/ufetch.yaml", "format: 1\nid: SHOP\nname: Shop\n");
        cli.write(
            "shop/collection/_folder.yaml",
            &format!(
                "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {}\n",
                server.url()
            ),
        );
        cli.write(
            "shop/automations/export.auto.yaml",
            &format!(
                "format: 1\nid: A1\nname: Export
steps:
  - id: login
    http: {{ method: POST, url: \"{{{{baseUrl}}}}/auth/login\", body: {{ type: json, content: '{{\"username\":\"demo\",\"password\":\"demo\"}}' }} }}
    extract: {{ token: {{ from: body, path: $.token, secret: true }} }}
  - id: products
    http: {{ method: GET, url: \"{{{{baseUrl}}}}{url}\", auth: {{ type: bearer, token: \"{{{{token}}}}\" }} }}
    with: {{ token: \"{{{{steps.login.token}}}}\" }}
    paginate: {{ {paginate} }}
    collect: {collect}
"
            ),
        );
        server.reset().unwrap();
        cli.run(&["run", "shop/automations/export.auto.yaml"])
            .expect(0);
        let ours = received(&server);
        assert!(ours.len() >= 10, "{name} : {}", ours.len());
        cli.run(&["export", "shop", "-o", "shop.json"]).expect(0);
        server.reset().unwrap();
        newman(&cli, &["shop.json", "--folder", "Export"]);
        same(name, &ours, &received(&server));
    }
}
