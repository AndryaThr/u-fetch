//! Mesures hors criterion, lancées par `cargo xtask bench` (plan 05).
//! Écrit une mesure JSON par ligne : `{"name": …, "value": …, "unit": …}`.
//!
//! - `measure http [n]` : n requêtes (10 000 par défaut) vers le backend de test,
//!   libcurl (handle réutilisé) contre `curl` en ligne de commande ; p50 de chacun.
//! - `measure cli <ufetch>` : taille du binaire, mémoire d'un export d'un million
//!   d'éléments (écart avec un export de 1 000).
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("http") => http(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(10_000)),
        Some("startup") => startup(
            args.get(1).expect("chemin du binaire"),
            args.get(2).and_then(|n| n.parse().ok()).unwrap_or(3),
        ),
        Some("cli") => cli(args.get(1).expect("chemin de ufetch")),
        _ => {
            eprintln!(
                "usage : measure http [n] | measure startup <binaire> [runs] | measure cli <ufetch>"
            );
            std::process::exit(2);
        }
    }
}
