//! Fixtures partagées par les tests Rust.
//!
//! [`TestServer`] lance le backend de test Node.js (`tests/server`) sur un port
//! libre, et l'arrête quand la valeur est libérée : une instance par test.

mod plugins;

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub use plugins::example_plugins;

const START_TIMEOUT: Duration = Duration::from_secs(15);

/// Instance du backend de test, arrêtée au `drop`.
#[derive(Debug)]
pub struct TestServer {
    url: String,
    /// URL des autres ports ouverts, par nom (`https`, `proxy`, `grpc`…).
    others: HashMap<String, String>,
    addr: String,
    child: Child,
}

/// Réponse brute d'un appel à l'API d'administration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminResponse {
    pub status: u16,
    pub body: String,
}

impl TestServer {
    /// Démarre une instance (`PORT=0`), attend l'URL affichée en première ligne,
    /// puis réinitialise l'état.
    pub fn start() -> io::Result<Self> {
        Self::start_with_env(&[])
    }

    /// Comme [`start`](Self::start), avec des variables d'environnement
    /// (`PRODUCT_COUNT`, `LATENCY_MS`…).
    pub fn start_with_env(env: &[(&str, &str)]) -> io::Result<Self> {
        let entry = server_dir().join("src").join("index.js");
        let mut child = Command::new("node")
            .arg(entry)
            .env("PORT", "0")
            .env("HOST", "127.0.0.1")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| io::Error::new(e.kind(), format!("lancement de `node` : {e}")))?;

        let stdout = child.stdout.take().expect("stdout capturé");
        // `PORT` est toujours donné ; tout autre `*_PORT` ouvre un port de plus.
        let wanted = 1 + env.iter().filter(|(key, _)| key.ends_with("_PORT")).count();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                // Continue de lire pour ne jamais bloquer le serveur sur un tube plein.
                let _ = tx.send(line);
            }
        });
        let mut lines = Vec::new();
        while lines.len() < wanted {
            let line = match rx.recv_timeout(START_TIMEOUT) {
                Ok(Ok(line)) => line,
                other => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io::Error::other(format!(
                        "le backend de test n'a pas démarré : {other:?}"
                    )));
                }
            };
            if line.contains("://") {
                lines.push(line);
            }
        }
        // `u-fetch test server (nom) : url`, sans nom pour le port principal.
        let mut others: HashMap<String, String> = lines
            .iter()
            .filter_map(|line| {
                let url = line.split_whitespace().find(|word| word.contains("://"))?;
                let name = line
                    .split_once('(')
                    .and_then(|(_, rest)| rest.split_once(')'));
                let name = name.map_or("", |(name, _)| name);
                Some((name.to_owned(), url.to_owned()))
            })
            .collect();
        let url = others.remove("").expect("URL de base du backend");
        let addr = url.trim_start_matches("http://").to_owned();
        let server = Self {
            url,
            others,
            addr,
            child,
        };
        server.reset()?;
        Ok(server)
    }

    /// Comme [`start`](Self::start), avec en plus un port HTTPS (HTTP/2 + HTTP/1.1)
    /// servi avec le certificat de test : voir [`ca_cert`].
    pub fn start_https() -> io::Result<Self> {
        Self::start_with_env(&[("HTTPS_PORT", "0")])
    }

    /// URL HTTPS, si l'instance a été démarrée avec [`start_https`](Self::start_https).
    pub fn https_url(&self) -> Option<&str> {
        self.others.get("https").map(String::as_str)
    }

    /// Démarre avec le service gRPC, en clair et en TLS (plan 47).
    pub fn start_grpc() -> io::Result<Self> {
        Self::start_with_env(&[("GRPC_PORT", "0"), ("GRPCS_PORT", "0")])
    }

    /// `grpc://…`, si l'instance a été démarrée avec [`start_grpc`](Self::start_grpc).
    pub fn grpc_url(&self) -> Option<&str> {
        self.others.get("grpc").map(String::as_str)
    }

    /// `grpcs://…`, certificat de test : voir [`ca_cert`].
    pub fn grpcs_url(&self) -> Option<&str> {
        self.others.get("grpcs").map(String::as_str)
    }

    /// Démarre avec le broker MQTT : TCP, TLS et WebSocket (plan 48).
    pub fn start_mqtt() -> io::Result<Self> {
        Self::start_with_env(&[
            ("MQTT_PORT", "0"),
            ("MQTTS_PORT", "0"),
            ("MQTTWS_PORT", "0"),
        ])
    }

    /// `mqtt://…`, `mqtts://…` ou `ws://…` selon `transport` : `mqtt`, `mqtts`, `mqttws`.
    pub fn mqtt_url(&self, transport: &str) -> Option<&str> {
        self.others.get(transport).map(String::as_str)
    }

    /// Démarre HTTP, HTTPS, mTLS, certificats invalides et proxy sur des ports libres.
    pub fn start_tls_suite() -> io::Result<Self> {
        Self::start_with_env(&[
            ("HTTPS_PORT", "0"),
            ("MTLS_PORT", "0"),
            ("EXPIRED_PORT", "0"),
            ("SELFSIGNED_PORT", "0"),
            ("PROXY_PORT", "0"),
        ])
    }

    pub fn mtls_url(&self) -> Option<&str> {
        self.others.get("mtls").map(String::as_str)
    }

    pub fn expired_url(&self) -> Option<&str> {
        self.others.get("expired").map(String::as_str)
    }

    pub fn selfsigned_url(&self) -> Option<&str> {
        self.others.get("selfsigned").map(String::as_str)
    }

    pub fn proxy_url(&self) -> Option<&str> {
        self.others.get("proxy").map(String::as_str)
    }

    /// URL de base, par exemple `http://127.0.0.1:53124`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// `POST /__admin/reset`.
    pub fn reset(&self) -> io::Result<()> {
        let res = self.admin("POST", "/reset", None)?;
        if res.status == 200 {
            Ok(())
        } else {
            Err(io::Error::other(format!("reset : statut {}", res.status)))
        }
    }

    /// Appel à l'API d'administration : `path` est relatif à `/__admin`.
    pub fn admin(&self, method: &str, path: &str, json: Option<&str>) -> io::Result<AdminResponse> {
        let mut stream = TcpStream::connect(&self.addr)?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        let body = json.unwrap_or("");
        write!(
            stream,
            "{method} /__admin{path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.addr,
            body.len()
        )?;
        let mut raw = String::new();
        stream.read_to_string(&mut raw)?;
        let status = raw
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| io::Error::other("réponse HTTP invalide"))?;
        let body = raw
            .split_once("\r\n\r\n")
            .map(|(_, b)| b.to_owned())
            .unwrap_or_default();
        Ok(AdminResponse { status, body })
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Certificat de la CA de test (PEM) qui signe le certificat HTTPS du backend.
pub fn ca_cert() -> PathBuf {
    server_dir().join("certs").join("ca.crt")
}

/// Dossier `tests/server` du dépôt.
pub fn server_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/server")
}
