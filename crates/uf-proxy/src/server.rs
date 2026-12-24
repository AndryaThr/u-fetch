//! Serveur : `hudsucker` déchiffre et relaie, le journal enregistre au passage.
//! Les bodies ne sont jamais retenus : un flux ou un gros envoi passe tel quel.

use std::error::Error as _;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http_body::{Body as HttpBody, Frame, SizeHint};
use http_body_util::combinators::BoxBody;
use hudsucker::hyper::header::{CONTENT_ENCODING, HeaderMap, UPGRADE};
use hudsucker::hyper::{Method, Request, Response, StatusCode, Uri};
use hudsucker::rustls::pki_types::{CertificateDer, pem::PemObject};
use hudsucker::rustls::{ClientConfig, RootCertStore, crypto::aws_lc_rs};
use hudsucker::{Body, HttpContext, HttpHandler, Proxy, RequestOrResponse};
use tokio_tungstenite::Connector;
use uf_model::CoreError;

use crate::ca::MachineCa;
use crate::journal::{CaptureHeader, Journal, Opening, Side};
use crate::websocket::{Record, relay};

/// Seule interface d'écoute : la boucle locale.
pub const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;
pub const DEFAULT_PORT: u16 = 8899;
pub const DEFAULT_MAX_BODY_MB: u32 = 4;
/// Délai laissé aux tâches en cours à l'arrêt.
const SHUTDOWN_GRACE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone)]
pub struct Options {
    /// 0 : un port libre.
    pub port: u16,
    /// Hôtes ni déchiffrés ni enregistrés ; `*` remplace n'importe quel texte.
    pub ignore_hosts: Vec<String>,
    pub max_body_bytes: u64,
    /// Certificats PEM admis pour les serveurs, en plus de ceux du système.
    pub extra_roots: Vec<Vec<u8>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            ignore_hosts: Vec::new(),
            max_body_bytes: u64::from(DEFAULT_MAX_BODY_MB) * 1024 * 1024,
            extra_roots: Vec::new(),
        }
    }
}

/// Proxy en marche ; l'arrêter garde le journal.
#[derive(Debug)]
pub struct CaptureProxy {
    port: u16,
    journal: Journal,
    runtime: Option<tokio::runtime::Runtime>,
}

fn failed(error: impl std::fmt::Display) -> CoreError {
    CoreError::new("proxy-start-failed").arg("message", error.to_string())
}

impl CaptureProxy {
    /// Écoute sur la boucle locale et enregistre dans `journal`.
    pub fn start(options: Options, ca: &MachineCa, journal: Journal) -> Result<Self, CoreError> {
        let address = SocketAddr::from((HOST, options.port));
        let listener = std::net::TcpListener::bind(address).map_err(|error| {
            CoreError::new("proxy-bind-failed")
                .arg("address", address.to_string())
                .arg("message", error.to_string())
        })?;
        let port = listener.local_addr().map_err(failed)?.port();
        listener.set_nonblocking(true).map_err(failed)?;
        journal.set_max_body(options.max_body_bytes);
        let tls = client_config(&options.extra_roots)?;
        let connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(tls.clone())
            .https_or_http()
            .enable_http1()
            .enable_http2()
            .build();
        let handler = Handler {
            journal: journal.clone(),
            ignored: options.ignore_hosts.into(),
            connector: Connector::Rustls(Arc::new(tls)),
            exchange: None,
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("uf-proxy")
            .enable_all()
            .build()
            .map_err(failed)?;
        let proxy = {
            let _guard = runtime.enter();
            Proxy::builder()
                .with_listener(tokio::net::TcpListener::from_std(listener).map_err(failed)?)
                .with_ca(ca.authority()?)
                .with_http_connector(connector)
                .with_http_handler(handler)
                .build()
                .map_err(failed)?
        };
        runtime.spawn(proxy.start());
        Ok(Self {
            port,
            journal,
            runtime: Some(runtime),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn url(&self) -> String {
        format!("http://{HOST}:{}", self.port)
    }
}

impl Drop for CaptureProxy {
    /// Coupe aussi les connexions ouvertes : un tunnel ne finirait jamais seul.
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(SHUTDOWN_GRACE);
        }
        self.journal.close_all();
    }
}

/// TLS vers les serveurs : les autorités du système, comme un navigateur.
fn client_config(extra: &[Vec<u8>]) -> Result<ClientConfig, CoreError> {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    for pem in extra {
        for certificate in CertificateDer::pem_slice_iter(pem) {
            roots.add(certificate.map_err(failed)?).map_err(failed)?;
        }
    }
    Ok(
        ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(failed)?
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

/// `*` remplace n'importe quel texte ; la casse est ignorée.
fn matches_host(pattern: &str, host: &str) -> bool {
    let (pattern, host) = (pattern.trim().to_lowercase(), host.to_lowercase());
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = host.strip_prefix(first) else {
        return false;
    };
    let Some(last) = parts.next_back() else {
        return !pattern.is_empty() && rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// `hudsucker` clone ce gestionnaire pour chaque échange : `exchange` n'appartient
/// qu'à l'un d'eux.
#[derive(Clone)]
struct Handler {
    journal: Journal,
    ignored: Arc<[String]>,
    /// Pour joindre les serveurs WebSocket.
    connector: Connector,
    exchange: Option<u32>,
}

pub(crate) fn headers_of(headers: &HeaderMap) -> Vec<CaptureHeader> {
    headers
        .iter()
        .map(|(name, value)| CaptureHeader {
            name: name.as_str().to_owned(),
            value: String::from_utf8_lossy(value.as_bytes()).into_owned(),
        })
        .collect()
}

/// Encodages que `hudsucker` sait lire ; les autres passent tels quels.
fn is_decodable(headers: &HeaderMap) -> bool {
    headers.get_all(CONTENT_ENCODING).iter().all(|value| {
        value.to_str().is_ok_and(|value| {
            value.split(',').all(|name| {
                matches!(
                    name.trim(),
                    "gzip" | "x-gzip" | "deflate" | "br" | "zstd" | "identity"
                )
            })
        })
    })
}

impl Handler {
    fn is_ignored(&self, uri: &Uri) -> bool {
        let host = uri.host().unwrap_or_default();
        self.ignored.iter().any(|p| matches_host(p, host))
    }

    fn record(&self, id: u32, side: Side, body: Body) -> Body {
        if body.is_end_stream() {
            self.journal.body_end(id, side, None);
            return body;
        }
        Body::from(BoxBody::new(Tee {
            body,
            journal: self.journal.clone(),
            id,
            side,
            done: false,
        }))
    }
}

impl HttpHandler for Handler {
    async fn handle_request(
        &mut self,
        _ctx: &HttpContext,
        request: Request<Body>,
    ) -> RequestOrResponse {
        if request.method() == Method::CONNECT {
            return request.into();
        }
        let websocket = request
            .headers()
            .get(UPGRADE)
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket"));
        if self.is_ignored(request.uri()) {
            return if websocket {
                relay(request, self.connector.clone(), Record(None))
                    .await
                    .into()
            } else {
                request.into()
            };
        }
        let url = request.uri().to_string();
        let id = self.journal.open(Opening {
            method: request.method().to_string(),
            url: match url.strip_prefix("http") {
                Some(rest) if websocket => format!("ws{rest}"),
                _ => url,
            },
            http_version: format!("{:?}", request.version()),
            headers: headers_of(request.headers()),
            websocket,
        });
        if websocket {
            let record = Record(Some((self.journal.clone(), id)));
            return relay(request, self.connector.clone(), record).await.into();
        }
        self.exchange = Some(id);
        request
            .map(|body| self.record(id, Side::Request, body))
            .into()
    }

    async fn handle_response(
        &mut self,
        _ctx: &HttpContext,
        response: Response<Body>,
    ) -> Response<Body> {
        let Some(id) = self.exchange else {
            return response;
        };
        self.journal.respond(
            id,
            response.status().as_u16(),
            headers_of(response.headers()),
        );
        let response = if response.headers().contains_key(CONTENT_ENCODING)
            && !response.body().is_end_stream()
            && is_decodable(response.headers())
        {
            match hudsucker::decode_response(response) {
                Ok(response) => response,
                Err(error) => {
                    self.journal.fail(id, error.to_string());
                    return bad_gateway();
                }
            }
        } else {
            response
        };
        response.map(|body| self.record(id, Side::Response, body))
    }

    async fn handle_error(
        &mut self,
        _ctx: &HttpContext,
        error: hudsucker::hyper_util::client::legacy::Error,
    ) -> Response<Body> {
        if let Some(id) = self.exchange {
            // La cause utile (certificat, refus) est au bout de la chaîne.
            let mut message = error.to_string();
            let mut source = error.source();
            while let Some(cause) = source {
                message = cause.to_string();
                source = cause.source();
            }
            self.journal.fail(id, message);
        }
        bad_gateway()
    }

    /// Un hôte ignoré garde son TLS de bout en bout.
    async fn should_intercept_connect(
        &mut self,
        _ctx: &HttpContext,
        request: &Request<Body>,
    ) -> bool {
        !self.is_ignored(request.uri())
    }
}

pub(crate) fn bad_gateway() -> Response<Body> {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::BAD_GATEWAY;
    response
}

/// Copie un body dans le journal pendant qu'il passe.
struct Tee {
    body: Body,
    journal: Journal,
    id: u32,
    side: Side,
    done: bool,
}

impl Tee {
    fn finish(&mut self, error: Option<String>) {
        if !std::mem::replace(&mut self.done, true) {
            self.journal.body_end(self.id, self.side, error);
        }
    }
}

impl HttpBody for Tee {
    type Data = Bytes;
    type Error = hudsucker::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let polled = Pin::new(&mut self.body).poll_frame(cx);
        match &polled {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    self.journal.body(self.id, self.side, data);
                }
            }
            Poll::Ready(Some(Err(error))) => {
                let message = error.to_string();
                self.finish(Some(message));
            }
            Poll::Ready(None) => self.finish(None),
            Poll::Pending => {}
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

impl Drop for Tee {
    /// Un client qui part, ou un body de taille connue lu sans attendre sa fin.
    fn drop(&mut self) {
        self.finish(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_patterns() {
        for (pattern, host, expected) in [
            ("api.test", "API.test", true),
            ("api.test", "x.api.test", false),
            ("*.api.test", "x.y.api.test", true),
            ("*.api.test", "api.test", false),
            ("10.0.*", "10.0.3.4", true),
            ("a*b*c", "a-b-c", true),
            ("a*b*c", "a-c", false),
            ("ab*b", "ab", false),
            ("*", "any.test", true),
            ("", "any.test", false),
        ] {
            assert_eq!(matches_host(pattern, host), expected, "{pattern} {host}");
        }
    }
}
