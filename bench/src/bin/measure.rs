//! Mesures hors criterion, lancées par `cargo xtask bench` (plan 05).
//! Écrit une mesure JSON par ligne : `{"name": …, "value": …, "unit": …}`.
//!
//! - `measure http [n]` : n requêtes (10 000 par défaut) vers le backend de test,
//!   libcurl (handle réutilisé) contre `curl` en ligne de commande ; p50 de chacun.
//! - `measure core` : cœur sans l'interface (arbre, historique, git, gros bodies,
//!   scripts, envoi, runner, WebSocket).
//! - `measure cli <ufetch>` : taille du binaire, mémoire d'un export d'un million
//!   d'éléments (écart avec un export de 1 000).
//! - `measure load <ufetch>` : débit de `ufetch load`, et latences comparées à `oha`.
//! - `measure startup <binaire> [runs]` : lancement jusqu'à `UF_UI_READY`, puis somme
//!   des RSS de l'arbre de process 2 s après.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use curl::easy::Easy;
use uf_testkit::TestServer;

fn emit(name: &str, value: f64, unit: &str) {
    println!("{{\"name\":\"{name}\",\"value\":{value},\"unit\":\"{unit}\"}}");
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    xs[xs.len() / 2]
}

fn http(n: usize) {
    let server = TestServer::start().expect("backend de test");
    let url = format!("{}/anything/bench", server.url());

    let mut easy = Easy::new();
    easy.url(&url).unwrap();
    easy.write_function(|data| Ok(data.len())).unwrap();
    let mut ours = Vec::with_capacity(n);
    for _ in 0..n {
        let start = Instant::now();
        easy.perform().unwrap();
        ours.push(start.elapsed().as_secs_f64() * 1e9);
    }

    // `curl` CLI : un seul process, connexion réutilisée, temps par transfert.
    let config = std::env::temp_dir().join(format!("uf-bench-curl-{}.cfg", std::process::id()));
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut file = std::fs::File::create(&config).unwrap();
    for _ in 0..n {
        writeln!(file, "url = \"{url}\"\noutput = \"{null}\"").unwrap();
    }
    drop(file);
    let out = Command::new("curl")
        .args(["-s", "-K"])
        .arg(&config)
        .args(["-w", "%{time_total}\\n"])
        .output()
        .expect("curl en ligne de commande");
    let _ = std::fs::remove_file(&config);
    let cli: Vec<f64> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse::<f64>().ok())
        .map(|s| s * 1e9)
        .collect();
    assert_eq!(
        cli.len(),
        n,
        "curl : {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let (ours, cli) = (median(ours), median(cli));
    emit("http/libcurl_p50", ours, "ns");
    emit("http/curl_cli_p50", cli, "ns");
    emit("http/overhead_vs_curl_p50", ours - cli, "ns");
}

fn tree_rss(root: sysinfo::Pid) -> u64 {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else { return 0 };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let mut stack = vec![root];
    let mut total = 0;
    while let Some(pid) = stack.pop() {
        if let Some(p) = sys.process(pid) {
            total += p.memory();
        }
        stack.extend(
            sys.processes()
                .iter()
                .filter(|(_, p)| p.parent() == Some(pid))
                .map(|(c, _)| *c),
        );
    }
    total
}

fn kill_tree(pid: u32) {
    if cfg!(windows) {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output();
    } else {
        let _ = Command::new("pkill")
            .args(["-TERM", "-P", &pid.to_string()])
            .output();
        let _ = Command::new("kill").arg(pid.to_string()).output();
    }
}

fn startup(binary: &str, runs: usize) {
    let (mut times, mut rss) = (Vec::new(), Vec::new());
    for _ in 0..runs {
        let start = Instant::now();
        let mut child = Command::new(binary)
            .env("UF_BENCH", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("lancement de l'app");
        let stdout = child.stdout.take().unwrap();
        let ready = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .any(|l| l.contains("UF_UI_READY"));
        assert!(ready, "l'app s'est arrêtée sans signaler ui-ready");
        times.push(start.elapsed().as_secs_f64() * 1e9);
        std::thread::sleep(Duration::from_secs(2));
        rss.push(tree_rss(sysinfo::Pid::from_u32(child.id())) as f64);
        kill_tree(child.id());
        let _ = child.wait();
    }
    emit("startup/ui_ready", median(times), "ns");
    emit("startup/rss_idle", median(rss), "bytes");
}

/// Collection avec une automatisation qui exporte `/products` page par page.
fn export_collection(dir: &Path, url: &str) {
    let files = [
        ("ufetch.yaml", "format: 1\nid: S\nname: Bench\n".to_owned()),
        (
            "collection/_folder.yaml",
            format!("format: 1\nid: R\nvariables:\n  - name: baseUrl\n    value: {url}\n"),
        ),
        ("automations/export.auto.yaml", EXPORT.to_owned()),
    ];
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

const EXPORT: &str = r#"format: 1
id: A
name: Export
steps:
  - id: login
    http: { method: POST, url: "{{baseUrl}}/auth/login", body: { type: json, content: '{"username":"demo","password":"demo"}' } }
    extract: { token: { from: body, path: $.token, secret: true } }
  - id: products
    http: { method: GET, url: "{{baseUrl}}/products/offset", headers: [{ name: Authorization, value: "Bearer {{steps.login.token}}" }] }
    paginate: { type: offset, param: offset, limitParam: limit, limit: 100 }
    collect: $.items[*]
outputs:
  - { from: steps.products.collected, file: products.jsonl }
"#;

/// RSS maximale d'un export de `elements` éléments par le CLI, en octets.
fn export_rss(binary: &str, dir: &Path, server: &TestServer, format: &str, elements: u32) -> u64 {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let config = format!("{{\"productCount\":{elements},\"tokenTtlMs\":3600000}}");
    let set = server.admin("PATCH", "/config", Some(&config)).unwrap();
    assert_eq!(set.status, 200, "configuration du backend : {}", set.body);
    let output = dir.join(format!("out-{elements}.{format}"));
    let mut child = Command::new(binary)
        .args(["run", "--quiet", "--output"])
        .arg(&output)
        .arg(dir.join("automations/export.auto.yaml"))
        .stdout(Stdio::null())
        .spawn()
        .expect("lancement de ufetch");
    let pid = Pid::from_u32(child.id());
    let mut sys = System::new().unwrap();
    let mut peak = 0;
    let status = loop {
        let kind = ProcessRefreshKind::nothing().with_memory();
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, kind);
        peak = peak.max(sys.process(pid).map_or(0, |p| p.memory()));
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "ufetch run : {status}");
    let file = BufReader::new(std::fs::File::open(&output).unwrap());
    let header = u32::from(format == "csv");
    assert_eq!(file.lines().count() as u32, elements + header);
    std::fs::remove_file(output).unwrap();
    peak
}

/// Taille du binaire, puis mémoire ajoutée par l'export d'un million d'éléments.
fn cli(binary: &str) {
    let size = std::fs::metadata(binary).expect("binaire de ufetch").len();
    emit("cli/binary_size", size as f64, "bytes");
    // Un processus, un dossier et un backend par format : les mesures ne se
    // gênent pas et durent deux fois moins.
    let measured: Vec<_> = ["jsonl", "csv"]
        .map(|format| {
            let binary = binary.to_owned();
            std::thread::spawn(move || {
                let server = TestServer::start().expect("backend de test");
                let name = format!("uf-bench-cli-{format}-{}", std::process::id());
                let dir = std::env::temp_dir().join(name);
                export_collection(&dir, server.url());
                let small = export_rss(&binary, &dir, &server, format, 1_000);
                let large = export_rss(&binary, &dir, &server, format, 1_000_000);
                let _ = std::fs::remove_dir_all(dir);
                (format, large.saturating_sub(small))
            })
        })
        .into_iter()
        .map(|thread| thread.join().expect("mesure d'un export"))
        .collect();
    for (format, rss) in measured {
        emit(
            &format!("automation/export_1m_{format}_rss"),
            rss as f64,
            "bytes",
        );
    }
}

/// Débit de `ufetch mock` sur un exemple statique, mesuré par `oha`.
/// Sans `oha`, la mesure est ignorée (aucune ligne JSON).
fn mock(binary: &str) {
    if Command::new("oha").arg("--version").output().is_err() {
        eprintln!("oha absent : mesure mock/throughput ignorée");
        return;
    }
    let dir = std::env::temp_dir().join(format!("uf-bench-mock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let files = [
        ("ufetch.yaml", "format: 1\nid: BM\nname: Bench\n".to_owned()),
        (
            "collection/users/get.req.yaml",
            "format: 1\nid: GETUSER\nname: Get user\nmethod: GET\nurl: \"{{baseUrl}}/users/42\"\n".to_owned(),
        ),
        (
            "collection/users/get.examples/ok.yaml",
            "format: 1\nid: EXOK\nname: 200 OK\nresponse:\n  status: 200\n  headers:\n    - name: content-type\n      value: application/json\n  body: '{\"id\": 42, \"name\": \"Ada\"}'\n".to_owned(),
        ),
    ];
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut child = Command::new(binary)
        .args(["mock", "--collection"])
        .arg(&dir)
        .args(["--port", &port.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("lancement de ufetch mock");
    let started = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        if started.elapsed() > Duration::from_secs(15) {
            let _ = child.kill();
            panic!("ufetch mock ne répond pas sur le port {port}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = Command::new("oha")
        .args([
            "--no-tui",
            "-z",
            "3s",
            "-c",
            "50",
            "--output-format",
            "json",
        ])
        .arg(format!("http://127.0.0.1:{port}/users/42"))
        .output()
        .expect("oha");
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
    let text = String::from_utf8_lossy(&output.stdout);
    let rate = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .as_ref()
        .and_then(find_rps)
        .or_else(|| text_rate(&text));
    match rate {
        Some(rate) => emit("mock/throughput", rate, "req/s"),
        None => eprintln!(
            "oha n'a pas donné de débit : {}",
            String::from_utf8_lossy(&output.stderr)
        ),
    }
}

/// Serveur minimal : la réponse de `GET /load/ok`, sans rien d'autre à payer.
fn load_target() -> u16 {
    use http_body_util::Full;
    use hyper::body::Bytes;
    use hyper::header::{CONTENT_TYPE, HeaderValue};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let _ = stream.set_nodelay(true);
                let service = hyper::service::service_fn(|_request| async {
                    let mut response =
                        hyper::Response::new(Full::new(Bytes::from_static(b"{\"ok\":true}")));
                    response
                        .headers_mut()
                        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
                    Ok::<_, std::convert::Infallible>(response)
                });
                tokio::spawn(
                    hyper::server::conn::http1::Builder::new()
                        .serve_connection(hyper_util::rt::TokioIo::new(stream), service),
                );
            }
        });
    });
    port
}

/// Débit, p50 et p99 (ms) d'une commande qui écrit son rapport JSON.
fn load_run(command: &mut Command, pointers: [&str; 3]) -> [f64; 3] {
    let output = command.output().expect("lancement du test de charge");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error} : {}", String::from_utf8_lossy(&output.stderr)));
    pointers.map(|pointer| {
        report
            .pointer(pointer)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or_else(|| panic!("{pointer} absent du rapport"))
    })
}

/// `ufetch load` contre `oha`, chacun son tour sur la même cible et avec autant de
/// connexions : débit maximal, et écart de latence, dans un sens ou dans l'autre.
fn load(binary: &str) {
    const CONNECTIONS: &str = "50";
    const ROUNDS: usize = 5;
    let url = format!("http://127.0.0.1:{}/load/ok", load_target());
    let (mut rates, mut p50, mut p99) = (Vec::new(), Vec::new(), Vec::new());
    for round in 1..=ROUNDS {
        let ours = load_run(
            Command::new(binary)
                .args(["load", &url, "--vus", CONNECTIONS, "--duration", "3s"])
                .args(["--output-format", "json", "--quiet"]),
            ["/total/rps", "/total/latency/p50", "/total/latency/p99"],
        );
        let theirs = load_run(
            Command::new("oha")
                .args(["--no-tui", "-z", "3s", "-c", CONNECTIONS])
                .args(["--output-format", "json"])
                .arg(&url),
            [
                "/summary/requestsPerSec",
                "/latencyPercentiles/p50",
                "/latencyPercentiles/p99",
            ],
        );
        // `oha` compte en secondes.
        let theirs = [theirs[0], theirs[1] * 1_000.0, theirs[2] * 1_000.0];
        eprintln!("tour {round} (req/s, p50 ms, p99 ms) : {ours:.3?}, oha {theirs:.3?}");
        rates.push(ours[0]);
        p50.push(ours[1] / theirs[1] - 1.0);
        p99.push(ours[2] / theirs[2] - 1.0);
    }
    let gap = median(p50).abs().max(median(p99).abs());
    emit("load/throughput", median(rates), "req/s");
    emit("load/latency_vs_oha", gap, "ratio");
}

fn find_rps(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Object(map) => {
            for (key, item) in map {
                let lower = key.to_ascii_lowercase();
                if (lower.contains("requestsper") || lower == "rps" || lower == "throughput")
                    && let Some(rate) = item.as_f64()
                {
                    return Some(rate);
                }
            }
            map.values().find_map(find_rps)
        }
        serde_json::Value::Array(items) => items.iter().find_map(find_rps),
        _ => None,
    }
}

/// Repli : ligne texte `Requests/sec: 12345.6` d'oha.
fn text_rate(text: &str) -> Option<f64> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Requests/sec:")?;
        rest.split_whitespace().next()?.parse().ok()
    })
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("http") => http(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(10_000)),
        Some("startup") => startup(
            args.get(1).expect("chemin du binaire"),
            args.get(2).and_then(|n| n.parse().ok()).unwrap_or(3),
        ),
        Some("core") => uf_bench::core::run(&emit),
        Some("cli") => cli(args.get(1).expect("chemin de ufetch")),
        Some("mock") => mock(args.get(1).expect("chemin de ufetch")),
        Some("load") => load(args.get(1).expect("chemin de ufetch")),
        _ => {
            eprintln!(
                "usage : measure core | measure load <ufetch> | measure http [n] | measure startup <binaire> [runs] | measure cli <ufetch> | measure mock <ufetch>"
            );
            std::process::exit(2);
        }
    }
}
