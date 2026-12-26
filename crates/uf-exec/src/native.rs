//! Moteur HTTP de bureau : un thread possède un `curl::multi::Multi` et toutes les
//! poignées ; l'API lui parle par canal et le réveille (`MultiWaker`). Connexions,
//! cache DNS et sessions TLS sont partagés par le multi entre les envois.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use curl::easy::{
    Auth as CurlAuth, Easy2, Form, Handler, HttpVersion as CurlHttp, InfoType, IpResolve, List,
    PostRedirections, ReadError, SslOpt, SslVersion, WriteError,
};
use curl::multi::{Easy2Handle, Multi, MultiWaker};
use uf_model::CoreError;
use uf_model::settings::{HttpVersion, IpPreference, RequestDefaults, TlsVersion};

use crate::body::{BodyStore, Destination};
use crate::http::{
    ExecEvent, ExecId, Header, Live, Measured, PartValue, Received, RequestBody, ResolvedRequest,
    Sink, Timings, Transfer, body_file_error, conclude, ms, report_phases,
};
use crate::http3::{Alternatives, Quic, Route};
use crate::inspect::{Certificate, ConnectionInfo, InspectKind, Inspections, TlsInfo};
use crate::proxy::SystemProxy;

enum Command {
    Send(
        ExecId,
        Box<ResolvedRequest>,
        Option<SystemProxy>,
        Sink,
        Option<Live>,
    ),
    Cancel(ExecId),
    Resume(ExecId),
    Accept(ExecId, Option<Destination>),
    Stop,
}

/// Moteur de libcurl, et HTTP/3 à côté.
pub(crate) struct Backend {
    tx: mpsc::Sender<Command>,
    waker: MultiWaker,
    quic: Quic,
    thread: Option<JoinHandle<()>>,
}

impl Backend {
    /// Démarre le thread du moteur.
    pub fn start(store: BodyStore, inspections: Inspections) -> Self {
        let (tx, rx) = mpsc::channel();
        let (waker_tx, waker_rx) = mpsc::channel();
        let alternatives = Alternatives::default();
        let shared = Shared {
            store: store.clone(),
            inspections: inspections.clone(),
            alternatives: alternatives.clone(),
        };
        crate::curl_info::trace_frames();
        let thread = std::thread::Builder::new()
            .name("uf-http".into())
            .spawn(move || {
                let multi = Multi::new();
                let _ = waker_tx.send(multi.waker());
                run(multi, rx, shared);
            })
            .expect("thread du moteur HTTP");
        let waker = waker_rx.recv().expect("réveil du moteur HTTP");
        Self {
            tx,
            waker,
            quic: Quic::new(store, inspections, alternatives),
            thread: Some(thread),
        }
    }

    fn command(&self, command: Command) {
        if self.tx.send(command).is_ok() {
            let _ = self.waker.wakeup();
        }
    }

    /// Confie l'envoi à libcurl ou à HTTP/3.
    pub fn send(&self, id: ExecId, request: ResolvedRequest, sink: Sink, live: Option<Live>) {
        let offered = match self.quic.route(&request) {
            Route::Quic => None,
            Route::Offered(alternative) => {
                let (tx, waker) = (self.tx.clone(), self.waker.clone());
                let back = move |request: ResolvedRequest, sink: Sink, live: Option<Live>| {
                    let proxy = system_proxy(&request);
                    let command = Command::Send(id, Box::new(request), proxy, sink, live);
                    if tx.send(command).is_ok() {
                        let _ = waker.wakeup();
                    }
                };
                Some((alternative, Box::new(back) as crate::http3::Fallback))
            }
            Route::Curl => {
                // Ici et non dans le moteur : un script PAC lent retarderait les autres envois.
                let proxy = system_proxy(&request);
                return self.command(Command::Send(id, Box::new(request), proxy, sink, live));
            }
        };
        self.quic.send(id, request, sink, live, offered);
    }

    /// Reprend une réception suspendue.
    pub fn resume(&self, id: ExecId) {
        if !self.quic.resume(id) {
            self.command(Command::Resume(id));
        }
    }

    pub fn accept(&self, id: ExecId, destination: Option<Destination>) {
        if let Err(destination) = self.quic.accept(id, destination) {
            self.command(Command::Accept(id, destination));
        }
    }

    pub fn cancel(&self, id: ExecId) {
        if !self.quic.cancel(id) {
            self.command(Command::Cancel(id));
        }
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        self.command(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Envoi à refaire sous le même identifiant.
struct Again {
    request: ResolvedRequest,
    proxy: Option<SystemProxy>,
    sink: Sink,
    live: Option<Live>,
    set_cookies: Vec<Header>,
}

/// Transfert de libcurl : la réponse, et ce que la poignée doit garder.
struct CurlTransfer {
    transfer: Transfer,
    attached: Attached,
    /// Session Schannel, lisible seulement tant que la connexion est attachée au
    /// transfert : au premier en-tête reçu.
    tls: Option<TlsInfo>,
    /// Poignée qui possède ce transfert.
    #[cfg(windows)]
    handle: crate::curl_info::Handle,
}

impl Handler for CurlTransfer {
    fn debug(&mut self, kind: InfoType, data: &[u8]) {
        let Some(recorder) = self.transfer.recorder.as_mut() else {
            return;
        };
        match kind {
            InfoType::Text => recorder.info(&String::from_utf8_lossy(data)),
            InfoType::HeaderIn => recorder.bytes(InspectKind::Headers, false, data),
            InfoType::HeaderOut => recorder.bytes(InspectKind::Headers, true, data),
            InfoType::DataIn => recorder.bytes(InspectKind::Data, false, data),
            InfoType::DataOut => recorder.bytes(InspectKind::Data, true, data),
            // Les octets chiffrés n'apprennent rien de plus.
            _ => {}
        }
    }

    fn write(&mut self, data: &[u8]) -> Result<usize, WriteError> {
        match self.transfer.receive(data) {
            Received::Taken => Ok(data.len()),
            Received::Pause => Err(WriteError::Pause),
            Received::Stop => Ok(0),
        }
    }

    fn read(&mut self, data: &mut [u8]) -> Result<usize, ReadError> {
        self.attached.read(data)
    }

    fn header(&mut self, data: &[u8]) -> bool {
        #[cfg(windows)]
        if self.transfer.https && self.tls.is_none() && data.starts_with(b"HTTP/") {
            self.tls = crate::curl_info::schannel(&self.handle);
        }
        self.transfer.header(data);
        true
    }

    fn progress(&mut self, _dltotal: f64, dlnow: f64, _ultotal: f64, ulnow: f64) -> bool {
        self.transfer.progress(dlnow, ulnow);
        true
    }
}

fn tls_failure_code(e: &curl::Error) -> Option<&'static str> {
    if !(e.is_ssl_connect_error()
        || e.is_peer_failed_verification()
        || e.is_ssl_cacert()
        || e.is_ssl_certproblem()
        || e.is_ssl_cacert_badfile()
        || e.is_ssl_cipher())
    {
        return None;
    }
    // Fichier local illisible, ou mauvais mot de passe : le serveur n'y est pour rien.
    if e.is_ssl_certproblem() {
        return Some("tls-client-cert-invalid");
    }
    let message = format!(
        "{} {}",
        e.description(),
        e.extra_description().unwrap_or_default()
    )
    .to_ascii_lowercase()
    // Codes de Schannel : `SEC_E_UNTRUSTED_ROOT`, `SEC_E_WRONG_PRINCIPAL`…
    .replace('_', " ");
    if message.contains("expired") || message.contains("not time valid") {
        Some("tls-expired")
    } else if message.contains("client certificate") || message.contains("certificate required") {
        Some("tls-client-cert")
    } else if message.contains("self-signed")
        || message.contains("self signed")
        || message.contains("self-signed certificate in certificate chain")
        || message.contains("untrusted root")
    {
        Some("tls-self-signed")
    } else if message.contains("subject name")
        || message.contains("wrong principal")
        || message.contains("hostname")
    {
        Some("tls-hostname")
    } else if message.contains("local issuer") || message.contains("unknown ca") {
        Some("tls-unknown-ca")
    } else {
        None
    }
}

/// Erreur libcurl → code stable.
fn map_error(e: &curl::Error) -> CoreError {
    let code = if e.is_operation_timedout() {
        "http-timeout"
    } else if e.is_couldnt_resolve_host() || e.is_couldnt_resolve_proxy() {
        "http-dns"
    } else if e.is_couldnt_connect() {
        "http-connect"
    } else if e.is_ssl_connect_error()
        || e.is_peer_failed_verification()
        || e.is_ssl_cacert()
        || e.is_ssl_certproblem()
        || e.is_ssl_cacert_badfile()
        || e.is_ssl_cipher()
    {
        tls_failure_code(e).unwrap_or("http-tls")
    } else if e.is_too_many_redirects() {
        "http-too-many-redirects"
    } else {
        "http-failed"
    };
    let message = e
        .extra_description()
        .map_or_else(|| e.description().to_owned(), str::to_owned);
    let error = CoreError::new(code).arg("message", message);
    // Délai de connexion : rien n'est encore arrivé.
    if code == "http-timeout" {
        return error.arg("received", 0);
    }
    error
}

fn curl_error(e: curl::Error) -> CoreError {
    map_error(&e)
}

/// Résolutions DNS forcées : `hôte[:port]` → adresse ; sans port, 80 et 443.
fn resolve_list(settings: &RequestDefaults) -> Result<Option<List>, curl::Error> {
    if settings.dns_overrides.is_empty() {
        return Ok(None);
    }
    let mut list = List::new();
    for o in &settings.dns_overrides {
        if o.host.contains(':') {
            list.append(&format!("{}:{}", o.host, o.address))?;
        } else {
            for port in [80, 443] {
                list.append(&format!("{}:{port}:{}", o.host, o.address))?;
            }
        }
    }
    Ok(Some(list))
}

/// Poignées gardées au repos pour être réutilisées (connexions, TLS, DNS).
const MAX_IDLE_HANDLES: usize = 8;

/// Parquer une poignée terminée : on coupe ses rappels et on efface ses options.
fn recycle(mut easy: Easy2<CurlTransfer>, pool: &mut Vec<Easy2<CurlTransfer>>) {
    let held = easy.get_mut();
    held.transfer.clear();
    held.tls = None;
    held.attached = Attached::default();
    easy.reset();
    if pool.len() < MAX_IDLE_HANDLES {
        pool.push(easy);
    }
}

/// Prépare la poignée curl d'un envoi (prise dans le pool si possible).
fn configure(
    id: ExecId,
    mut req: ResolvedRequest,
    proxy: Option<SystemProxy>,
    sink: Sink,
    live: Option<Live>,
    pool: &mut Vec<Easy2<CurlTransfer>>,
) -> Result<Easy2<CurlTransfer>, (CoreError, Sink)> {
    let transfer = CurlTransfer {
        transfer: Transfer::new(id, &mut req, proxy.clone(), sink, live),
        attached: Attached::default(),
        tls: None,
        #[cfg(windows)]
        handle: Default::default(),
    };
    let mut easy = match pool.pop() {
        Some(mut easy) => {
            easy.reset();
            *easy.get_mut() = transfer;
            easy
        }
        None => Easy2::new(transfer),
    };
    #[cfg(windows)]
    {
        easy.get_mut().handle = crate::curl_info::Handle::of(&easy);
    }
    let options = [
        easy.progress(true),
        easy.verbose(req.inspect.is_some()),
        // Toujours : la connexion peut resservir à un envoi inspecté.
        easy.certinfo(true),
    ];
    let attached = options
        .into_iter()
        .collect::<Result<(), _>>()
        .map_err(curl_error)
        .and_then(|()| apply(&mut easy, &req, proxy));
    match attached {
        Ok(attached) => {
            easy.get_mut().attached = attached;
            Ok(easy)
        }
        Err(error) => {
            let transfer = &mut easy.get_mut().transfer;
            let sink = std::mem::replace(&mut transfer.sink, Box::new(|_| {}));
            Err((error, sink))
        }
    }
}

/// Ce que libcurl lit pendant un envoi, à garder avec la poignée.
#[derive(Debug, Default)]
pub struct Attached {
    upload: Option<File>,
    /// Certificat client, supprimé de Windows à la fin de l'envoi.
    #[cfg(windows)]
    identity: Option<crate::identity::Identity>,
}

impl Attached {
    /// Suite du body lu dans un fichier.
    pub fn read(&mut self, data: &mut [u8]) -> Result<usize, ReadError> {
        match self.upload.as_mut() {
            Some(file) => file.read(data).map_err(|_| ReadError::Abort),
            None => Ok(0),
        }
    }
}

/// Règle une poignée qui n'est pas celle du moteur (tests de charge, plan 62) comme
/// pour un envoi ordinaire. Le [`Attached`] rendu doit vivre aussi longtemps que la
/// poignée, et répondre à sa lecture du body.
pub fn attach<H: Handler>(
    easy: &mut Easy2<H>,
    request: &ResolvedRequest,
) -> Result<Attached, CoreError> {
    let attached = apply(easy, request, system_proxy(request))?;
    if let Some(ms) = request.settings.timeout_ms {
        easy.timeout(Duration::from_millis(ms))
            .map_err(curl_error)?;
    }
    Ok(attached)
}

/// Erreur de libcurl, avec un code stable.
pub fn error_of(error: &curl::Error) -> CoreError {
    map_error(error)
}

fn apply<H: Handler>(
    easy: &mut Easy2<H>,
    req: &ResolvedRequest,
    system: Option<SystemProxy>,
) -> Result<Attached, CoreError> {
    let mut attached = Attached::default();
    let s = &req.settings;
    if let Some(digest) = &req.digest {
        if !digest.username.is_empty() || digest.kind != crate::auth::CurlAuthKind::Negotiate {
            easy.username(&digest.username).map_err(curl_error)?;
            easy.password(&digest.password).map_err(curl_error)?;
        }
        let mut auth = CurlAuth::new();
        match digest.kind {
            crate::auth::CurlAuthKind::Digest => {
                auth.digest(true);
            }
            crate::auth::CurlAuthKind::Ntlm => {
                auth.ntlm(true);
            }
            crate::auth::CurlAuthKind::Negotiate => {
                auth.gssnegotiate(true);
            }
        }
        easy.http_auth(&auth).map_err(curl_error)?;
    }
    easy.signal(false).map_err(curl_error)?;
    easy.url(&req.url).map_err(curl_error)?;

    let mut headers = List::new();
    let mut has_expect = false;
    let mut has_accept_encoding = false;
    for h in &req.headers {
        has_expect |= h.name.eq_ignore_ascii_case("expect");
        has_accept_encoding |= h.name.eq_ignore_ascii_case("accept-encoding");
        let line = if h.value.is_empty() {
            format!("{};", h.name)
        } else {
            format!("{}: {}", h.name, h.value)
        };
        headers.append(&line).map_err(curl_error)?;
    }
    if !has_expect {
        // Pas d'attente `100-continue` : la requête part d'un bloc.
        headers.append("Expect:").map_err(curl_error)?;
    }
    // Décompression gérée par uf-exec (libcurl peut ne pas connaître brotli).
    if s.decompress.unwrap_or(true) && !has_accept_encoding {
        headers
            .append("Accept-Encoding: gzip, deflate, br")
            .map_err(curl_error)?;
    }
    easy.http_headers(headers).map_err(curl_error)?;

    let method = req.method.trim().to_ascii_uppercase();
    let has_body = req.body != RequestBody::None;
    match &req.body {
        RequestBody::None => {}
        RequestBody::Bytes(bytes) => {
            easy.post(true).map_err(curl_error)?;
            easy.post_fields_copy(bytes).map_err(curl_error)?;
        }
        RequestBody::File(path) => {
            let file = File::open(path).map_err(|e| body_file_error(path, &e))?;
            let len = file
                .metadata()
                .map_err(|e| body_file_error(path, &e))?
                .len();
            easy.post(true).map_err(curl_error)?;
            easy.post_field_size(len).map_err(curl_error)?;
            attached.upload = Some(file);
        }
        RequestBody::Form(parts) => {
            let mut form = Form::new();
            for part in parts {
                let mut p = form.part(&part.name);
                match &part.value {
                    PartValue::Text(text) => {
                        p.contents(text.as_bytes());
                    }
                    PartValue::File(path) => {
                        // Vérifié ici : libcurl ne signalerait l'absence qu'au transfert.
                        std::fs::metadata(path).map_err(|e| body_file_error(path, &e))?;
                        p.file(path);
                    }
                }
                if let Some(ct) = &part.content_type {
                    p.content_type(ct);
                }
                p.add()
                    .map_err(|e| CoreError::new("http-failed").arg("message", e.to_string()))?;
            }
            easy.httppost(form).map_err(curl_error)?;
        }
    }
    match method.as_str() {
        "HEAD" => easy.nobody(true).map_err(curl_error)?,
        "GET" if !has_body => {}
        "POST" if has_body => {}
        other => easy.custom_request(other).map_err(curl_error)?,
    }

    if let Some(t) = s.connect_timeout_ms {
        easy.connect_timeout(Duration::from_millis(t))
            .map_err(curl_error)?;
    }
    let follow = s.follow_redirects.unwrap_or(true);
    easy.follow_location(follow).map_err(curl_error)?;
    if let Some(max) = s.max_redirects {
        easy.max_redirections(max).map_err(curl_error)?;
    }
    let mut post_redirections = PostRedirections::new();
    post_redirections.redirect_all(s.keep_method_on_redirect.unwrap_or(false));
    easy.post_redirections(&post_redirections)
        .map_err(curl_error)?;
    easy.unrestricted_auth(s.auth_on_redirect.unwrap_or(false))
        .map_err(curl_error)?;
    // Comme Postman : pas de `Referer` automatique sur une redirection, sauf demande contraire.
    easy.autoreferer(!s.remove_referer.unwrap_or(true))
        .map_err(curl_error)?;

    let verify = s.verify_tls.unwrap_or(true);
    easy.ssl_verify_peer(verify).map_err(curl_error)?;
    easy.ssl_verify_host(verify).map_err(curl_error)?;
    if let Some(min) = s.tls_min_version {
        let min = match min {
            TlsVersion::V1_0 => SslVersion::Tlsv10,
            TlsVersion::V1_1 => SslVersion::Tlsv11,
            TlsVersion::V1_2 => SslVersion::Tlsv12,
            TlsVersion::V1_3 => SslVersion::Tlsv13,
        };
        easy.ssl_min_max_version(min, SslVersion::Default)
            .map_err(curl_error)?;
    }
    if let Some(ciphers) = s.tls_ciphers.as_deref().filter(|c| !c.is_empty()) {
        easy.ssl_cipher_list(ciphers).map_err(curl_error)?;
    }
    if !req.ca_files.is_empty() {
        easy.ssl_cainfo_blob(&crate::trust::bundle(&req.ca_files)?)
            .map_err(curl_error)?;
        // Une autorité interne n'a souvent pas de liste de révocation, que
        // Schannel exige par défaut.
        easy.ssl_options(SslOpt::new().revoke_best_effort(true))
            .map_err(curl_error)?;
    }
    #[cfg(windows)]
    if let Some(cert) = &req.client_cert {
        let identity = crate::identity::Identity::load(cert)?;
        easy.ssl_cert(&identity.location).map_err(curl_error)?;
        attached.identity = Some(identity);
    }
    #[cfg(not(windows))]
    if let Some(cert) = &req.client_cert {
        if let Some(pfx) = &cert.pfx {
            easy.ssl_cert(pfx).map_err(curl_error)?;
            easy.ssl_cert_type("P12").map_err(curl_error)?;
        } else {
            if let Some(path) = &cert.cert {
                easy.ssl_cert(path).map_err(curl_error)?;
            }
            if let Some(path) = &cert.key {
                easy.ssl_key(path).map_err(curl_error)?;
            }
        }
        if let Some(passphrase) = &cert.passphrase {
            easy.key_password(passphrase).map_err(curl_error)?;
        }
    }
    let version = match s.http_version.unwrap_or(HttpVersion::Auto) {
        HttpVersion::Auto => CurlHttp::V2TLS,
        HttpVersion::V1_1 => CurlHttp::V11,
        HttpVersion::V2 => CurlHttp::V2,
        // Parti par `http3.rs` ; arriver ici serait une erreur de routage.
        HttpVersion::V3 => {
            return Err(CoreError::new("http3-unsupported").arg("feature", "libcurl"));
        }
    };
    easy.http_version(version).map_err(curl_error)?;
    if let Some(proxy) = &req.proxy {
        match proxy.mode.as_str() {
            "system" => {}
            "none" => easy.noproxy("*").map_err(curl_error)?,
            _ => {
                if let Some(url) = proxy.url.as_deref() {
                    easy.proxy(url).map_err(curl_error)?;
                }
                if let Some(auth) = &proxy.auth {
                    easy.proxy_username(&auth.username).map_err(curl_error)?;
                    if let Some(password) = auth.password.as_deref() {
                        easy.proxy_password(password).map_err(curl_error)?;
                    }
                }
                if !proxy.exclude.is_empty() {
                    let list = proxy.exclude.iter().map(String::as_str);
                    easy.noproxy(&crate::proxy::exclusions(list, &req.url))
                        .map_err(curl_error)?;
                }
            }
        }
    } else {
        match s.proxy.as_deref() {
            None | Some("system") => {}
            Some("none") => easy.noproxy("*").map_err(curl_error)?,
            Some(url) => easy.proxy(url).map_err(curl_error)?,
        }
    }
    if let Some(proxy) = system {
        easy.proxy(&proxy.url).map_err(curl_error)?;
        let list = proxy.exclude.iter().map(String::as_str);
        easy.noproxy(&crate::proxy::exclusions(list, &req.url))
            .map_err(curl_error)?;
    }
    let ip = match s.ip_preference.unwrap_or(IpPreference::Auto) {
        IpPreference::Auto => IpResolve::Any,
        IpPreference::Ipv4 => IpResolve::V4,
        IpPreference::Ipv6 => IpResolve::V6,
    };
    easy.ip_resolve(ip).map_err(curl_error)?;
    if let Some(list) = resolve_list(s).map_err(curl_error)? {
        easy.resolve(list).map_err(curl_error)?;
    }
    Ok(attached)
}

/// Proxy des paramètres du système, si la requête les suit ; sinon, ou sans eux,
/// libcurl lit les variables `*_PROXY`.
fn system_proxy(request: &ResolvedRequest) -> Option<SystemProxy> {
    let mode = match &request.proxy {
        Some(proxy) => proxy.mode.as_str(),
        None => request.settings.proxy.as_deref().unwrap_or("system"),
    };
    (mode == "system")
        .then(|| crate::proxy::system(&request.url))
        .flatten()
}

/// Un proxy peut servir pour cet envoi : c'est alors lui qui connaît les adresses.
pub fn has_proxy(request: &ResolvedRequest) -> bool {
    let mode = match &request.proxy {
        Some(proxy) => proxy.mode.as_str(),
        None => request.settings.proxy.as_deref().unwrap_or("system"),
    };
    match mode {
        "none" => false,
        "system" => {
            system_proxy(request).is_some()
                || std::env::vars_os().any(|(name, value)| {
                    let name = name.to_string_lossy().to_ascii_lowercase();
                    !value.is_empty()
                        && ["http_proxy", "https_proxy", "all_proxy"].contains(&name.as_str())
                })
        }
        _ => true,
    }
}

/// Ce que le thread du moteur partage avec l'API et avec HTTP/3.
struct Shared {
    store: BodyStore,
    inspections: Inspections,
    alternatives: Alternatives,
}

/// Période de relève des transferts, qui bornent aussi leur propre délai.
const TICK: Duration = Duration::from_millis(100);

/// Boucle du thread moteur.
fn run(multi: Multi, rx: mpsc::Receiver<Command>, shared: Shared) {
    // TLS de chaque connexion ouverte, par son numéro : une connexion qui
    // ressert ne refait pas sa négociation.
    let mut wires: HashMap<i64, TlsInfo> = HashMap::new();
    let mut active: HashMap<ExecId, Easy2Handle<CurlTransfer>> = HashMap::new();
    let mut pool: Vec<Easy2<CurlTransfer>> = Vec::new();
    loop {
        // Sans transfert en cours, on attend une commande ; sinon on les relève.
        let first = if active.is_empty() {
            match rx.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        } else {
            None
        };
        for command in first.into_iter().chain(rx.try_iter()) {
            match command {
                Command::Send(id, request, proxy, sink, live) => {
                    match configure(id, *request, proxy, sink, live, &mut pool) {
                        // `add2` n'échoue que sur une poignée déjà ajoutée : impossible ici.
                        Ok(easy) => {
                            if let Ok(mut handle) = multi.add2(easy) {
                                let _ = handle.set_token(id as usize);
                                active.insert(id, handle);
                            }
                        }
                        Err((error, sink)) => sink(ExecEvent::Failed { error }),
                    }
                }
                Command::Cancel(id) => {
                    if let Some(handle) = active.remove(&id)
                        && let Ok(easy) = multi.remove2(handle)
                    {
                        finish(id, easy, Err(None), &shared, &mut wires, &mut pool);
                    }
                }
                Command::Resume(id) => {
                    if let Some(handle) = active.get(&id) {
                        let _ = handle.unpause_write();
                    }
                }
                Command::Accept(id, destination) => {
                    if let Some(handle) = active.get_mut(&id) {
                        handle.get_mut().transfer.accept(destination);
                        let _ = handle.unpause_write();
                    }
                }
                Command::Stop => {
                    for (_, handle) in active.drain() {
                        if let Ok(easy) = multi.remove2(handle) {
                            (easy.get_ref().transfer.sink)(ExecEvent::Cancelled);
                        }
                    }
                    return;
                }
            }
        }
        if active.is_empty() {
            continue;
        }
        let _ = multi.perform();
        let mut finished = Vec::new();
        multi.messages(|message| {
            let Ok(token) = message.token() else { return };
            let id = token as ExecId;
            if let Some(handle) = active.get(&id)
                && let Some(result) = message.result_for2(handle)
            {
                finished.push((id, result.map_err(|e| Some(curl_error(e)))));
            }
        });
        for (id, handle) in &mut active {
            let transfer = &mut handle.get_mut().transfer;
            transfer.tick();
            if transfer.clock.expired() && finished.iter().all(|(over, _)| over != id) {
                finished.push((*id, Err(Some(transfer.timed_out()))));
            }
        }
        for (id, result) in finished {
            if let Some(handle) = active.remove(&id)
                && let Ok(easy) = multi.remove2(handle)
            {
                let Some(again) = finish(id, easy, result, &shared, &mut wires, &mut pool) else {
                    continue;
                };
                match configure(
                    id,
                    again.request,
                    again.proxy,
                    again.sink,
                    again.live,
                    &mut pool,
                ) {
                    Ok(mut easy) => {
                        easy.get_mut().transfer.set_cookies = again.set_cookies;
                        if let Ok(mut handle) = multi.add2(easy) {
                            let _ = handle.set_token(id as usize);
                            active.insert(id, handle);
                        }
                    }
                    Err((error, sink)) => sink(ExecEvent::Failed { error }),
                }
            }
        }
        for handle in active.values_mut() {
            phases(handle);
        }
        if !active.is_empty() {
            let wait = active
                .values()
                .filter_map(|handle| handle.get_ref().transfer.clock.left())
                .fold(TICK, Duration::min);
            let _ = multi.poll(&mut [], wait);
        }
    }
}

fn phases(handle: &mut Easy2Handle<CurlTransfer>) {
    let steps = [
        handle.namelookup_time().ok(),
        handle.connect_time().ok(),
        handle.appconnect_time().ok(),
    ];
    report_phases(&mut handle.get_mut().transfer, steps);
}

fn finish(
    id: ExecId,
    mut easy: Easy2<CurlTransfer>,
    result: Result<(), Option<CoreError>>,
    shared: &Shared,
    wires: &mut HashMap<i64, TlsInfo>,
    pool: &mut Vec<Easy2<CurlTransfer>>,
) -> Option<Again> {
    // Dernières phases d'un transfert trop rapide pour la boucle.
    let steps = [
        easy.namelookup_time().ok(),
        easy.connect_time().ok(),
        easy.appconnect_time().ok(),
    ];
    report_phases(&mut easy.get_mut().transfer, steps);
    let timings = Timings {
        namelookup: easy.namelookup_time().map(ms).unwrap_or_default(),
        connect: easy.connect_time().map(ms).unwrap_or_default(),
        appconnect: easy.appconnect_time().map(ms).unwrap_or_default(),
        pretransfer: easy.pretransfer_time().map(ms).unwrap_or_default(),
        starttransfer: easy.starttransfer_time().map(ms).unwrap_or_default(),
        total: easy.total_time().map(ms).unwrap_or_default(),
    };
    let remote_ip = easy.primary_ip().ok().flatten().map(str::to_owned);
    let url = easy
        .effective_url()
        .ok()
        .flatten()
        .unwrap_or_default()
        .to_owned();
    let redirects = easy.redirect_count().unwrap_or_default();
    let reused = crate::curl_info::connections(easy.raw()) == Some(0);
    let measured = Measured {
        connection: ConnectionInfo {
            remote_ip: remote_ip.clone(),
            remote_port: easy.primary_port().ok().filter(|port| *port > 0),
            local_ip: easy.local_ip().ok().flatten().map(str::to_owned),
            local_port: easy.local_port().ok().filter(|port| *port > 0),
            reused,
        },
        tls: tls_of(&mut easy, wires),
        timings,
        remote_ip,
        url,
        redirects,
    };
    let transfer = &mut easy.get_mut().transfer;
    if let Some(recorder) = transfer.recorder.take() {
        let inspection = recorder.finish(measured.connection.clone(), measured.tls.clone());
        shared.inspections.insert(id, inspection);
    }
    let (event, again) = conclude(id, transfer, result, measured, &shared.store);
    if let Some((request, proxy)) = again {
        let again = Again {
            request,
            proxy,
            sink: std::mem::replace(&mut transfer.sink, Box::new(|_| {})),
            live: transfer.live.take(),
            set_cookies: std::mem::take(&mut transfer.set_cookies),
        };
        recycle(easy, pool);
        return Some(again);
    }
    if let ExecEvent::Done { meta } = &event {
        shared.alternatives.learn(&meta.url, &meta.headers);
    }
    (transfer.sink)(event);
    recycle(easy, pool);
    None
}

/// TLS de la connexion utilisée ; `None` en clair.
fn tls_of(easy: &mut Easy2<CurlTransfer>, wires: &mut HashMap<i64, TlsInfo>) -> Option<TlsInfo> {
    /// Au-delà, les plus anciennes connexions sont closes depuis longtemps.
    const MAX_WIRES: i64 = 256;
    let raw = easy.raw();
    let connection = crate::curl_info::connection_id(raw)?;
    let certificates: Vec<_> = crate::curl_info::certificates(raw)
        .iter()
        .filter_map(|der| Certificate::parse(der))
        .collect();
    let held = easy.get_mut();
    if !certificates.is_empty() {
        let read = held.transfer.recorder.as_ref().map(|r| r.tls.clone());
        let read = read.unwrap_or_default();
        let native = held.tls.take().unwrap_or_default();
        wires.retain(|id, _| connection - *id < MAX_WIRES);
        wires.insert(
            connection,
            TlsInfo {
                version: native.version.or(read.version),
                cipher: native.cipher.or(read.cipher),
                alpn: native.alpn.or(read.alpn),
                certificates,
            },
        );
    }
    wires.get(&connection).cloned()
}
