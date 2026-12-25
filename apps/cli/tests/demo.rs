//! Collections d'`examples/demo` (plan 78) jouées contre le backend de test :
//! chaque requête et chaque automatisation passe, sauf les échecs voulus.

mod common;

use std::path::{Path, PathBuf};

use common::Cli;
use uf_testkit::TestServer;

/// Dossiers dont les requêtes échouent sans quelqu'un devant l'écran, ou exprès.
const FAILING: [&str; 2] = ["/dans-le-navigateur/", "/erreurs-attendues/"];

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == ".ufetch" {
            continue;
        }
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn play(cli: &Cli, target: &str, variables: &[String]) {
    let mut words = vec!["run", target, "--trust", "--output-format", "json"];
    for variable in variables {
        words.extend(["--env-var", variable]);
    }
    let ran = cli.run(&words);
    if target.contains("/automations/") {
        return assert_eq!(ran.code, 0, "{target} : {ran:#?}");
    }
    let report = ran.json();
    let failed: Vec<_> = report["results"]
        .as_array()
        .unwrap_or_else(|| panic!("{target} : {ran:#?}"))
        .iter()
        .filter(|result| {
            let tests = result["tests"].as_array().into_iter().flatten();
            !result["error"].is_null() || tests.into_iter().any(|test| test["passed"] == false)
        })
        .collect();
    let id = |result: &serde_json::Value| result["id"].as_str().unwrap_or_default().to_owned();
    let (wanted, bad): (Vec<_>, Vec<_>) = failed
        .into_iter()
        .partition(|result| FAILING.iter().any(|folder| id(result).contains(folder)));
    assert!(bad.is_empty(), "{target} : {bad:#?}");
    // Sans échec listé, le code de sortie parle pour ce que le rapport ne dirait pas.
    assert_eq!(
        ran.code,
        i32::from(!wanted.is_empty()),
        "{target} : {ran:#?}"
    );
}

fn play_collection(cli: &Cli, name: &str, variables: &[String]) {
    cli.run(&["fmt", name, "--check"]).expect(0);
    play(cli, name, variables);
    for file in names(&cli.work().join(name).join("automations")) {
        play(cli, &format!("{name}/automations/{file}"), variables);
    }
}

#[test]
fn every_demo_request_and_automation_passes() {
    let ports = [
        "HTTPS_PORT",
        "MTLS_PORT",
        "EXPIRED_PORT",
        "SELFSIGNED_PORT",
        "GRPC_PORT",
        "GRPCS_PORT",
        "MQTT_PORT",
        "MQTTS_PORT",
        "MQTTWS_PORT",
        "PROXY_PORT",
    ];
    let server = TestServer::start_with_env(&ports.map(|name| (name, "0"))).unwrap();
    let variables: Vec<String> = [
        ("baseUrl", Some(server.url())),
        ("httpsUrl", server.https_url()),
        ("mtlsUrl", server.mtls_url()),
        ("expiredUrl", server.expired_url()),
        ("selfSignedUrl", server.selfsigned_url()),
        ("grpcUrl", server.grpc_url()),
        ("grpcsUrl", server.grpcs_url()),
        ("mqttUrl", server.mqtt_url("mqtt")),
        ("mqttsUrl", server.mqtt_url("mqtts")),
        ("mqttWsUrl", server.mqtt_url("mqttws")),
    ]
    .iter()
    .map(|(name, url)| format!("{name}={}", url.unwrap()))
    .chain([
        format!("wsUrl={}", server.url().replacen("http", "ws", 1)),
        format!(
            "proxyUrl={}",
            server
                .proxy_url()
                .unwrap()
                .replacen("://", "://proxy:proxy@", 1)
        ),
    ])
    .collect();

    let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    let cli = Cli::new();
    copy(&demo, &cli.work());
    let collections: Vec<_> = names(&demo)
        .into_iter()
        .filter(|name| demo.join(name).join("ufetch.yaml").exists())
        .collect();
    assert!(collections.len() >= 7, "{collections:?}");
    // Celle-ci règle le serveur (pannes, latence, réinitialisation) : elle passe seule.
    let admin = "administration";
    std::thread::scope(|scope| {
        for name in collections.iter().filter(|name| *name != admin) {
            scope.spawn(|| play_collection(&cli, name, &variables));
        }
    });
    play_collection(&cli, admin, &variables);
}
