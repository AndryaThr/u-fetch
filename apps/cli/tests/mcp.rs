//! `ufetch mcp` (plan 52) : le protocole seul sur la sortie standard, et le mode HTTP.

mod common;

use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Child, Stdio};

use common::Cli;
use serde_json::{Value, json};

/// Le processus ne survit pas à un test en échec.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(cli: &Cli, args: &[&str]) -> Running {
    cli.write("shop/ufetch.yaml", "format: 1\nid: C1\nname: Shop\n");
    cli.write(
        "shop/collection/list.req.yaml",
        "format: 1\nid: R1\nname: Liste\nmethod: GET\nurl: \"{{baseUrl}}/users\"\n",
    );
    let mut command = cli.command(args);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Running(command.spawn().unwrap())
}

#[test]
fn stdio_speaks_only_the_protocol() {
    let cli = Cli::new();
    let mut running = start(&cli, &["mcp", "--workspace", "shop", "--mode", "read-only"]);
    let mut input = running.0.stdin.take().unwrap();
    let mut lines = BufReader::new(running.0.stdout.take().unwrap()).lines();
    let mut ask = |message: Value| {
        writeln!(input, "{message}").unwrap();
        input.flush().unwrap();
    };
    let mut answer = || -> Value {
        let line = lines.next().unwrap().unwrap();
        serde_json::from_str(&line).unwrap_or_else(|error| panic!("{error} : {line}"))
    };
    ask(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } },
    }));
    assert_eq!(answer()["result"]["serverInfo"]["name"], "u-fetch");
    ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let listed = answer();
    let tools = listed["result"]["tools"].as_array().unwrap();
    let offers = |name: &str| tools.iter().any(|tool| tool["name"] == name);
    assert!(offers("list_requests") && !offers("send_request"));
    ask(
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "list_requests", "arguments": {} } }),
    );
    assert_eq!(
        answer()["result"]["structuredContent"]["items"][0]["name"],
        "Liste"
    );
    // Le client part : le serveur s'arrête.
    drop(input);
    assert_eq!(running.0.wait().unwrap().code(), Some(0));
}

#[test]
fn http_prints_where_it_listens() {
    let cli = Cli::new();
    let args = [
        "mcp",
        "-w",
        "shop",
        "--http",
        "--port",
        "0",
        "--output-format",
        "jsonl",
    ];
    let mut running = start(&cli, &args);
    let mut line = String::new();
    BufReader::new(running.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let shown: Value = serde_json::from_str(&line).unwrap();
    assert!(
        shown["url"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert!(shown["token"].as_str().unwrap().len() >= 32);
}
