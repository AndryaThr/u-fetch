//! Connexion d'un protocole autre que HTTP : DNS, proxy, TCP et TLS, d'après les
//! mêmes réglages que le moteur HTTP (CA, certificat client, proxy, DNS forcé).

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use uf_model::CoreError;
use uf_model::settings::{IpPreference, TlsVersion};

use crate::http::{ResolvedRequest, Timings};

/// Flux connecté, chiffré ou non.
pub(crate) trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

pub(crate) struct Connected {
    pub stream: Box<dyn Stream>,
    pub timings: Timings,
    pub remote_ip: Option<String>,
}

fn failed(message: impl std::fmt::Display) -> CoreError {
    CoreError::new("http-connect").arg("message", message.to_string())
}

/// Délai de connexion appliqué si rien n'est réglé.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Ouvre la connexion de `request` (URL `http` ou `https`), proxy compris.
pub(crate) async fn connect(
    request: &ResolvedRequest,
    alpn: &[&[u8]],
) -> Result<Connected, CoreError> {
    let limit = request
        .settings
        .connect_timeout_ms
        .filter(|ms| *ms > 0)
        .map_or(CONNECT_TIMEOUT, Duration::from_millis);
    tokio::time::timeout(limit, open(request, alpn))
        .await
        .map_err(|_| CoreError::new("http-timeout"))?
}

async fn open(request: &ResolvedRequest, alpn: &[&[u8]]) -> Result<Connected, CoreError> {
    let start = Instant::now();
    let ms = |at: Instant| at.duration_since(start).as_secs_f64() * 1000.0;
    let url = url::Url::parse(&request.url)
        .map_err(|_| CoreError::new("url-invalid").arg("url", request.url.as_str()))?;
    let host = url
        .host_str()
        .ok_or_else(|| CoreError::new("http-url-missing"))?
        .trim_matches(['[', ']'])
        .to_owned();
    let port = url.port_or_known_default().unwrap_or(80);
    let mut timings = Timings::default();
    let proxy = proxy_of(request, &host).await?;
    let (dial_host, dial_port) = match &proxy {
        Some(proxy) => (proxy.host.clone(), proxy.port),
        None => (host.clone(), port),
    };
    let addresses = resolve(request, &dial_host, dial_port).await?;
    timings.namelookup = ms(Instant::now());
    let mut tcp = None;
    let mut last = None;
    for address in addresses {
        match TcpStream::connect(address).await {
            Ok(stream) => {
                tcp = Some(stream);
                break;
            }
            Err(error) => last = Some(error),
        }
    }
    let mut tcp = tcp.ok_or_else(|| last.map_or_else(|| CoreError::new("http-dns"), failed))?;
    let _ = tcp.set_nodelay(true);
    let remote_ip = tcp.peer_addr().ok().map(|a| a.ip().to_string());
    if let Some(proxy) = &proxy {
        proxy.tunnel(&mut tcp, &host, port).await?;
    }
    timings.connect = ms(Instant::now());
    if url.scheme() != "https" {
        timings.pretransfer = timings.connect;
        return Ok(Connected {
            stream: Box::new(tcp),
            timings,
            remote_ip,
        });
    }
    let mut config = tls_config(request).await?;
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    let name = ServerName::try_from(host).map_err(|_| CoreError::new("tls-hostname"))?;
    let stream = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .map_err(|error| tls_error(&error))?;
    timings.appconnect = ms(Instant::now());
    timings.pretransfer = timings.appconnect;
    Ok(Connected {
        stream: Box::new(stream),
        timings,
        remote_ip,
    })
}

pub(crate) async fn resolve(
    request: &ResolvedRequest,
    host: &str,
    port: u16,
) -> Result<Vec<std::net::SocketAddr>, CoreError> {
    let settings = &request.settings;
    let own = format!("{host}:{port}");
    let forced = settings
        .dns_overrides
        .iter()
        .find(|o| o.host.eq_ignore_ascii_case(host) || o.host.eq_ignore_ascii_case(&own));
    let target = forced.map_or(host, |o| o.address.trim_matches(['[', ']']));
    let found = tokio::net::lookup_host((target, port))
        .await
        .map_err(|e| CoreError::new("http-dns").arg("message", e.to_string()))?;
    let wanted = settings.ip_preference.unwrap_or(IpPreference::Auto);
    let addresses: Vec<_> = found
        .filter(|address| match wanted {
            IpPreference::Auto => true,
            IpPreference::Ipv4 => address.is_ipv4(),
            IpPreference::Ipv6 => address.is_ipv6(),
        })
        .collect();
    if addresses.is_empty() {
        return Err(CoreError::new("http-dns"));
    }
    Ok(addresses)
}

struct Proxy {
    socks: bool,
    host: String,
    port: u16,
    auth: Option<(String, String)>,
}

impl Proxy {
    fn parse(text: &str) -> Result<Self, CoreError> {
        let invalid = || CoreError::new("proxy-unsupported").arg("url", text);
        let full = if text.contains("://") {
            text.to_owned()
        } else {
            format!("http://{text}")
        };
        let url = url::Url::parse(&full).map_err(|_| invalid())?;
        let socks = match url.scheme() {
            "http" => false,
            "socks5" | "socks5h" | "socks" => true,
            _ => return Err(invalid()),
        };
        let decode = |text: &str| {
            url::form_urlencoded::parse(format!("v={}", text.replace('+', "%2B")).as_bytes())
                .next()
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default()
        };
        Ok(Self {
            socks,
            host: url
                .host_str()
                .ok_or_else(invalid)?
                .trim_matches(['[', ']'])
                .to_owned(),
            port: url
                .port_or_known_default()
                .unwrap_or(if socks { 1080 } else { 80 }),
            auth: (!url.username().is_empty()).then(|| {
                (
                    decode(url.username()),
                    decode(url.password().unwrap_or_default()),
                )
            }),
        })
    }

    async fn tunnel(&self, tcp: &mut TcpStream, host: &str, port: u16) -> Result<(), CoreError> {
        if self.socks {
            self.socks5(tcp, host, port).await
        } else {
            self.http_connect(tcp, host, port).await
        }
    }

    async fn http_connect(
        &self,
        tcp: &mut TcpStream,
        host: &str,
        port: u16,
    ) -> Result<(), CoreError> {
        let host = if host.contains(':') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        let mut head = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
        if let Some((user, password)) = &self.auth {
            let token =
                base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
            head.push_str(&format!("Proxy-Authorization: Basic {token}\r\n"));
        }
        head.push_str("\r\n");
        tcp.write_all(head.as_bytes()).await.map_err(failed)?;
        // Octet par octet : la suite appartient déjà au tunnel.
        let mut answer = Vec::new();
        while !answer.ends_with(b"\r\n\r\n") {
            if answer.len() > 16 * 1024 {
                return Err(failed("proxy"));
            }
            answer.push(tcp.read_u8().await.map_err(failed)?);
        }
        let text = String::from_utf8_lossy(&answer);
        let status = text.split_whitespace().nth(1).unwrap_or_default();
        if status.starts_with('2') {
            return Ok(());
        }
        Err(CoreError::new("proxy-refused").arg("status", status))
    }

    async fn socks5(&self, tcp: &mut TcpStream, host: &str, port: u16) -> Result<(), CoreError> {
        let refused = |status: u8| CoreError::new("proxy-refused").arg("status", status);
        let method = if self.auth.is_some() { 2 } else { 0 };
        tcp.write_all(&[5, 1, method]).await.map_err(failed)?;
        let mut chosen = [0; 2];
        tcp.read_exact(&mut chosen).await.map_err(failed)?;
        if chosen != [5, method] {
            return Err(refused(chosen[1]));
        }
        let short = |text: &str| u8::try_from(text.len()).map_err(|_| failed("proxy"));
        if let Some((user, password)) = &self.auth {
            let mut out = vec![1, short(user)?];
            out.extend(user.as_bytes());
            out.push(short(password)?);
            out.extend(password.as_bytes());
            tcp.write_all(&out).await.map_err(failed)?;
            let mut answer = [0; 2];
            tcp.read_exact(&mut answer).await.map_err(failed)?;
            if answer[1] != 0 {
                return Err(refused(answer[1]));
            }
        }
        let mut out = vec![5, 1, 0, 3, short(host)?];
        out.extend(host.as_bytes());
        out.extend(port.to_be_bytes());
        tcp.write_all(&out).await.map_err(failed)?;
        let mut head = [0; 4];
        tcp.read_exact(&mut head).await.map_err(failed)?;
        if head[1] != 0 {
            return Err(refused(head[1]));
        }
        let rest = match head[3] {
            1 => 4,
            4 => 16,
            _ => usize::from(tcp.read_u8().await.map_err(failed)?),
        };
        let mut skipped = vec![0; rest + 2];
        tcp.read_exact(&mut skipped).await.map_err(failed)?;
        Ok(())
    }
}

/// Vrai si `host` se joint par un proxy.
pub(crate) async fn uses_proxy(request: &ResolvedRequest, host: &str) -> Result<bool, CoreError> {
    Ok(proxy_of(request, host).await?.is_some())
}

/// Proxy à utiliser pour `host`, dans le même ordre de priorité que le moteur HTTP.
async fn proxy_of(request: &ResolvedRequest, host: &str) -> Result<Option<Proxy>, CoreError> {
    let excluded = |list: &[String]| {
        let list = crate::proxy::exclusions(list.iter().map(String::as_str), &request.url);
        list.split(',').any(|entry| {
            entry == "*"
                || entry.eq_ignore_ascii_case(host)
                || entry
                    .strip_prefix('.')
                    .is_some_and(|suffix| host.ends_with(&format!(".{suffix}")))
        })
    };
    if let Some(proxy) = &request.proxy {
        match proxy.mode.as_str() {
            "none" => return Ok(None),
            "system" => {}
            _ => {
                let Some(url) = proxy.url.as_deref().filter(|_| !excluded(&proxy.exclude)) else {
                    return Ok(None);
                };
                let mut parsed = Proxy::parse(url)?;
                if let Some(auth) = &proxy.auth {
                    parsed.auth = Some((
                        auth.username.clone(),
                        auth.password.clone().unwrap_or_default(),
                    ));
                }
                return Ok(Some(parsed));
            }
        }
    } else {
        match request.settings.proxy.as_deref() {
            None | Some("system") => {}
            Some("none") => return Ok(None),
            Some(url) => return Proxy::parse(url).map(Some),
        }
    }
    let target = request.url.clone();
    // Un script PAC lent ne bloque pas les autres sessions.
    let system = tokio::task::spawn_blocking(move || crate::proxy::system(&target))
        .await
        .map_err(failed)?;
    if let Some(proxy) = system {
        return if excluded(&proxy.exclude) {
            Ok(None)
        } else {
            Proxy::parse(&proxy.url).map(Some)
        };
    }
    let read = |name: &str| {
        std::env::var(name)
            .or_else(|_| std::env::var(name.to_ascii_uppercase()))
            .ok()
            .filter(|value| !value.is_empty())
    };
    let scheme = if request.url.starts_with("https:") {
        "https_proxy"
    } else {
        "http_proxy"
    };
    let Some(url) = read(scheme).or_else(|| read("all_proxy")) else {
        return Ok(None);
    };
    let exclude: Vec<String> = read("no_proxy")
        .unwrap_or_default()
        .split(',')
        .map(str::to_owned)
        .collect();
    if excluded(&exclude) {
        return Ok(None);
    }
    Proxy::parse(&url).map(Some)
}

/// Accepte tout certificat : `verifyTls: false`, demandé par l'utilisateur.
#[derive(Debug)]
struct NoVerification(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for NoVerification {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = &self.0.signature_verification_algorithms;
        rustls::crypto::verify_tls12_signature(message, cert, dss, algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = &self.0.signature_verification_algorithms;
        rustls::crypto::verify_tls13_signature(message, cert, dss, algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// `ring` seul : `aws-lc-rs` demanderait `cmake` et `nasm` pour compiler. La
/// dépréciation ne vise que l'absence d'échange de clés post-quantique.
#[expect(deprecated)]
pub(crate) fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Configuration rustls de `request` ; les fichiers sont lus hors du runtime.
pub(crate) async fn tls_config(request: &ResolvedRequest) -> Result<ClientConfig, CoreError> {
    let request = request.clone();
    tokio::task::spawn_blocking(move || build_tls(&request))
        .await
        .map_err(failed)?
}

fn build_tls(request: &ResolvedRequest) -> Result<ClientConfig, CoreError> {
    let tls = |e: rustls::Error| CoreError::new("http-tls").arg("message", e.to_string());
    let provider = Arc::new(provider());
    let versions: &[&rustls::SupportedProtocolVersion] = match request.settings.tls_min_version {
        Some(TlsVersion::V1_3) => &[&rustls::version::TLS13],
        _ => rustls::ALL_VERSIONS,
    };
    let builder = ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(versions)
        .map_err(tls)?;
    let builder = if request.settings.verify_tls.unwrap_or(true) {
        let mut roots = RootCertStore::empty();
        let blocks = pem::parse_many(crate::trust::bundle(&request.ca_files)?)
            .map_err(|e| CoreError::new("http-tls").arg("message", e.to_string()))?;
        roots.add_parsable_certificates(
            blocks
                .into_iter()
                .map(|block| CertificateDer::from(block.into_contents())),
        );
        builder.with_root_certificates(roots)
    } else {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerification(provider)))
    };
    match &request.client_cert {
        None => Ok(builder.with_no_client_auth()),
        Some(cert) => {
            let (certs, key) = crate::keys::chain(cert)?;
            builder
                .with_client_auth_cert(
                    certs.into_iter().map(CertificateDer::from).collect(),
                    PrivateKeyDer::Pkcs8(key.into()),
                )
                .map_err(crate::keys::failure)
        }
    }
}

/// Échec TLS → mêmes codes que le moteur HTTP.
pub(crate) fn tls_error(error: &std::io::Error) -> CoreError {
    use rustls::{AlertDescription, CertificateError, Error};
    let inner = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<Error>());
    let code = match inner {
        Some(Error::InvalidCertificate(reason)) => match reason {
            CertificateError::Expired | CertificateError::ExpiredContext { .. } => "tls-expired",
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                "tls-hostname"
            }
            CertificateError::UnknownIssuer => "tls-unknown-ca",
            _ => "http-tls",
        },
        Some(Error::AlertReceived(
            AlertDescription::CertificateRequired
            | AlertDescription::BadCertificate
            | AlertDescription::HandshakeFailure,
        )) => "tls-client-cert",
        _ => "http-tls",
    };
    CoreError::new(code).arg("message", error.to_string())
}
