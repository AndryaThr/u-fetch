//! Sonde du bac à sable : tente chaque accès, pour les tests de l'hôte.
//! `{{fn:probe read <fichier>}}`, `write`, `env`, `get`, `connect`, `loop`,
//! `memory`, `sleep`, `panic`.

use uf_plugin_sdk::http;
use uf_plugin_sdk::template_fn::{Guest, PluginError};

struct Probe;

fn denied(error: impl std::fmt::Display) -> PluginError {
    PluginError::Denied(error.to_string())
}

impl Guest for Probe {
    fn name() -> String {
        "probe".to_owned()
    }

    fn description() -> String {
        "Tente un accès au monde extérieur.".to_owned()
    }

    fn evaluate(args: Vec<String>) -> Result<String, PluginError> {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match args.as_slice() {
            ["read", path] => std::fs::read_to_string(path).map_err(denied),
            ["write", path, text] => std::fs::write(path, text)
                .map(|()| "ok".to_owned())
                .map_err(denied),
            ["env", name] => std::env::var(name).map_err(denied),
            ["get", url] => http::send(&http::Request {
                method: "GET".to_owned(),
                url: (*url).to_owned(),
                headers: Vec::new(),
                body: None,
            })
            .map(|response| {
                format!(
                    "{} {}",
                    response.status,
                    String::from_utf8_lossy(&response.body)
                )
            })
            .map_err(denied),
            ["connect", address] => std::net::TcpStream::connect(address)
                .map(|_| "ok".to_owned())
                .map_err(denied),
            ["loop"] => loop {
                std::hint::spin_loop();
            },
            ["memory"] => {
                let mut blocks: Vec<Vec<u8>> = Vec::new();
                loop {
                    blocks.push(vec![7; 1 << 20]);
                    std::hint::black_box(&blocks);
                }
            }
            ["sleep"] => {
                std::thread::sleep(std::time::Duration::from_secs(3600));
                Ok("ok".to_owned())
            }
            ["panic"] => panic!("sonde"),
            _ => Err(PluginError::InvalidInput(format!("arguments : {args:?}"))),
        }
    }
}

uf_plugin_sdk::export_template_fn!(Probe);
