//! HTTP/3 (plan 49) : QUIC par `quinn`, trames par `h3`. La réponse suit le même
//! chemin qu'avec libcurl ([`Transfer`]) : l'appelant ne voit pas la différence.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::future::Future;
use std::io::Read;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use bytes::{Buf, Bytes};
use curl::easy::Handler;
use quinn::crypto::rustls::QuicClientConfig;
use rustls::pki_types::CertificateDer;
use tokio::sync::Notify;
use uf_model::CoreError;
use uf_model::settings::HttpVersion;
use url::Url;

use crate::auth::CurlAuthKind;
use crate::body::BodyStore;
use crate::http::{
    ExecEvent, ExecId, Header, Live, Measured, PartValue, RequestBody, ResolvedRequest, Sink,
    Timings, Transfer, conclude, report_phases,
};
use crate::inspect::{Certificate, ConnectionInfo, InspectKind, Inspections, TlsInfo};
use crate::net;

/// Délai de connexion si rien n'est réglé.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Un service annoncé par `Alt-Svc` qui tarde laisse la place à libcurl.
const ALT_TIMEOUT: Duration = Duration::from_secs(3);
/// Écart entre deux adresses essayées (RFC 8305).
const NEXT_ADDRESS: Duration = Duration::from_millis(250);
/// Comme libcurl.
const MAX_REDIRECTS: u32 = 30;
const MAX_POOL: usize = 8;
const CHUNK: usize = 64 * 1024;

type SendRequest = h3::client::SendRequest<h3_quinn::OpenStreams, Bytes>;

/// Service HTTP/3 annoncé par une origine (`Alt-Svc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Alternative {
    host: Option<String>,
    port: u16,
    until: Instant,
}

/// Lit `h3=":443"; ma=86400` ; `Some(None)` : l'origine annule ses annonces.
fn parse_alt_svc(value: &str, now: Instant) -> Option<Option<Alternative>> {
    if value.trim().eq_ignore_ascii_case("clear") {
        return Some(None);
    }
    value.split(',').find_map(|entry| {
        let mut parts = entry.split(';').map(str::trim);
        let authority = parts.next()?.strip_prefix("h3=")?.trim_matches('"');
        let (host, port) = authority.rsplit_once(':')?;
        let age = parts
            .find_map(|part| part.strip_prefix("ma="))
            .and_then(|age| age.trim_matches('"').parse().ok())
            .unwrap_or(86_400);
        Some(Some(Alternative {
            host: (!host.is_empty()).then(|| host.trim_matches(['[', ']']).to_owned()),
            port: port.parse().ok()?,
            until: now.checked_add(Duration::from_secs(age))?,
        }))
    })
}

/// Annonces `Alt-Svc` reçues, par origine, le temps de l'application.
#[derive(Debug, Clone, Default)]
pub(crate) struct Alternatives(Arc<Mutex<HashMap<String, Alternative>>>);

impl Alternatives {
    fn known(&self) -> MutexGuard<'_, HashMap<String, Alternative>> {
        self.0.lock().expect("verrou")
    }

    fn origin(url: &str) -> Option<String> {
        let url = Url::parse(url).ok().filter(|url| url.scheme() == "https")?;
        Some(url.origin().ascii_serialization())
    }

    /// Retient ce qu'annonce la réponse de `url`.
    pub fn learn(&self, url: &str, headers: &[Header]) {
        let Some(header) = headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case("alt-svc"))
        else {
            return;
        };
        let (Some(origin), Some(found)) = (
            Self::origin(url),
            parse_alt_svc(&header.value, Instant::now()),
        ) else {
            return;
        };
        match found {
            Some(alternative) => self.known().insert(origin, alternative),
            None => self.known().remove(&origin),
        };
    }

    fn of(&self, url: &str) -> Option<Alternative> {
        self.known()
            .get(&Self::origin(url)?)
            .filter(|found| found.until > Instant::now())
            .cloned()
    }

    fn forget(&self, url: &str) {
        if let Some(origin) = Self::origin(url) {
            self.known().remove(&origin);
        }
    }
}

/// Chemin choisi pour un envoi.
pub(crate) enum Route {
    Curl,
    /// HTTP/3 demandé.
    Quic,
    /// HTTP/3 annoncé par le serveur ; libcurl prend le relais s'il ne répond pas.
    Offered(Alternative),
}

fn unsupported(feature: &str) -> CoreError {
    CoreError::new("http3-unsupported").arg("feature", feature)
}

/// Ce que la requête demande et qu'HTTP/3 ne sait pas faire (proxy à part).
fn missing(request: &ResolvedRequest) -> Option<&'static str> {
    let secure = Url::parse(&request.url).is_ok_and(|url| url.scheme() == "https");
    match &request.digest {
        _ if !secure => Some("http://"),
        Some(auth) => Some(match auth.kind {
            CurlAuthKind::Digest => "Digest",
            CurlAuthKind::Ntlm => "NTLM",
            CurlAuthKind::Negotiate => "Negotiate",
        }),
        None => None,
    }
}

/// Envoi en cours.
#[derive(Default)]
struct Control {
    cancel: Notify,
    resume: Notify,
}

/// Connexion ouverte, partagée par les envois de même origine et de mêmes réglages.
#[derive(Clone)]
struct Pooled {
    send: SendRequest,
    quic: quinn::Connection,
    local: Option<SocketAddr>,
    tls: TlsInfo,
}

struct Shared {
    store: BodyStore,
    inspections: Inspections,
    active: Mutex<HashMap<ExecId, Arc<Control>>>,
    /// Envois rendus à libcurl et annulés avant qu'il ne les reçoive.
    cancelled: Mutex<HashSet<ExecId>>,
    pool: Mutex<HashMap<String, Pooled>>,
    endpoints: [OnceLock<quinn::Endpoint>; 2],
}

/// Envois HTTP/3 ; le runtime ne démarre qu'au premier.
pub(crate) struct Quic {
    shared: Arc<Shared>,
    runtime: OnceLock<tokio::runtime::Runtime>,
    pub alternatives: Alternatives,
}

/// Envoi rendu à libcurl.
pub(crate) type Fallback = Box<dyn FnOnce(ResolvedRequest, Sink, Option<Live>) + Send>;

impl Quic {
    pub fn new(store: BodyStore, inspections: Inspections, alternatives: Alternatives) -> Self {
        Self {
            shared: Arc::new(Shared {
                store,
                inspections,
                active: Mutex::default(),
                cancelled: Mutex::default(),
                pool: Mutex::default(),
                endpoints: Default::default(),
            }),
            runtime: OnceLock::new(),
            alternatives,
        }
    }

    pub fn route(&self, request: &ResolvedRequest) -> Route {
        match request.settings.http_version.unwrap_or(HttpVersion::Auto) {
            HttpVersion::V3 => Route::Quic,
            HttpVersion::Auto
                if request.settings.use_alt_svc == Some(true) && missing(request).is_none() =>
            {
                self.alternatives
                    .of(&request.url)
                    .map_or(Route::Curl, Route::Offered)
            }
            _ => Route::Curl,
        }
    }

    pub fn send(
        &self,
        id: ExecId,
        request: ResolvedRequest,
        sink: Sink,
        live: Option<Live>,
        offered: Option<(Alternative, Fallback)>,
    ) {
        let runtime = self.runtime.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("uf-http3")
                .enable_all()
                .build()
                .expect("runtime HTTP/3")
        });
        let control = Arc::new(Control::default());
        self.shared.active().insert(id, control.clone());
        let shared = self.shared.clone();
        let alternatives = self.alternatives.clone();
        runtime.spawn(async move {
            shared
                .run(id, request, sink, live, offered, &control, &alternatives)
                .await;
            shared.active().remove(&id);
        });
    }

    /// Vrai si l'envoi `id` passait par HTTP/3.
    pub fn cancel(&self, id: ExecId) -> bool {
        let active = self.shared.active();
        if let Some(control) = active.get(&id) {
            self.shared.cancelled.lock().expect("verrou").insert(id);
            control.cancel.notify_one();
        }
        active.contains_key(&id)
    }

    pub fn resume(&self, id: ExecId) -> bool {
        let active = self.shared.active();
        if let Some(control) = active.get(&id) {
            control.resume.notify_one();
        }
        active.contains_key(&id)
    }
}

impl Drop for Quic {
    fn drop(&mut self) {
        for control in self.shared.active().values() {
            control.cancel.notify_one();
        }
        if let Some(runtime) = self.runtime.take() {
            for endpoint in self.shared.endpoints.iter().filter_map(OnceLock::get) {
                endpoint.close(0u32.into(), b"");
            }
            runtime.shutdown_timeout(Duration::from_millis(500));
        }
    }
}

/// Échec d'une connexion annoncée : l'envoi n'a pas commencé.
struct NotReached;

impl Shared {
    fn active(&self) -> MutexGuard<'_, HashMap<ExecId, Arc<Control>>> {
        self.active.lock().expect("verrou")
    }

    #[allow(clippy::too_many_arguments)]
    async fn run(
        &self,
        id: ExecId,
        mut request: ResolvedRequest,
        sink: Sink,
        live: Option<Live>,
        offered: Option<(Alternative, Fallback)>,
        control: &Control,
        alternatives: &Alternatives,
    ) {
        let (alternative, mut fallback) = offered.unzip();
        let mut transfer = Transfer::new(id, &mut request, None, sink, live);
        loop {
            let mut measured = Measured::default();
            let outcome = tokio::select! {
                biased;
                () = control.cancel.notified() => None,
                outcome = limited(
                    &request,
                    self.exchange(&request, alternative.as_ref(), &mut transfer, &mut measured, control),
                ) => Some(outcome),
            };
            let result = match outcome {
                None => {
                    self.cancelled.lock().expect("verrou").remove(&id);
                    return (transfer.sink)(ExecEvent::Cancelled);
                }
                Some(Err(Some(NotReached))) => {
                    alternatives.forget(&request.url);
                    let Some(fallback) = fallback.take() else {
                        return;
                    };
                    // Sous le verrou : une annulation arrive avant, ou à libcurl.
                    let mut active = self.active();
                    if self.cancelled.lock().expect("verrou").remove(&id) {
                        return (transfer.sink)(ExecEvent::Cancelled);
                    }
                    if let Some(graphql) = transfer.graphql.take() {
                        request.graphql = Some(Box::new(crate::http::GraphqlSend {
                            fallback: graphql.fallback.map(|(full, _)| full),
                        }));
                    }
                    let sink = std::mem::replace(&mut transfer.sink, Box::new(|_| {}));
                    fallback(request, sink, transfer.live.take());
                    active.remove(&id);
                    return;
                }
                Some(Err(None)) => Err(CoreError::new("http-timeout")),
                Some(Ok(result)) => result,
            };
            if let Some(recorder) = transfer.recorder.take() {
                let tls = measured.tls.take();
                let connection = std::mem::take(&mut measured.connection);
                self.inspections
                    .insert(id, recorder.finish(connection, tls));
            }
            let (event, again) = conclude(id, &mut transfer, result, measured, &self.store);
            if let ExecEvent::Done { meta } = &event {
                alternatives.learn(&meta.url, &meta.headers);
            }
            let Some((mut full, _)) = again else {
                self.cancelled.lock().expect("verrou").remove(&id);
                return (transfer.sink)(event);
            };
            // Requête persistée inconnue du serveur : la requête entière.
            let set_cookies = std::mem::take(&mut transfer.set_cookies);
            let sink = std::mem::replace(&mut transfer.sink, Box::new(|_| {}));
            let live = transfer.live.take();
            full.inspect = request.inspect.clone();
            transfer = Transfer::new(id, &mut full, None, sink, live);
            transfer.set_cookies = set_cookies;
            request = full;
        }
    }

    /// Échange complet, redirections comprises. `Err` : rien n'est parti.
    async fn exchange(
        &self,
        request: &ResolvedRequest,
        alternative: Option<&Alternative>,
        transfer: &mut Transfer,
        measured: &mut Measured,
        control: &Control,
    ) -> Result<Result<(), CoreError>, NotReached> {
        let start = Instant::now();
        let mut request = request.clone();
        loop {
            measured.url.clone_from(&request.url);
            let opened = self.connect(&request, alternative, start, measured).await;
            let connection = match opened {
                Ok(connection) => connection,
                Err(_) if alternative.is_some() && measured.redirects == 0 => {
                    return Err(NotReached);
                }
                Err(error) => return Ok(Err(error)),
            };
            let timings = &measured.timings;
            let step = |ms: f64| Some(Duration::from_secs_f64(ms / 1000.0));
            report_phases(
                transfer,
                [
                    step(timings.namelookup),
                    step(timings.connect),
                    step(timings.appconnect),
                ],
            );
            let answer = round_trip(connection, &request, transfer, start, measured, control);
            match answer.await {
                Err(error) => return Ok(Err(error)),
                Ok(None) => {
                    measured.timings.total = since(start);
                    return Ok(Ok(()));
                }
                Ok(Some(location)) => {
                    measured.redirects += 1;
                    let max = request.settings.max_redirects.unwrap_or(MAX_REDIRECTS);
                    if measured.redirects > max {
                        return Ok(Err(CoreError::new("http-too-many-redirects")
                            .arg("message", max.to_string())));
                    }
                    redirect(&mut request, location, transfer.status);
                }
            }
        }
    }

    /// Connexion de la réserve, ou nouvelle.
    async fn connect(
        &self,
        request: &ResolvedRequest,
        alternative: Option<&Alternative>,
        start: Instant,
        measured: &mut Measured,
    ) -> Result<Pooled, CoreError> {
        if let Some(feature) = missing(request) {
            return Err(unsupported(feature));
        }
        let url = parse(&request.url)?;
        let host = url
            .host_str()
            .ok_or_else(|| CoreError::new("http-url-missing"))?
            .trim_matches(['[', ']'])
            .to_owned();
        if net::uses_proxy(request, &host).await? {
            return Err(unsupported("proxy"));
        }
        let (dial, port) = match alternative {
            Some(found) => (
                found.host.clone().unwrap_or_else(|| host.clone()),
                found.port,
            ),
            None => (host.clone(), url.port_or_known_default().unwrap_or(443)),
        };
        let settings = &request.settings;
        let key = format!(
            "{host}|{dial}:{port}|{:?}|{:?}|{:?}|{:?}|{:?}",
            settings.verify_tls,
            settings.dns_overrides,
            settings.ip_preference,
            request.ca_files,
            request.client_cert
        );
        let kept = self.pool.lock().expect("verrou").get(&key).cloned();
        if let Some(found) = kept.filter(|found| found.quic.close_reason().is_none()) {
            measured.reached(&found, true);
            measured.timings.pretransfer = since(start);
            return Ok(found);
        }
        let limit = settings
            .connect_timeout_ms
            .filter(|ms| *ms > 0)
            .map_or(CONNECT_TIMEOUT, Duration::from_millis);
        let limit = if alternative.is_some() {
            limit.min(ALT_TIMEOUT)
        } else {
            limit
        };
        let open = async {
            let addresses = net::resolve(request, &dial, port).await?;
            let mut timings = Timings {
                namelookup: since(start),
                ..Timings::default()
            };
            let (quic, local) = self.handshake(request, &host, addresses).await?;
            timings.connect = since(start);
            timings.appconnect = timings.connect;
            timings.pretransfer = timings.connect;
            let (mut driver, send) = h3::client::new(h3_quinn::Connection::new(quic.clone()))
                .await
                .map_err(failed)?;
            tokio::spawn(async move {
                std::future::poll_fn(|cx| driver.poll_close(cx)).await;
            });
            measured.timings = timings;
            let tls = tls_info(&quic);
            Ok(Pooled {
                send,
                quic,
                local,
                tls,
            })
        };
        let opened: Pooled = tokio::time::timeout(limit, open)
            .await
            .map_err(|_| CoreError::new("http-timeout"))??;
        measured.reached(&opened, false);
        let mut pool = self.pool.lock().expect("verrou");
        pool.retain(|_, other| other.quic.close_reason().is_none());
        if pool.len() >= MAX_POOL
            && let Some(old) = pool.keys().next().cloned()
        {
            pool.remove(&old);
        }
        pool.insert(key, opened.clone());
        Ok(opened)
    }

    /// Essaie les adresses en décalé ; la première qui répond l'emporte.
    async fn handshake(
        &self,
        request: &ResolvedRequest,
        host: &str,
        addresses: Vec<SocketAddr>,
    ) -> Result<(quinn::Connection, Option<SocketAddr>), CoreError> {
        let mut tls = net::tls_config(request).await?;
        tls.alpn_protocols = vec![b"h3".to_vec()];
        let crypto = QuicClientConfig::try_from(tls)
            .map_err(|e| CoreError::new("http-tls").arg("message", e.to_string()))?;
        let config = quinn::ClientConfig::new(Arc::new(crypto));
        let mut attempts = tokio::task::JoinSet::new();
        for (rank, address) in addresses.into_iter().enumerate() {
            let endpoint = self.endpoint(address.is_ipv6())?;
            let (config, host) = (config.clone(), host.to_owned());
            attempts.spawn(async move {
                tokio::time::sleep(NEXT_ADDRESS * rank as u32).await;
                let connection = endpoint
                    .connect_with(config, address, &host)
                    .map_err(failed)?
                    .await
                    .map_err(|error| connection_error(&error))?;
                Ok::<_, CoreError>((connection, endpoint.local_addr().ok()))
            });
        }
        let mut last = CoreError::new("http-dns");
        while let Some(done) = attempts.join_next().await {
            match done.map_err(failed)? {
                Ok(found) => return Ok(found),
                // Le serveur a répondu : une autre adresse n'y changerait rien.
                Err(error) if error.code != "http-connect" => return Err(error),
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    fn endpoint(&self, v6: bool) -> Result<quinn::Endpoint, CoreError> {
        let slot = &self.endpoints[usize::from(v6)];
        if let Some(endpoint) = slot.get() {
            return Ok(endpoint.clone());
        }
        let any: SocketAddr = if v6 {
            (Ipv6Addr::UNSPECIFIED, 0).into()
        } else {
            (Ipv4Addr::UNSPECIFIED, 0).into()
        };
        let endpoint = quinn::Endpoint::client(any).map_err(failed)?;
        Ok(slot.get_or_init(|| endpoint).clone())
    }
}

impl Measured {
    fn reached(&mut self, pooled: &Pooled, reused: bool) {
        let remote = pooled.quic.remote_address();
        self.remote_ip = Some(remote.ip().to_string());
        self.connection = ConnectionInfo {
            remote_ip: self.remote_ip.clone(),
            remote_port: Some(remote.port()),
            local_ip: pooled.quic.local_ip().map(|ip| ip.to_string()),
            local_port: pooled.local.map(|address| address.port()),
            reused,
        };
        self.tls = Some(pooled.tls.clone());
    }
}

/// `timeoutMs` porte sur l'envoi entier.
async fn limited<T>(
    request: &ResolvedRequest,
    exchange: impl Future<Output = Result<T, NotReached>>,
) -> Result<T, Option<NotReached>> {
    match request.settings.timeout_ms.filter(|ms| *ms > 0) {
        None => exchange.await.map_err(Some),
        Some(ms) => tokio::time::timeout(Duration::from_millis(ms), exchange)
            .await
            .map_err(|_| None)?
            .map_err(Some),
    }
}

fn since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn failed(error: impl std::fmt::Display) -> CoreError {
    CoreError::new("http-failed").arg("message", error.to_string())
}

fn parse(url: &str) -> Result<Url, CoreError> {
    Url::parse(url).map_err(|_| CoreError::new("url-invalid").arg("url", url))
}

/// Échec de la connexion QUIC → mêmes codes que libcurl.
fn connection_error(error: &quinn::ConnectionError) -> CoreError {
    let message = error.to_string();
    let code = match error {
        // 0x100 + alerte TLS (RFC 9001, §4.8), la nôtre puis celle du serveur.
        quinn::ConnectionError::TransportError(e) if u64::from(e.code) & !0xff == 0x100 => {
            if message.contains("UnknownIssuer") {
                "tls-unknown-ca"
            } else if message.contains("Expired") || message.contains("expired") {
                "tls-expired"
            } else if message.contains("NotValidForName") || message.contains("not valid for name")
            {
                "tls-hostname"
            } else {
                "http-tls"
            }
        }
        quinn::ConnectionError::ConnectionClosed(close) => {
            client_certificate(u64::from(close.error_code)).unwrap_or("http-connect")
        }
        _ => "http-connect",
    };
    CoreError::new(code).arg("message", message)
}

/// Alertes d'un serveur qui refuse, ou attend, un certificat client.
fn client_certificate(code: u64) -> Option<&'static str> {
    match code {
        0x174 | 0x12a | 0x128 => Some("tls-client-cert"),
        code if code & !0xff == 0x100 => Some("http-tls"),
        _ => None,
    }
}

fn tls_info(quic: &quinn::Connection) -> TlsInfo {
    let alpn = quic
        .handshake_data()
        .and_then(|data| data.downcast::<quinn::crypto::rustls::HandshakeData>().ok())
        .and_then(|data| data.protocol)
        .map(|name| String::from_utf8_lossy(&name).into_owned());
    let certificates = quic
        .peer_identity()
        .and_then(|chain| chain.downcast::<Vec<CertificateDer<'static>>>().ok())
        .map(|chain| {
            chain
                .iter()
                .filter_map(|der| Certificate::parse(der))
                .collect()
        })
        .unwrap_or_default();
    TlsInfo {
        // QUIC n'admet que TLS 1.3 (RFC 9001, §4.2).
        version: Some("TLSv1.3".into()),
        cipher: None,
        alpn,
        certificates,
    }
}

/// Suite d'une redirection, avec les règles de libcurl.
fn redirect(request: &mut ResolvedRequest, location: Url, status: u16) {
    let settings = &request.settings;
    let keep = settings.keep_method_on_redirect.unwrap_or(false);
    let method = request.method.trim().to_ascii_uppercase();
    let to_get = match status {
        301 | 302 => method == "POST",
        303 => method != "GET" && method != "HEAD",
        _ => false,
    };
    if to_get && !keep {
        request.method = "GET".into();
        request.body = RequestBody::None;
        request.headers.retain(|header| {
            !header.name.eq_ignore_ascii_case("content-type")
                && !header.name.eq_ignore_ascii_case("content-encoding")
        });
    }
    let previous = Url::parse(&request.url).ok();
    let same = previous
        .as_ref()
        .is_some_and(|previous| previous.origin() == location.origin());
    let trusted = same || settings.auth_on_redirect.unwrap_or(false);
    let referer = !settings.remove_referer.unwrap_or(true);
    request.headers.retain(|header| {
        let named = |name: &str| header.name.eq_ignore_ascii_case(name);
        (trusted || !(named("authorization") || named("cookie")))
            && (same || !named("host"))
            && !(referer && named("referer"))
    });
    if referer && let Some(mut previous) = previous {
        let _ = previous.set_username("");
        let _ = previous.set_password(None);
        previous.set_fragment(None);
        request.headers.push(Header::new("Referer", previous));
    }
    request.url = location.into();
}

/// Morceau d'un body à envoyer.
enum Piece {
    Bytes(Bytes),
    File(File, u64),
}

/// Body en morceaux, et le `Content-Type` qu'il impose.
fn pieces(body: &RequestBody) -> Result<(Vec<Piece>, Option<String>), CoreError> {
    let open = |path: &std::path::Path| {
        let failed = |e: std::io::Error| crate::http::body_file_error(path, &e);
        let file = File::open(path).map_err(failed)?;
        let len = file.metadata().map_err(failed)?.len();
        Ok(Piece::File(file, len))
    };
    let parts = match body {
        RequestBody::None => return Ok((Vec::new(), None)),
        RequestBody::Bytes(bytes) => {
            return Ok((vec![Piece::Bytes(bytes.clone().into())], None));
        }
        RequestBody::File(path) => return Ok((vec![open(path)?], None)),
        RequestBody::Form(parts) => parts,
    };
    let boundary = boundary();
    let quote = |text: &str| {
        text.replace('"', "%22")
            .replace('\r', "%0D")
            .replace('\n', "%0A")
    };
    let mut out = Vec::new();
    for part in parts {
        let mut head = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"",
            quote(&part.name)
        );
        let (content, default) = match &part.value {
            PartValue::Text(text) => (Piece::Bytes(text.clone().into_bytes().into()), None),
            PartValue::File(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                head.push_str(&format!("; filename=\"{}\"", quote(&name)));
                (open(path)?, Some("application/octet-stream"))
            }
        };
        if let Some(kind) = part.content_type.as_deref().or(default) {
            head.push_str(&format!("\r\nContent-Type: {kind}"));
        }
        head.push_str("\r\n\r\n");
        out.push(Piece::Bytes(head.into()));
        out.push(content);
        out.push(Piece::Bytes(Bytes::from_static(b"\r\n")));
    }
    out.push(Piece::Bytes(format!("--{boundary}--\r\n").into()));
    Ok((
        out,
        Some(format!("multipart/form-data; boundary={boundary}")),
    ))
}

fn boundary() -> String {
    use std::hash::{BuildHasher, RandomState};
    let random = || RandomState::new().hash_one(Instant::now());
    format!("----ufetch{:016x}{:016x}", random(), random())
}

/// Requête prête pour `h3` ; `length` : taille du body, s'il y en a un.
fn head(
    request: &ResolvedRequest,
    length: Option<u64>,
    form: Option<String>,
) -> Result<http::Request<()>, CoreError> {
    let url = parse(&request.url)?;
    let has = |name: &str| {
        request
            .headers
            .iter()
            .any(|header| header.name.eq_ignore_ascii_case(name))
    };
    let host = request
        .headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case("host") && !header.value.is_empty())
        .map(|header| header.value.clone())
        .unwrap_or_else(|| url[url::Position::BeforeHost..url::Position::AfterPort].to_owned());
    let target = &url[url::Position::BeforePath..url::Position::AfterQuery];
    let mut builder = http::Request::builder()
        .method(request.method.trim().to_ascii_uppercase().as_str())
        .uri(format!("https://{host}{target}"))
        .version(http::Version::HTTP_3);
    for header in &request.headers {
        let name = header.name.to_ascii_lowercase();
        // Propres à une connexion HTTP/1.1 (RFC 9114, §4.2), ou calculés ici.
        let skipped = matches!(
            name.as_str(),
            "host"
                | "connection"
                | "keep-alive"
                | "proxy-connection"
                | "transfer-encoding"
                | "upgrade"
                | "expect"
                | "content-length"
        ) || (name == "content-type" && form.is_some())
            || (name == "te" && !header.value.eq_ignore_ascii_case("trailers"));
        if !skipped {
            let value = http::HeaderValue::from_bytes(header.value.as_bytes()).map_err(failed)?;
            builder = builder.header(name, value);
        }
    }
    if !has("accept") {
        builder = builder.header("accept", "*/*");
    }
    if request.settings.decompress.unwrap_or(true) && !has("accept-encoding") {
        builder = builder.header("accept-encoding", "gzip, deflate, br");
    }
    if !url.username().is_empty() && !has("authorization") {
        let decode = |text: &str| {
            url::form_urlencoded::parse(format!("v={}", text.replace('+', "%2B")).as_bytes())
                .next()
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default()
        };
        let pair = format!(
            "{}:{}",
            decode(url.username()),
            decode(url.password().unwrap_or_default())
        );
        let token = base64::engine::general_purpose::STANDARD.encode(pair);
        builder = builder.header("authorization", format!("Basic {token}"));
    }
    if let Some(kind) = form {
        builder = builder.header("content-type", kind);
    }
    if let Some(length) = length {
        builder = builder.header("content-length", length);
    }
    builder.body(()).map_err(failed)
}

/// Une requête et sa réponse, sur sa propre paire de flux. Renvoie l'adresse
/// suivante si la réponse est une redirection à suivre.
async fn round_trip(
    mut connection: Pooled,
    request: &ResolvedRequest,
    transfer: &mut Transfer,
    start: Instant,
    measured: &mut Measured,
    control: &Control,
) -> Result<Option<Url>, CoreError> {
    let (pieces, form) = pieces(&request.body)?;
    let length = (request.body != RequestBody::None).then(|| {
        pieces
            .iter()
            .map(|piece| match piece {
                Piece::Bytes(bytes) => bytes.len() as u64,
                Piece::File(_, len) => *len,
            })
            .sum()
    });
    let head = head(request, length, form)?;
    if let Some(recorder) = transfer.recorder.as_mut() {
        let mut text = format!(
            "{} {} HTTP/3\r\nHost: {}\r\n",
            head.method(),
            head.uri()
                .path_and_query()
                .map_or("/", http::uri::PathAndQuery::as_str),
            head.uri().authority().map_or("", |a| a.as_str()),
        );
        for (name, value) in head.headers() {
            text.push_str(&format!(
                "{name}: {}\r\n",
                String::from_utf8_lossy(value.as_bytes())
            ));
        }
        text.push_str("\r\n");
        recorder.bytes(InspectKind::Headers, true, text.as_bytes());
        for piece in &pieces {
            if let Piece::Bytes(bytes) = piece {
                recorder.bytes(InspectKind::Data, true, bytes);
            }
        }
    }
    let stream = connection.send.send_request(head).await.map_err(failed)?;
    let (mut tx, mut rx) = stream.split();
    let sent = AtomicU64::new(0);
    // Le serveur peut répondre sans tout lire : seul un fichier local illisible
    // interrompt l'échange.
    let upload = async {
        let result: Result<(), Option<CoreError>> = async {
            let mut push = async |bytes: Bytes| {
                let len = bytes.len() as u64;
                tx.send_data(bytes).await.map_err(|_| None)?;
                sent.fetch_add(len, Ordering::Relaxed);
                Ok::<_, Option<CoreError>>(())
            };
            for piece in pieces {
                match piece {
                    Piece::Bytes(bytes) if bytes.is_empty() => {}
                    Piece::Bytes(bytes) => push(bytes).await?,
                    Piece::File(mut file, _) => loop {
                        let mut chunk = vec![0; CHUNK];
                        let read = file.read(&mut chunk).map_err(|e| {
                            Some(CoreError::new("http-body-file").arg("message", e.to_string()))
                        })?;
                        if read == 0 {
                            break;
                        }
                        chunk.truncate(read);
                        push(chunk.into()).await?;
                    },
                }
            }
            tx.finish().await.map_err(|_| None)
        }
        .await;
        match result {
            Err(Some(error)) => error,
            _ => std::future::pending().await,
        }
    };
    let download = async {
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        let up = || sent.load(Ordering::Relaxed) as f64;
        let response = {
            let response = rx.recv_response();
            tokio::pin!(response);
            loop {
                tokio::select! {
                    response = &mut response => break response.map_err(failed)?,
                    _ = tick.tick() => {
                        transfer.progress(0.0, 0.0, 0.0, up());
                    }
                }
            }
        };
        measured.timings.starttransfer = since(start);
        let status = response.status();
        transfer.header(format!("HTTP/3 {}\r\n", status.as_u16()).as_bytes());
        let mut text = format!("HTTP/3 {}\r\n", status.as_u16());
        for (name, value) in response.headers() {
            let line = [name.as_str().as_bytes(), b": ", value.as_bytes(), b"\r\n"].concat();
            transfer.header(&line);
            text.push_str(&String::from_utf8_lossy(&line));
        }
        text.push_str("\r\n");
        if let Some(recorder) = transfer.recorder.as_mut() {
            recorder.bytes(InspectKind::Headers, false, text.as_bytes());
        }
        transfer.header(b"\r\n");
        let location = response
            .headers()
            .get("location")
            .filter(|_| {
                matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308)
                    && request.settings.follow_redirects.unwrap_or(true)
            })
            .and_then(|value| value.to_str().ok())
            .and_then(|value| Url::parse(&request.url).ok()?.join(value).ok());
        if location.is_some() {
            // Le body d'une redirection suivie n'intéresse personne.
            rx.stop_sending(h3::error::Code::H3_REQUEST_CANCELLED);
            return Ok(location);
        }
        let mut down = 0u64;
        while let Some(mut data) = rx.recv_data().await.map_err(failed)? {
            let data = data.copy_to_bytes(data.remaining());
            down += data.len() as u64;
            if let Some(recorder) = transfer.recorder.as_mut() {
                recorder.bytes(InspectKind::Data, false, &data);
            }
            loop {
                match transfer.write(&data) {
                    // L'appelant est débordé : il préviendra.
                    Err(_) => control.resume.notified().await,
                    // Écriture impossible : l'erreur est gardée par `transfer`.
                    Ok(0) if !data.is_empty() => return Ok(None),
                    Ok(_) => break,
                }
            }
            transfer.progress(0.0, down as f64, 0.0, up());
        }
        Ok(None)
    };
    tokio::select! {
        result = download => result,
        error = upload => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_alt_svc() {
        let now = Instant::now();
        let found = parse_alt_svc(r#"h2=":443", h3="alt.test:8443"; ma=60, h3-29=":443""#, now);
        assert_eq!(
            found,
            Some(Some(Alternative {
                host: Some("alt.test".into()),
                port: 8443,
                until: now + Duration::from_secs(60),
            }))
        );
        assert_eq!(parse_alt_svc("clear", now), Some(None));
        assert_eq!(parse_alt_svc(r#"h2=":443""#, now), None);
    }
}
