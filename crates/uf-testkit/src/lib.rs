//! Fixtures partagées par les tests Rust.
//!
//! [`TestServer`] lance le backend de test Node.js (`tests/server`) sur un port
//! libre, et l'arrête quand la valeur est libérée : une instance par test.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const START_TIMEOUT: Duration = Duration::from_secs(15);

/// Instance du backend de test, arrêtée au `drop`.
#[derive(Debug)]
pub struct TestServer {
    url: String,
    https_url: Option<String>,
    mtls_url: Option<String>,
    expired_url: Option<String>,
    selfsigned_url: Option<String>,
    proxy_url: Option<String>,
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
        let wanted = 1 + [
            "HTTPS_PORT",
            "MTLS_PORT",
            "EXPIRED_PORT",
            "SELFSIGNED_PORT",
            "PROXY_PORT",
        ]
        .iter()
        .filter(|key| env.iter().any(|(k, _)| k == *key))
        .count();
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
            if line.split_whitespace().any(|word| word.starts_with("http")) {
                lines.push(line);
            }
        }
        let url_in = |line: &str| {
            line.split_whitespace()
                .find(|word| word.starts_with("http"))
                .unwrap_or_default()
                .to_owned()
        };
        let mut url = None;
        let mut https_url = None;
        let mut mtls_url = None;
        let mut expired_url = None;
        let mut selfsigned_url = None;
        let mut proxy_url = None;
        for line in lines {
            let candidate = url_in(&line);
            if line.contains("(https)") {
                https_url = Some(candidate);
            } else if line.contains("(mtls)") {
                mtls_url = Some(candidate);
            } else if line.contains("(expired)") {
                expired_url = Some(candidate);
            } else if line.contains("(selfsigned)") {
                selfsigned_url = Some(candidate);
            } else if line.contains("(proxy)") {
                proxy_url = Some(candidate);
            } else {
                url = Some(candidate);
            }
        }
        let url = url.expect("URL de base du backend");
        let addr = url.trim_start_matches("http://").to_owned();
        let server = Self {
            url,
            https_url,
            mtls_url,
            expired_url,
            selfsigned_url,
            proxy_url,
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
        self.https_url.as_deref()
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
        self.mtls_url.as_deref()
    }

    pub fn expired_url(&self) -> Option<&str> {
        self.expired_url.as_deref()
    }

    pub fn selfsigned_url(&self) -> Option<&str> {
        self.selfsigned_url.as_deref()
    }

    pub fn proxy_url(&self) -> Option<&str> {
        self.proxy_url.as_deref()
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
