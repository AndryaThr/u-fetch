//! Relais d'équipe (plan 67) : `ufetch serve --relay` envoie, pour les pages de
//! l'équipe, les requêtes HTTP que leur navigateur refuserait (CORS, en-têtes).
//!
//! Il ne sait que relayer : aucune commande de l'application, aucun fichier, aucun
//! secret du serveur. Chaque appel porte le jeton d'un membre, ne vise que les hôtes
//! autorisés (redirections comprises), et laisse une ligne de journal.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uf_core::CoreError;
use uf_core::exec::{ExecEvent, Header, HttpEngine, RequestBody};
use url::Url;

use crate::guard::{bearer, same};
use crate::{Bound, Running, page};

/// Description de la requête à relayer, puis de sa réponse (JSON en base64).
const ASK: &str = "x-ufetch-request";
const ANSWER: &str = "x-ufetch-response";
/// Échec du relais ou de la requête : une [`CoreError`], même codage.
const ERROR: &str = "x-ufetch-error";

/// Corps le plus grand accepté d'une page : il est gardé en mémoire.
const MAX_BODY: usize = 100 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
/// Morceaux d'un flux d'événements en attente de la page.
const PENDING: usize = 256;
/// Un jeton plus court se devine.
const MIN_TOKEN: usize = 20;

/// Écrit une ligne du journal.
pub type Journal = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Options {
    pub listen: SocketAddr,
    /// `api.example.com`, `*.example.com` ou `hôte:port`.
    pub hosts: Vec<String>,
    pub members: Vec<Member>,
    /// Origines des pages servies ailleurs que par ce relais.
    pub origins: Vec<String>,
    pub journal: Journal,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("listen", &self.listen)
            .field("hosts", &self.hosts)
            .finish_non_exhaustive()
    }
}

/// Membre de l'équipe : son nom, pour le journal, et son jeton.
pub struct Member {
    name: String,
    token: String,
}

impl std::fmt::Debug for Member {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Member").field(&self.name).finish()
    }
}

/// Lit le fichier des jetons : un membre par ligne, `nom jeton`, `#` pour commenter.
pub fn members(text: &str) -> Result<Vec<Member>, CoreError> {
    let mut out: Vec<Member> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let invalid = |reason: &str| {
            CoreError::new("relay-tokens-invalid")
                .arg("line", (index + 1).to_string())
                .arg("reason", reason)
        };
        let mut words = line.split_whitespace();
        let (Some(name), Some(token), None) = (words.next(), words.next(), words.next()) else {
            return Err(invalid("expected: name token"));
        };
        if token.len() < MIN_TOKEN {
            return Err(invalid("the token is too short"));
        }
        if out.iter().any(|member| member.token == token) {
            return Err(invalid("the token is already used"));
        }
        out.push(Member {
            name: name.to_owned(),
            token: token.to_owned(),
        });
    }
    if out.is_empty() {
        return Err(CoreError::new("relay-tokens-missing"));
    }
    Ok(out)
}

/// Hôtes que le relais accepte de joindre.
#[derive(Debug)]
struct Hosts(Vec<Pattern>);

#[derive(Debug)]
struct Pattern {
    /// Sans `*.` quand `wide`.
    host: String,
    port: Option<u16>,
    /// Les sous-domaines, sans le domaine lui-même.
    wide: bool,
}

impl Hosts {
    fn parse(list: &[String]) -> Result<Self, CoreError> {
        let mut out = Vec::new();
        for text in list.iter().flat_map(|text| text.split(',')) {
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let invalid = || CoreError::new("relay-host-invalid").arg("host", text);
            let (wide, rest) = match text.strip_prefix("*.") {
                Some(rest) => (true, rest),
                None => (false, text),
            };
            // Lu comme l'hôte d'une URL : mêmes minuscules, même Punycode, même IPv6.
            let url = Url::parse(&format!("http://{rest}")).map_err(|_| invalid())?;
            let plain = url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
                && url.username().is_empty()
                && !rest.contains(['*', '/']);
            let host = url.host_str().filter(|_| plain).ok_or_else(invalid)?;
            // `Url` efface le port par défaut, écrit ici exprès.
            let port = rest
                .rsplit_once(':')
                .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|(_, port)| port.parse().ok());
            out.push(Pattern {
                host: host.to_owned(),
                port,
                wide,
            });
        }
        if out.is_empty() {
            return Err(CoreError::new("relay-hosts-missing"));
        }
        Ok(Self(out))
    }

    /// Sans port écrit, une règle n'ouvre que ceux de HTTP et HTTPS.
    fn allow(&self, url: &Url) -> bool {
        let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
            return false;
        };
        matches!(url.scheme(), "http" | "https")
            && self.0.iter().any(|pattern| {
                let named = if pattern.wide {
                    host.strip_suffix(&pattern.host)
                        .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.'))
                } else {
                    host == pattern.host
                };
                named
                    && match pattern.port {
                        Some(expected) => port == expected,
                        None => matches!(port, 80 | 443),
                    }
            })
    }
}

struct Relay {
    engine: HttpEngine,
    hosts: Hosts,
    members: Vec<Member>,
    origins: Vec<String>,
    journal: Journal,
}

/// Démarre le relais, qui sert aussi l'interface web.
pub fn start(options: Options) -> Result<Running, CoreError> {
    let relay = Arc::new(Relay {
        engine: HttpEngine::start(),
        hosts: Hosts::parse(&options.hosts)?,
        members: options.members,
        origins: options
            .origins
            .iter()
            .map(|origin| origin.trim_end_matches('/').to_ascii_lowercase())
            .collect(),
        journal: options.journal,
    });
    let router = Router::new()
        .route("/api/relay", post(forward))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .route("/api/{*rest}", get(|| async { StatusCode::NOT_FOUND }))
        .fallback(page::alone)
        .layer(axum::middleware::from_fn_with_state(relay.clone(), cors))
        .with_state(relay);
    Ok(Bound::open(options.listen)?.serve(router, String::new()))
}

/// Ouvre le relais aux pages admises. Le jeton suffit à protéger les appels : il
/// n'est jamais envoyé tout seul par un navigateur.
async fn cors(State(relay): State<Arc<Relay>>, request: Request, next: Next) -> Response {
    let origin = request.headers().get(header::ORIGIN).cloned();
    let known = origin.filter(|origin| {
        origin
            .to_str()
            .is_ok_and(|origin| relay.origins.iter().any(|known| known == origin))
    });
    let mut response = if request.method() == axum::http::Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(request).await
    };
    if let Some(origin) = known {
        let headers = response.headers_mut();
        for (name, value) in [
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, origin),
            (header::VARY, HeaderValue::from_static("Origin")),
            (
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("Authorization, Content-Type, X-Ufetch-Request"),
            ),
            (
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                HeaderValue::from_static("X-Ufetch-Response, X-Ufetch-Error"),
            ),
        ] {
            headers.insert(name, value);
        }
    }
    response
}

/// Requête telle que la page l'aurait donnée à `fetch`.
#[derive(Deserialize)]
struct Ask {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: bool,
    follow: bool,
    timeout: Option<u64>,
    /// Le délai ne compte, après les en-têtes, que le temps sans donnée.
    #[serde(default)]
    idle: bool,
}

#[derive(Serialize)]
struct Answer {
    status: u16,
    reason: String,
    headers: Vec<(String, String)>,
    url: String,
    redirected: bool,
}

async fn forward(State(relay): State<Arc<Relay>>, headers: HeaderMap, body: Bytes) -> Response {
    let given = bearer(&headers).unwrap_or_default().as_bytes();
    // Tous les jetons sont comparés : le temps de réponse n'en désigne aucun.
    let member = relay.members.iter().fold(None, |found, member| {
        if same(given, member.token.as_bytes()) {
            Some(member)
        } else {
            found
        }
    });
    let Some(member) = member else {
        return refuse(StatusCode::UNAUTHORIZED, &CoreError::new("relay-refused"));
    };
    let ask = headers
        .get(ASK)
        .and_then(|text| STANDARD.decode(text.as_bytes()).ok())
        .and_then(|text| serde_json::from_slice::<Ask>(&text).ok());
    let Some(ask) = ask else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let name = member.name.clone();
    match send(relay, name, ask, body).await {
        Ok(response) => response,
        Err(error) => refuse(StatusCode::BAD_GATEWAY, &error),
    }
}

fn refuse(status: StatusCode, error: &CoreError) -> Response {
    (status, [(ERROR, encoded(error))]).into_response()
}

fn encoded(value: &impl Serialize) -> String {
    STANDARD.encode(serde_json::to_vec(value).unwrap_or_default())
}

/// Ligne de journal, sans la requête de l'URL : elle porte parfois un secret.
fn note(relay: &Relay, member: &str, method: &str, url: &Url, outcome: &str) {
    let (host, path) = (url.host_str().unwrap_or_default(), url.path());
    let port = url
        .port()
        .map(|port| format!(":{port}"))
        .unwrap_or_default();
    (relay.journal)(&format!(
        "{member} {method} {}://{host}{port}{path} {outcome}",
        url.scheme()
    ));
}

/// Envoie la requête, redirections comprises : chacune doit rester chez les hôtes
/// autorisés, ce que libcurl ne vérifierait pas.
async fn send(
    relay: Arc<Relay>,
    member: String,
    ask: Ask,
    body: Bytes,
) -> Result<Response, CoreError> {
    let mut url = Url::parse(&ask.url)
        .map_err(|_| CoreError::new("relay-host-refused").arg("host", ask.url.as_str()))?;
    let mut method = ask.method.to_ascii_uppercase();
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
        return Err(CoreError::new("http-failed").arg("message", "invalid method"));
    }
    let mut headers: Vec<Header> = ask
        .headers
        .iter()
        // Refaits d'après ce qui part vraiment.
        .filter(|(name, _)| {
            !["content-length", "transfer-encoding", "connection"]
                .contains(&name.to_ascii_lowercase().as_str())
        })
        .map(|(name, value)| Header::new(name, value))
        .collect();
    let mut body = ask.body.then_some(body);
    let mut hops = 0;
    loop {
        if !relay.hosts.allow(&url) {
            note(&relay, &member, &method, &url, "refused");
            return Err(CoreError::new("relay-host-refused")
                .arg("host", url.host_str().unwrap_or_default()));
        }
        let mut request = uf_core::send::plain(&method, url.as_str())?;
        request.headers.clone_from(&headers);
        request.body = body
            .as_ref()
            .map_or(RequestBody::None, |body| RequestBody::Bytes(body.to_vec()));
        request.settings.follow_redirects = Some(false);
        request.settings.decompress = Some(true);
        // La page compte aussi, et sait dire ce qu'elle a reçu : elle passe avant.
        request.settings.timeout_ms = ask.timeout.map(|ms| ms.saturating_add(1000));
        request.reception.idle = ask.idle;
        // Le proxy du serveur n'est pas celui de l'équipe, et contournerait la liste.
        request.settings.proxy = Some("none".to_owned());
        let head = match exchange(&relay, request, ask.follow).await {
            Ok(head) => head,
            Err(error) => {
                note(&relay, &member, &method, &url, &error.code);
                return Err(error);
            }
        };
        note(&relay, &member, &method, &url, &head.status.to_string());
        let next = head
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case("location"))
            .filter(|_| ask.follow && is_redirect(head.status))
            .and_then(|header| url.join(&header.value).ok());
        let Some(next) = next else {
            // La taille annoncée est celle du body compressé.
            let packed = head
                .headers
                .iter()
                .any(|h| h.name.eq_ignore_ascii_case("content-encoding"));
            let answer = Answer {
                status: head.status,
                reason: StatusCode::from_u16(head.status)
                    .ok()
                    .and_then(|status| status.canonical_reason())
                    .unwrap_or_default()
                    .to_owned(),
                headers: head
                    .headers
                    .into_iter()
                    .filter(|h| {
                        let name = h.name.to_ascii_lowercase();
                        !(["content-encoding", "transfer-encoding"].contains(&name.as_str())
                            || packed && name == "content-length")
                    })
                    .map(|h| (h.name, h.value))
                    .collect(),
                url: url.into(),
                redirected: hops > 0,
            };
            return Ok(([(ANSWER, encoded(&answer))], head.body).into_response());
        };
        hops += 1;
        if hops > MAX_REDIRECTS {
            return Err(CoreError::new("http-too-many-redirects"));
        }
        let to_get = head.status == 303 && method != "HEAD"
            || matches!(head.status, 301 | 302) && method == "POST";
        if to_get {
            method = "GET".to_owned();
            body = None;
            headers.retain(|h| !h.name.eq_ignore_ascii_case("content-type"));
        }
        if next.origin() != url.origin() {
            headers.retain(|h| {
                !["authorization", "cookie", "host"].contains(&h.name.to_ascii_lowercase().as_str())
            });
        }
        url = next;
    }
}

struct Head {
    status: u16,
    headers: Vec<Header>,
    body: Body,
}

/// Annule l'envoi si la page est partie avant la fin.
struct Sending {
    relay: Arc<Relay>,
    id: u32,
    over: bool,
}

impl Drop for Sending {
    fn drop(&mut self) {
        if !self.over {
            self.relay.engine.cancel(self.id);
        }
        self.relay.engine.store().remove(self.id);
    }
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Un aller-retour. La réponse part dès ses en-têtes, au rythme où la page la lit :
/// rien n'est gardé ici, quelle que soit sa taille.
async fn exchange(
    relay: &Arc<Relay>,
    request: uf_core::exec::ResolvedRequest,
    follow: bool,
) -> Result<Head, CoreError> {
    let (events, mut event) = mpsc::unbounded_channel();
    let (chunks, chunk) = mpsc::channel::<Vec<u8>>(PENDING);
    let id = relay.engine.relay(
        request,
        move |event| {
            // Les nouvelles de l'avancement ne servent à personne ici.
            if !matches!(event, ExecEvent::Progress { .. }) {
                let _ = events.send(event);
            }
        },
        move |data| chunks.try_send(data.to_vec()).is_ok(),
    );
    let mut sending = Sending {
        relay: relay.clone(),
        id,
        over: false,
    };
    loop {
        match event.recv().await {
            Some(ExecEvent::Headers {
                status, headers, ..
            }) => {
                // Le body d'une redirection suivie n'intéresse personne.
                let elsewhere = headers
                    .iter()
                    .any(|h| h.name.eq_ignore_ascii_case("location"));
                let body = if follow && is_redirect(status) && elsewhere {
                    Body::empty()
                } else {
                    live(sending, chunk, event)
                };
                return Ok(Head {
                    status,
                    headers,
                    body,
                });
            }
            Some(ExecEvent::Failed { error }) => {
                sending.over = true;
                return Err(error);
            }
            Some(ExecEvent::Done { .. } | ExecEvent::Cancelled) | None => {
                return Err(CoreError::new("request-cancelled"));
            }
            Some(_) => {}
        }
    }
}

/// Body d'une réponse, au fil de l'eau. L'envoi vit autant que lui. Une réponse
/// coupée finit par une erreur : la page ne doit pas la croire complète.
fn live(
    sending: Sending,
    chunk: mpsc::Receiver<Vec<u8>>,
    event: mpsc::UnboundedReceiver<ExecEvent>,
) -> Body {
    let state = (sending, chunk, event);
    Body::from_stream(futures_util::stream::unfold(
        state,
        |(mut sending, mut chunk, mut event)| async move {
            if sending.over {
                return None;
            }
            // La file se ferme avec l'envoi, une fois ses derniers morceaux lus.
            if let Some(data) = chunk.recv().await {
                sending.relay.engine.resume(sending.id);
                return Some((Ok(data), (sending, chunk, event)));
            }
            let cause = loop {
                match event.recv().await {
                    Some(ExecEvent::Done { .. }) => break None,
                    Some(ExecEvent::Failed { error }) => break Some(error.code),
                    Some(ExecEvent::Cancelled) | None => break Some("request-cancelled".into()),
                    Some(_) => {}
                }
            };
            sending.over = true;
            cause.map(|cause| (Err(std::io::Error::other(cause)), (sending, chunk, event)))
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(rules: &[&str], url: &str) -> bool {
        let rules: Vec<String> = rules.iter().map(|rule| (*rule).to_owned()).collect();
        Hosts::parse(&rules)
            .unwrap()
            .allow(&Url::parse(url).unwrap())
    }

    #[test]
    fn only_listed_hosts_are_reached() {
        let rules = [
            "api.example.com, *.exemple.org",
            "local.test:8443",
            "10.0.0.5",
        ];
        for url in [
            "https://api.example.com/a?b",
            "http://API.example.com/",
            "https://a.b.exemple.org/",
            "https://local.test:8443/",
            "http://10.0.0.5/",
        ] {
            assert!(allowed(&rules, url), "{url}");
        }
        for url in [
            "https://exemple.org/",
            "https://fauxexemple.org/",
            "https://api.example.com.evil.test/",
            "https://api.example.com@evil.test/",
            "https://api.example.com:22/",
            "https://local.test/",
            "http://127.0.0.1/",
            "http://169.254.169.254/latest/meta-data",
            "http://167772165.evil.test/",
            "ftp://api.example.com/",
            "file:///etc/passwd",
        ] {
            assert!(!allowed(&rules, url), "{url}");
        }
    }

    #[test]
    fn a_host_list_is_required_and_readable() {
        for list in [vec![], vec![String::new()], vec![" , ".to_owned()]] {
            assert_eq!(Hosts::parse(&list).unwrap_err().code, "relay-hosts-missing");
        }
        for bad in ["*", "https://a.test", "a.test/x", "*.*.test", "u@a.test"] {
            assert_eq!(
                Hosts::parse(&[bad.to_owned()]).unwrap_err().code,
                "relay-host-invalid",
                "{bad}"
            );
        }
    }

    #[test]
    fn every_member_has_a_long_token_of_its_own() {
        let long = "0123456789abcdef0123";
        let read = members(&format!("# équipe\n\nada {long}\nbob {long}4\n")).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(
            members("# rien\n").unwrap_err().code,
            "relay-tokens-missing"
        );
        for bad in [
            "ada".to_owned(),
            "ada court".to_owned(),
            format!("a {long}\nb {long}"),
        ] {
            assert_eq!(members(&bad).unwrap_err().code, "relay-tokens-invalid");
        }
    }
}
