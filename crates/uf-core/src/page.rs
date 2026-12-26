//! Aperçu d'une page web (plan 79) : ses images, styles et polices, demandés par le
//! cœur puis inscrits dans la page. L'aperçu lui-même n'a aucun accès au réseau.
//!
//! Ni cookies, ni authentification ne partent. Une page ne fait joindre aucune adresse
//! plus proche de l'utilisateur qu'elle : une page publique n'atteint ni le réseau local
//! ni cette machine. L'adresse vérifiée est celle qui est jointe (elle est imposée au
//! moteur), et chaque redirection est vérifiée à son tour.

mod css;
mod html;

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use uf_exec::{ExecEvent, HttpEngine, ResolvedRequest, ResponseMeta};
use uf_model::CoreError;
use uf_model::settings::{DnsOverride, HttpVersion};
use url::{Host, Url};

use crate::request::EffectiveRequest;

/// Ressources demandées au plus, puis taille d'une seule et de toutes ensemble.
const MAX_RESOURCES: usize = 200;
pub const MAX_SIZE: usize = 5 << 20;
const MAX_TOTAL: usize = 25 << 20;
/// Taille de la page rendue : une image citée cent fois y serait copiée cent fois.
const MAX_PAGE: usize = 40 << 20;
const MAX_REDIRECTS: usize = 5;
const MAX_DURATION: Duration = Duration::from_secs(20);
const PARALLEL: usize = 6;
/// Feuilles de style importées les unes par les autres.
const MAX_DEPTH: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ResourceKind {
    Style,
    Image,
    Font,
}

/// Une demande de l'aperçu, réussie ou non.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PageResource {
    pub url: String,
    pub kind: ResourceKind,
    pub status: Option<u16>,
    pub size: f64,
    pub duration_ms: f64,
    pub error: Option<CoreError>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PagePreview {
    /// Page autonome : ses ressources y sont écrites en `data:`.
    pub html: String,
    pub resources: Vec<PageResource>,
    /// Ressources laissées de côté, une limite étant atteinte.
    pub skipped: u32,
}

/// Page à compléter.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    pub html: &'a str,
    /// Adresse finale, après redirections.
    pub url: &'a Url,
}

type Key = (Url, ResourceKind);

/// Contenu reçu.
enum Asset {
    Style {
        text: String,
        url: Url,
    },
    /// `data:` sans fragment.
    Data(String),
}

/// Prépare les demandes d'une page avec les réglages réseau de sa requête : proxy,
/// certificats, TLS, `User-Agent`. Ni en-tête, ni cookie, ni authentification.
pub fn requests<'a>(
    effective: &'a EffectiveRequest,
    root: &'a Path,
) -> impl Fn(&Url) -> Result<ResolvedRequest, CoreError> + Sync + 'a {
    let network = effective.network();
    move |url| {
        let mut request = crate::send::plain("GET", url.as_str())?;
        request.settings = effective.settings.clone();
        request.settings.default_headers.clear();
        request.settings.cookie_jar = Some(false);
        // Suivies ici, une à une ; un navigateur, lui, ne montre pas les redirections et
        // applique ses propres règles.
        request.settings.follow_redirects = Some(cfg!(target_os = "wasi"));
        // L'adresse vérifiée ne s'impose qu'aux envois de libcurl.
        request.settings.use_alt_svc = Some(false);
        if request.settings.http_version == Some(HttpVersion::V3) {
            request.settings.http_version = None;
        }
        network.apply(&mut request, root)?;
        Ok(request)
    }
}

/// Adresse finale d'une page, telle que la réponse la donne.
pub fn address(text: &str) -> Result<Url, CoreError> {
    Url::parse(text).map_err(|_| CoreError::new("url-invalid").arg("url", text))
}

/// L'utilisateur a demandé de toujours charger les ressources de ce site.
pub fn always(sites: &[String], url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    sites
        .iter()
        .any(|site| crate::request::host_matches(site, host))
}

/// Demande les ressources de `page`. `request` prépare un envoi vers une adresse, avec
/// les réglages réseau de la requête d'origine.
pub fn load(
    page: &Page<'_>,
    request: &(dyn Fn(&Url) -> Result<ResolvedRequest, CoreError> + Sync),
) -> Result<PagePreview, CoreError> {
    let engine = HttpEngine::start();
    let fetcher = Fetcher {
        engine: &engine,
        request,
        reach: reach_of_page(page.url, request),
        deadline: Instant::now() + MAX_DURATION,
    };
    let mut assets: HashMap<Key, Asset> = HashMap::new();
    let mut resources = Vec::new();
    let mut seen: HashSet<Key> = HashSet::new();
    let mut skipped = 0u32;
    let mut total = 0;

    let mut found = html::references(page.html, page.url)?;
    for _ in 0..=MAX_DEPTH {
        let mut wave = Vec::new();
        for key in found.drain(..) {
            if !seen.insert(key.clone()) {
                continue;
            }
            if seen.len() > MAX_RESOURCES || total >= MAX_TOTAL {
                skipped += 1;
            } else {
                wave.push(key);
            }
        }
        if wave.is_empty() {
            break;
        }
        for (key, resource, asset) in fetcher.all(wave) {
            resources.push(resource);
            let Some(asset) = asset else { continue };
            total += match &asset {
                Asset::Style { text, .. } => text.len(),
                Asset::Data(data) => data.len(),
            };
            if let Asset::Style { text, url } = &asset {
                css::rewrite(text, url, &mut |url, kind| {
                    found.push((split(url).0, kind));
                    None
                });
            }
            assets.insert(key, asset);
        }
    }
    let written = std::cell::Cell::new(page.html.len());
    let html = html::complete(page.html, page.url, &mut |url, kind| {
        content(&assets, url, kind, &written, 0)
    })?;
    Ok(PagePreview {
        html,
        resources,
        skipped,
    })
}

/// Contenu à écrire à la place d'une adresse : `data:` ou texte d'une feuille de style.
fn content(
    assets: &HashMap<Key, Asset>,
    url: Url,
    kind: ResourceKind,
    written: &std::cell::Cell<usize>,
    depth: usize,
) -> Option<String> {
    let (key, fragment) = split(url);
    let out = match assets.get(&(key, kind))? {
        // Une feuille qui s'importe elle-même s'arrête à la profondeur permise.
        Asset::Style { .. } if depth > MAX_DEPTH => return None,
        Asset::Style { text, url } => css::rewrite(text, url, &mut |url, kind| {
            content(assets, url, kind, written, depth + 1)
        }),
        Asset::Data(data) => {
            if written.get() + data.len() > MAX_PAGE {
                return None;
            }
            written.set(written.get() + data.len());
            match fragment {
                Some(fragment) => format!("{data}#{fragment}"),
                None => data.clone(),
            }
        }
    };
    Some(out)
}

/// Adresse sans son fragment (`sprite.svg#menu`), qui ne part jamais au serveur.
fn split(mut url: Url) -> (Url, Option<String>) {
    let fragment = url.fragment().map(str::to_owned);
    url.set_fragment(None);
    (url, fragment)
}

/// Adresse absolue d'une ressource, sans fragment ni identifiants ; seul HTTP est joint.
fn resolve(base: &Url, text: &str) -> Option<Url> {
    let mut url = base.join(text.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return None;
    }
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Some(url)
}

/// Distance d'une adresse : une page n'atteint rien de plus proche qu'elle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Machine,
    Network,
    Public,
}

fn reach(ip: IpAddr) -> Reach {
    match ip {
        IpAddr::V4(ip) => reach_v4(ip),
        IpAddr::V6(ip) => reach_v6(ip),
    }
}

fn reach_v4(ip: Ipv4Addr) -> Reach {
    let [a, b, ..] = ip.octets();
    if ip.is_loopback() || a == 0 {
        Reach::Machine
    } else if ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        // Adresses partagées d'un opérateur, bancs d'essai, et réservées.
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (18..20).contains(&b))
        || (a == 192 && b == 0 && ip.octets()[2] == 0)
        || a >= 240
    {
        Reach::Network
    } else {
        Reach::Public
    }
}

fn reach_v6(ip: Ipv6Addr) -> Reach {
    if ip.is_loopback() || ip.is_unspecified() {
        return Reach::Machine;
    }
    let parts = ip.segments();
    let last = |a: u16, b: u16| {
        let ([a, b], [c, d]) = (a.to_be_bytes(), b.to_be_bytes());
        reach_v4(Ipv4Addr::new(a, b, c, d))
    };
    // IPv4 écrite dans une IPv6 : `::a.b.c.d`, `::ffff:`, NAT64, 6to4.
    if parts[..5] == [0; 5] && matches!(parts[5], 0 | 0xffff) {
        return last(parts[6], parts[7]);
    }
    if parts[0] == 0x64 && parts[1] == 0xff9b {
        return last(parts[6], parts[7]);
    }
    if parts[0] == 0x2002 {
        return last(parts[1], parts[2]);
    }
    // Seul 2000::/3 est distribué sur internet.
    if parts[0] & 0xe000 == 0x2000 {
        Reach::Public
    } else {
        Reach::Network
    }
}

/// Nom qui ne désigne jamais un serveur public, même sans réponse du DNS.
fn local_name(name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    !name.contains('.')
        || [
            "localhost",
            "local",
            "internal",
            "lan",
            "home",
            "arpa",
            "intranet",
            "corp",
        ]
        .iter()
        .any(|end| name.ends_with(&format!(".{end}")))
}

/// Adresses d'un hôte : celle des réglages (`dnsOverrides`), sinon celles du DNS.
fn addresses(url: &Url, overrides: &[DnsOverride]) -> Vec<IpAddr> {
    let port = url.port_or_known_default().unwrap_or(443);
    match url.host() {
        Some(Host::Ipv4(ip)) => vec![ip.into()],
        Some(Host::Ipv6(ip)) => vec![ip.into()],
        Some(Host::Domain(name)) => {
            let with_port = format!("{name}:{port}");
            if let Some(own) = overrides
                .iter()
                .find(|entry| entry.host == name || entry.host == with_port)
            {
                return own
                    .address
                    .trim_matches(['[', ']'])
                    .parse()
                    .into_iter()
                    .collect();
            }
            lookup(name, port)
        }
        None => Vec::new(),
    }
}

#[cfg(not(target_os = "wasi"))]
fn lookup(name: &str, port: u16) -> Vec<IpAddr> {
    use std::net::ToSocketAddrs as _;
    (name, port)
        .to_socket_addrs()
        .map(|found| found.map(|address| address.ip()).collect())
        .unwrap_or_default()
}

/// Un navigateur ne dit pas les adresses ; il applique ses propres règles.
#[cfg(target_os = "wasi")]
fn lookup(_name: &str, _port: u16) -> Vec<IpAddr> {
    Vec::new()
}

/// D'où vient la page. Un nom sans adresse connue (derrière un proxy) est jugé sur sa forme.
fn reach_of_page(
    url: &Url,
    request: &(dyn Fn(&Url) -> Result<ResolvedRequest, CoreError> + Sync),
) -> Reach {
    let overrides = request(url)
        .map(|request| request.settings.dns_overrides)
        .unwrap_or_default();
    // La plus lointaine : un nom public qui a aussi une adresse locale reste public.
    addresses(url, &overrides)
        .into_iter()
        .map(reach)
        .max()
        .unwrap_or_else(|| match url.host_str() {
            Some("localhost") => Reach::Machine,
            Some(name) if local_name(name) => Reach::Network,
            _ => Reach::Public,
        })
}

/// Vérifie `url` pour une page venue de `from`, et impose au moteur l'adresse vérifiée.
fn guard(url: &Url, from: Reach, request: &mut ResolvedRequest) -> Result<(), CoreError> {
    let refused = || CoreError::new("page-address-local").arg("url", url.as_str());
    let found = addresses(url, &request.settings.dns_overrides);
    if found.iter().any(|ip| reach(*ip) < from) {
        return Err(refused());
    }
    let Some(Host::Domain(name)) = url.host() else {
        return Ok(());
    };
    if found.is_empty() {
        if from > Reach::Machine && local_name(name) {
            return Err(refused());
        }
        // Derrière un proxy, lui seul connaît l'adresse. Sans proxy, une seconde
        // question au DNS pourrait répondre autre chose.
        if !uf_exec::has_proxy(request) {
            return Err(CoreError::new("page-host-unknown").arg("host", name));
        }
        return Ok(());
    }
    let port = url.port_or_known_default().unwrap_or(443);
    let pinned: Vec<String> = found
        .iter()
        .map(|ip| match ip {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        })
        .collect();
    request.settings.dns_overrides = vec![DnsOverride {
        host: format!("{name}:{port}"),
        address: pinned.join(","),
        extra: Default::default(),
    }];
    Ok(())
}

struct Fetcher<'a> {
    engine: &'a HttpEngine,
    request: &'a (dyn Fn(&Url) -> Result<ResolvedRequest, CoreError> + Sync),
    reach: Reach,
    deadline: Instant,
}

struct Received {
    meta: ResponseMeta,
    body: Vec<u8>,
    url: Url,
}

impl Fetcher<'_> {
    /// Demande une vague de ressources, quelques-unes à la fois ; l'ordre est gardé.
    fn all(&self, wave: Vec<Key>) -> Vec<(Key, PageResource, Option<Asset>)> {
        let count = wave.len();
        let queue: Mutex<VecDeque<(usize, Key)>> =
            Mutex::new(wave.into_iter().enumerate().collect());
        let done = Mutex::new(Vec::with_capacity(count));
        std::thread::scope(|scope| {
            for _ in 0..PARALLEL.min(count) {
                scope.spawn(|| {
                    loop {
                        let Some((index, key)) = queue.lock().expect("verrou").pop_front() else {
                            return;
                        };
                        let (resource, asset) = self.one(&key);
                        done.lock()
                            .expect("verrou")
                            .push((index, key, resource, asset));
                    }
                });
            }
        });
        let mut done = done.into_inner().expect("verrou");
        done.sort_by_key(|(index, ..)| *index);
        done.into_iter()
            .map(|(_, key, resource, asset)| (key, resource, asset))
            .collect()
    }

    fn one(&self, (url, kind): &Key) -> (PageResource, Option<Asset>) {
        let started = Instant::now();
        let received = self.follow(url);
        let mut resource = PageResource {
            url: url.to_string(),
            kind: *kind,
            status: None,
            size: 0.0,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            error: None,
        };
        let asset = received.and_then(|received| {
            resource.status = Some(received.meta.status);
            resource.size = received.body.len() as f64;
            asset(received, *kind)
        });
        match asset {
            Ok(asset) => (resource, Some(asset)),
            Err(error) => {
                resource.error = Some(error);
                (resource, None)
            }
        }
    }

    /// Suit les redirections une à une, pour vérifier chaque adresse.
    fn follow(&self, url: &Url) -> Result<Received, CoreError> {
        let mut url = url.clone();
        for _ in 0..=MAX_REDIRECTS {
            let mut request = (self.request)(&url)?;
            guard(&url, self.reach, &mut request)?;
            let (meta, body) = self.send(request)?;
            let next = (300..400)
                .contains(&meta.status)
                .then(|| header(&meta, "location"))
                .flatten()
                .and_then(|location| resolve(&url, location));
            match next {
                Some(next) => url = split(next).0,
                None => return Ok(Received { meta, body, url }),
            }
        }
        Err(CoreError::new("page-redirects"))
    }

    fn send(&self, mut request: ResolvedRequest) -> Result<(ResponseMeta, Vec<u8>), CoreError> {
        let timeout = || CoreError::new("page-timeout");
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(timeout());
        }
        request.settings.timeout_ms = Some(left.as_millis().max(1) as u64);
        let (tx, rx) = mpsc::channel();
        let id = self.engine.send(request, move |event| {
            let _ = tx.send(event);
        });
        let mut stopped = None;
        let result = loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            let event = match rx.recv_timeout(left.max(Duration::from_millis(50))) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    stopped.get_or_insert_with(timeout);
                    self.engine.cancel(id);
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(timeout()),
            };
            match event {
                ExecEvent::Progress { down, .. } if down > MAX_SIZE as f64 => {
                    stopped.get_or_insert_with(too_large);
                    self.engine.cancel(id);
                }
                ExecEvent::Done { meta } if meta.size > MAX_SIZE as f64 => break Err(too_large()),
                ExecEvent::Done { meta } => {
                    let body = self
                        .engine
                        .store()
                        .read(id, 0, MAX_SIZE as u64)
                        .and_then(Result::ok)
                        .unwrap_or_default();
                    break Ok((meta, body));
                }
                ExecEvent::Failed { error } => break Err(stopped.unwrap_or(error)),
                ExecEvent::Cancelled => break Err(stopped.unwrap_or_else(timeout)),
                _ => {}
            }
        };
        self.engine.store().remove(id);
        result
    }
}

fn too_large() -> CoreError {
    CoreError::new("page-too-large").arg("max", (MAX_SIZE >> 20) as f64)
}

fn header<'a>(meta: &'a ResponseMeta, name: &str) -> Option<&'a str> {
    meta.headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case(name))
        .map(|header| header.value.as_str())
}

fn asset(received: Received, kind: ResourceKind) -> Result<Asset, CoreError> {
    let Received { meta, body, url } = received;
    if !(200..300).contains(&meta.status) {
        return Err(CoreError::new("page-status").arg("status", f64::from(meta.status)));
    }
    let declared = header(&meta, "content-type").unwrap_or_default();
    let mime = declared
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    // Une page d'erreur ou de connexion répondue à la place de la ressource.
    if mime == "text/html" {
        return Err(CoreError::new("page-wrong-type").arg("type", mime));
    }
    if kind == ResourceKind::Style {
        return Ok(Asset::Style {
            text: decode(declared, &body),
            url,
        });
    }
    // Le type entre dans un attribut et dans du CSS : rien d'autre que `a/b`.
    let safe = mime.len() < 100
        && mime.split('/').count() == 2
        && mime
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/.+-".contains(&b));
    let mime = if safe {
        mime.as_str()
    } else {
        "application/octet-stream"
    };
    Ok(Asset::Data(format!(
        "data:{mime};base64,{}",
        STANDARD.encode(body)
    )))
}

/// Texte d'une page ou d'une feuille de style, d'après son BOM, son en-tête, ou la
/// déclaration écrite à son début (`<meta charset>`, `@charset`).
pub fn decode(content_type: &str, body: &[u8]) -> String {
    let label = |text: &str| {
        let lower = text.to_ascii_lowercase();
        let rest = &lower[lower.find("charset")? + "charset".len()..];
        let name = rest
            .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
            .trim_start_matches(['"', '\''])
            .split(|c: char| c.is_whitespace() || "\"';>/".contains(c))
            .next()?;
        encoding_rs::Encoding::for_label(name.as_bytes())
    };
    let start = String::from_utf8_lossy(&body[..body.len().min(1024)]);
    let encoding = label(content_type)
        .or_else(|| label(&start))
        .unwrap_or(encoding_rs::UTF_8);
    encoding.decode(body).0.into_owned()
}

#[cfg(test)]
mod tests;
