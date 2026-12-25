//! `ufetch load` : cibles, limites, rapports, comparaison et export k6 (plan 62).

mod common;

use common::Cli;
use uf_testkit::TestServer;

/// Collection de deux requêtes, dont une refusée par le serveur.
fn collection(cli: &Cli, url: &str) {
    cli.write("ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    cli.write("collection/_folder.yaml", "format: 1\nid: ROOT\n");
    for (name, path) in [("ok", "/load/ok"), ("missing", "/status/404")] {
        cli.write(
            &format!("collection/{name}.req.yaml"),
            &format!("format: 1\nid: {name}\nname: {name}\nmethod: GET\nurl: {url}{path}\n"),
        );
    }
    cli.write(
        "loads/steady.load.yaml",
        "format: 1\nid: L1\nname: Steady\nscenario: ok\nvus: 2\niterations: 10\nthresholds:\n  maxP99Ms: 60000\n",
    );
}

#[test]
fn targets_limits_and_exit_codes() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    collection(&cli, server.url());

    // Une URL seule, sans collection.
    let url = format!("{}/load/ok", server.url());
    let ran = cli
        .run(&["load", &url, "-n", "5", "--output-format", "json"])
        .expect(0);
    let report = ran.json();
    assert_eq!(report["total"]["requests"], 5.0, "{ran:?}");
    assert_eq!(report["total"]["errors"], 0.0);

    // Un fichier de la collection ; les options l'emportent.
    let file = "loads/steady.load.yaml";
    let ran = cli.run(&["load", file, "--label", "main"]).expect(0);
    assert!(ran.out.contains("ok") && ran.out.contains("p99"), "{ran:?}");
    let ran = cli
        .run(&["load", file, "-n", "3", "--output-format", "json"])
        .expect(0);
    assert_eq!(ran.json()["total"]["requests"], 3.0);
    assert_eq!(
        std::fs::read_dir(cli.work().join(".ufetch/loads"))
            .unwrap()
            .count(),
        2
    );

    // Des échecs, ou une limite franchie : code 1, et la raison.
    let missing = "collection/missing.req.yaml";
    let ran = cli.run(&["load", missing, "-n", "4"]).expect(1);
    assert!(
        ran.out.contains("HTTP 404") && ran.out.contains("100.00 %"),
        "{ran:?}"
    );
    cli.run(&["load", missing, "-n", "4", "--max-error-rate", "100"])
        .expect(0);
    let ran = cli.run(&["load", file, "--min-rps", "100000000"]).expect(1);
    assert!(ran.out.contains("limit 100000000/s"), "{ran:?}");
    cli.run(&["load", file, "--vus", "0"]).expect(1);
    let ran = cli.run(&["load", file, "--stage", "nope"]);
    assert_eq!(ran.code, 2, "{ran:?}");
}

#[test]
fn reports_are_written_compared_and_exported_to_k6() {
    let server = TestServer::start().unwrap();
    let cli = Cli::new();
    collection(&cli, server.url());
    let file = "loads/steady.load.yaml";
    cli.run(&[
        "load",
        file,
        "--reporter-json-export",
        "out/before.json",
        "--reporter-html-export",
        "out/before.html",
    ])
    .expect(0);
    let html = cli.read("out/before.html");
    assert!(html.contains("<h1>Steady</h1>") && html.contains("Requests per second"));
    assert!(!html.contains("<script"));

    // Le même rapport, dix fois plus lent : une régression, sans rien envoyer.
    let mut slower: serde_json::Value = serde_json::from_str(&cli.read("out/before.json")).unwrap();
    for name in ["p50", "p90", "p99"] {
        let latency = &mut slower["total"]["latency"][name];
        *latency = (latency.as_f64().unwrap() * 10.0).into();
    }
    cli.write("out/after.json", &slower.to_string());
    let compare = |after: &str, tolerance: &str| {
        cli.run(&[
            "load",
            after,
            "--compare",
            "out/before.json",
            "--tolerance",
            tolerance,
        ])
    };
    let ran = compare("out/after.json", "10").expect(1);
    assert!(
        ran.out.contains("+900.0 % ✗") && ran.out.contains("3 regressions"),
        "{ran:?}"
    );
    compare("out/after.json", "1000").expect(0);
    compare("out/before.json", "0").expect(0);
    cli.write("out/bad.json", "{}");
    let ran = compare("out/bad.json", "10").expect(1);
    assert!(ran.err.contains("not a load test report"), "{ran:?}");

    cli.run(&["load", file, "--export-k6", "out/script.js"])
        .expect(0);
    let script = cli.read("out/script.js");
    assert!(
        script.contains("shared-iterations") && script.contains("/load/ok"),
        "{script}"
    );
}
