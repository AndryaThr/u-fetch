//! Obtention, renouvellement et révocation des jetons OAuth 2 (plan 28).
//!
//! Une [`Session`] relie la requête rendue, la configuration OAuth 2 dont elle
//! hérite et les jetons chiffrés de `.ufetch/local.db` ([`crate::oauth_tokens`]).
//! Les échanges partent par l'envoi injecté du [`crate::runner::Pipeline`], avec
//! les réglages TLS et proxy de la requête ; le navigateur est ouvert par
//! l'appelant ([`Interaction`]).

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use uf_auth::oauth2::{self, OAuth2Config, Tokens};
use uf_db::LocalDb;
use uf_exec::{Header, RequestBody, ResolvedRequest};
use uf_model::auth::AuthConfig;
use uf_model::node::Node;
use uf_model::{CoreError, ErrorArg};

use crate::oauth_tokens;
use crate::request::EffectiveRequest;
use crate::scripts::SendFn;
use crate::secrets::SecretStore;
use crate::send::Exchange;
use crate::tree::Tree;

/// Temps laissé à l'utilisateur pour se connecter dans son navigateur.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
/// Taille maximale d'une requête reçue sur l'adresse de retour.
const CALLBACK_LIMIT: usize = 64 * 1024;

/// Deux envois simultanés ne doivent pas consommer le même jeton de
/// renouvellement : les serveurs qui les font tourner révoqueraient le second.
static RENEWAL: Mutex<()> = Mutex::new(());

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Adresse web, seule forme acceptée : ces URL viennent de collections partagées
/// ou du serveur, et l'une d'elles est ouverte par le système.
fn web_url(field: &str, text: &str) -> Result<String, CoreError> {
    match url::Url::parse(text) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => Ok(url.into()),
        Ok(url) => Err(CoreError::new("oauth-url-scheme")
            .arg("field", field.to_owned())
            .arg("scheme", url.scheme().to_owned())),
        Err(error) => Err(CoreError::new("auth-url-invalid").arg("message", error.to_string())),
    }
}

/// Étape d'une obtention interactive, pour l'UI.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(
    tag = "step",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum OAuthProgress {
    /// Le navigateur est ouvert ; on attend son retour.
    Browser { url: String },
    /// Code à saisir sur la page du fournisseur (flux appareil).
    Device { user_code: String, url: String },
}

/// Textes de la page affichée par le navigateur au retour.
#[derive(Debug, Clone, Default)]
pub struct CallbackPage {
    pub done: String,
    pub failed: String,
}

/// Ce que l'obtention interactive demande à l'application.
pub struct Interaction<'a> {
    /// Ouvre une adresse web dans le navigateur du système.
    pub open: &'a dyn Fn(&str) -> Result<(), CoreError>,
    pub progress: &'a dyn Fn(OAuthProgress),
    pub cancel: &'a AtomicBool,
    pub page: CallbackPage,
    /// Hôte qui reçoit lui-même le retour ; sinon, un port local l'attend.
    pub redirect: Option<Redirect<'a>>,
}

/// Retour reçu par l'hôte : une page web n'écoute aucun port.
pub struct Redirect<'a> {
    /// Adresse annoncée au fournisseur.
    pub uri: String,
    /// Ouvre l'adresse donnée et rend les paramètres du retour, `None` si
    /// l'utilisateur renonce.
    pub visit: &'a dyn Fn(&str) -> Option<String>,
}

impl std::fmt::Debug for Redirect<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Redirect")
            .field("uri", &self.uri)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Interaction<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Interaction").finish_non_exhaustive()
    }
}

impl Interaction<'_> {
    fn check(&self, deadline: Instant) -> Result<(), CoreError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(CoreError::new("oauth-cancelled"))
        } else if Instant::now() >= deadline {
            Err(CoreError::new("oauth-timeout"))
        } else {
            Ok(())
        }
    }
}

/// Jeton enregistré, tel que l'UI le montre : jamais sa valeur.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OAuthTokenInfo {
    /// Emplacement du jeton, à rendre à [`delete`].
    pub key: String,
    /// Fichier qui définit l'authentification, s'il existe encore.
    pub path: Option<String>,
    /// Expiration en millisecondes Unix, si le serveur l'a donnée.
    pub expires_at: Option<f64>,
    pub scope: Option<String>,
    /// Un jeton de renouvellement est enregistré.
    pub renewable: bool,
    /// Contenu du jeton d'accès s'il s'agit d'un JWT (JSON mis en forme).
    pub claims: Option<String>,
}

fn info(key: String, tokens: &Tokens, path: Option<String>) -> OAuthTokenInfo {
    OAuthTokenInfo {
        key,
        path,
        expires_at: tokens.expires_at.map(|at| at as f64),
        scope: tokens.scope.clone(),
        renewable: tokens.refresh_token.is_some(),
        claims: oauth2::claims(&tokens.access_token)
            .and_then(|claims| serde_json::to_string_pretty(&claims).ok()),
    }
}

fn open_db(root: &std::path::Path) -> Result<LocalDb, CoreError> {
    LocalDb::open(&root.join(".ufetch").join("local.db"))
}

/// Jetons enregistrés d'une collection.
pub fn list(
    tree: &Tree,
    secrets: &dyn SecretStore,
    collection_id: &str,
) -> Result<Vec<OAuthTokenInfo>, CoreError> {
    let db = open_db(tree.root())?;
    Ok(oauth_tokens::list(&db, secrets, collection_id)?
        .into_iter()
        .map(|(key, tokens)| {
            let path = key
                .rsplit_once('/')
                .and_then(|(item, _)| tree.auth_path_of_id(item));
            info(key, &tokens, path)
        })
        .collect())
}

/// Oublie un jeton enregistré, sans prévenir le serveur.
pub fn delete(tree: &Tree, collection_id: &str, key: &str) -> Result<bool, CoreError> {
    oauth_tokens::delete(&open_db(tree.root())?, collection_id, key)
}

/// Sans jeton dans la configuration, le code généré en montre l'emplacement.
pub fn with_placeholder(mut request: EffectiveRequest) -> EffectiveRequest {
    if let Some(AuthConfig::OAuth2(map)) = &mut request.auth
        && uf_auth::text(map, "accessToken").is_none()
        && uf_auth::text(map, "token").is_none()
    {
        map.0.retain(|(key, _)| key != "accessToken");
        map.0
            .push(("accessToken".into(), Node::string("<access_token>")));
    }
    request
}

/// Jetons OAuth 2 d'une requête rendue.
pub struct Session {
    root: PathBuf,
    collection_id: String,
    key: String,
    path: Option<String>,
    config: OAuth2Config,
    request: EffectiveRequest,
    send: Arc<SendFn>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// `None` si la requête n'est pas en OAuth 2, ou porte déjà son jeton
    /// (`accessToken`, ou l'ancien champ `token`).
    pub fn new(
        root: &std::path::Path,
        collection_id: &str,
        request: &EffectiveRequest,
        send: Arc<SendFn>,
    ) -> Result<Option<Self>, CoreError> {
        let Some(AuthConfig::OAuth2(map)) = &request.auth else {
            return Ok(None);
        };
        if uf_auth::text(map, "accessToken").is_some() || uf_auth::text(map, "token").is_some() {
            return Ok(None);
        }
        let config = OAuth2Config::from_map(map)?;
        let source = request.auth_source.as_ref();
        let item = source.map_or("", |source| source.item_id.as_str());
        Ok(Some(Self {
            root: root.to_path_buf(),
            collection_id: collection_id.to_owned(),
            key: format!("{item}/{}", config.fingerprint()),
            path: source.map(|source| source.path.clone()),
            config,
            request: request.clone(),
            send,
        }))
    }

    /// Emplacement du jeton de cette session.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn stored(&self, secrets: &dyn SecretStore) -> Result<Option<Tokens>, CoreError> {
        oauth_tokens::load(
            &open_db(&self.root)?,
            secrets,
            &self.collection_id,
            &self.key,
        )
    }

    fn save(&self, secrets: &dyn SecretStore, tokens: &Tokens) -> Result<(), CoreError> {
        let db = open_db(&self.root)?;
        oauth_tokens::save(&db, secrets, &self.collection_id, &self.key, tokens)
    }

    fn info(&self, tokens: &Tokens) -> OAuthTokenInfo {
        info(self.key.clone(), tokens, self.path.clone())
    }

    /// État du jeton de cette requête, sans réseau.
    pub fn status(&self, secrets: &dyn SecretStore) -> Result<Option<OAuthTokenInfo>, CoreError> {
        Ok(self.stored(secrets)?.map(|tokens| self.info(&tokens)))
    }

    /// Requête prête à partir avec `token`.
    pub fn resolve(&self, token: &str) -> Result<ResolvedRequest, CoreError> {
        let mut request = self.request.clone();
        if let Some(AuthConfig::OAuth2(map)) = &mut request.auth {
            // Un champ laissé vide serait lu avant le jeton.
            map.0.retain(|(key, _)| key != "accessToken");
            map.0.push(("accessToken".into(), Node::string(token)));
        }
        crate::request::resolve(&request, &self.root)
    }

    /// Jeton à utiliser maintenant : enregistré, renouvelé s'il expire, ou obtenu
    /// si le flux ne demande personne.
    pub fn authorize(&self, secrets: &dyn SecretStore) -> Result<String, CoreError> {
        let Some(tokens) = self.stored(secrets)? else {
            if self.config.is_unattended() {
                return Ok(self.unattended(secrets)?.access_token);
            }
            return Err(CoreError::new("oauth-token-needed"));
        };
        let now = now_ms();
        if !tokens.expires_soon(now) {
            return Ok(tokens.access_token);
        }
        match self.renew(secrets, &tokens.access_token) {
            Ok(Some(renewed)) => Ok(renewed),
            // Pas de renouvellement possible : le serveur dira ce qu'il en pense.
            Ok(None) => Ok(tokens.access_token),
            // Encore valable quelques secondes : l'échec n'est pas bloquant.
            Err(_) if tokens.expires_at.is_some_and(|at| at > now) => Ok(tokens.access_token),
            Err(error) => Err(error),
        }
    }

    /// Remplace un jeton d'accès expiré ou refusé. `None` si rien ne le permet.
    pub fn renew(
        &self,
        secrets: &dyn SecretStore,
        rejected: &str,
    ) -> Result<Option<String>, CoreError> {
        let _guard = RENEWAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let stored = self.stored(secrets)?;
        // Un autre envoi vient de le renouveler.
        if let Some(tokens) = &stored
            && tokens.access_token != rejected
        {
            return Ok(Some(tokens.access_token.clone()));
        }
        let refresh = stored.and_then(|tokens| tokens.refresh_token.map(|r| (r, tokens.scope)));
        if let Some((refresh, scope)) = refresh {
            match self.exchange(&self.config.refresh_form(&refresh)) {
                Ok(mut tokens) => {
                    // RFC 6749 §6 : absent, l'ancien reste valable.
                    tokens.refresh_token.get_or_insert(refresh);
                    tokens.scope = tokens.scope.or(scope);
                    self.save(secrets, &tokens)?;
                    return Ok(Some(tokens.access_token));
                }
                Err(error) if !self.config.is_unattended() => return Err(error),
                Err(_) => {}
            }
        }
        if self.config.is_unattended() {
            return Ok(Some(self.unattended(secrets)?.access_token));
        }
        Ok(None)
    }

    /// Obtient de nouveaux jetons par le flux configuré, et les enregistre.
    pub fn obtain(
        &self,
        secrets: &dyn SecretStore,
        interaction: &Interaction<'_>,
    ) -> Result<OAuthTokenInfo, CoreError> {
        let tokens = match self.config.grant.as_str() {
            "client_credentials" | "password" => return Ok(self.info(&self.unattended(secrets)?)),
            "authorization_code" | "implicit" => self.browser(interaction)?,
            "device_code" => self.device(interaction)?,
            other => {
                return Err(CoreError::new("auth-oauth2-grant").arg("grant", other.to_owned()));
            }
        };
        self.save(secrets, &tokens)?;
        Ok(self.info(&tokens))
    }

    /// Révoque les jetons auprès du serveur (RFC 7009), puis les oublie.
    pub fn revoke(&self, secrets: &dyn SecretStore) -> Result<(), CoreError> {
        let url = self.endpoint("revocationUrl", self.config.revocation_url.as_deref())?;
        let Some(tokens) = self.stored(secrets)? else {
            return Ok(());
        };
        let refresh = tokens.refresh_token.as_deref();
        for (token, hint) in [
            (refresh, "refresh_token"),
            (Some(tokens.access_token.as_str()), "access_token"),
        ] {
            let Some(token) = token else { continue };
            let answer = self.post(&url, &self.config.revoke_form(token, hint))?;
            if !(200..300).contains(&answer.meta.status) {
                return Err(CoreError::new("oauth-revoke-failed")
                    .arg("status", i64::from(answer.meta.status)));
            }
        }
        oauth_tokens::delete(&open_db(&self.root)?, &self.collection_id, &self.key)?;
        Ok(())
    }

    fn unattended(&self, secrets: &dyn SecretStore) -> Result<Tokens, CoreError> {
        let tokens = self.exchange(&self.config.token_form(None, None, None, None)?)?;
        self.save(secrets, &tokens)?;
        Ok(tokens)
    }

    fn endpoint(&self, field: &str, url: Option<&str>) -> Result<String, CoreError> {
        let url = url.ok_or_else(|| {
            CoreError::new("auth-config-missing")
                .arg("field", field.to_owned())
                .arg("kind", "oauth2")
        })?;
        web_url(field, url)
    }

    /// Formulaire envoyé avec le réseau (TLS, proxy, délais) de la requête, mais
    /// sans ses en-têtes ni ses cookies.
    fn post(&self, url: &str, form: &[(String, String)]) -> Result<Exchange, CoreError> {
        let mut request = self.request.clone();
        request.method = "POST".into();
        request.url = url.to_owned();
        request.headers.clear();
        request.params.clear();
        request.path_params.clear();
        request.body = None;
        request.auth = None;
        // Une redirection enverrait les secrets ailleurs.
        request.settings.follow_redirects = Some(false);
        let mut resolved = crate::request::resolve(&request, &self.root)?;
        resolved
            .headers
            .push(Header::new("Accept", "application/json"));
        resolved.headers.push(Header::new(
            "Content-Type",
            "application/x-www-form-urlencoded",
        ));
        if let Some(authorization) = self.config.client_authorization() {
            resolved
                .headers
                .push(Header::new("Authorization", authorization));
        }
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        resolved.body = RequestBody::Bytes(body.into_bytes());
        (self.send)(resolved)
    }

    fn exchange(&self, form: &[(String, String)]) -> Result<Tokens, CoreError> {
        let url = self.endpoint("tokenUrl", self.config.token_url.as_deref())?;
        let answer = self.post(&url, form)?;
        let parsed = oauth2::parse_tokens(&answer.body, now_ms());
        match parsed {
            // Une page d'erreur HTML n'apprend rien : son statut, si.
            Err(error)
                if error.code == "auth-oauth2-token"
                    && !(200..300).contains(&answer.meta.status) =>
            {
                Err(CoreError::new("oauth-token-status")
                    .arg("status", i64::from(answer.meta.status)))
            }
            other => other,
        }
    }

    /// Code d'autorisation (PKCE) ou flux implicite, par le navigateur.
    fn browser(&self, interaction: &Interaction<'_>) -> Result<Tokens, CoreError> {
        self.endpoint("authUrl", self.config.auth_url.as_deref())?;
        let implicit = self.config.is_implicit();
        if !implicit {
            self.endpoint("tokenUrl", self.config.token_url.as_deref())?;
        }
        let back = match &interaction.redirect {
            Some(redirect) => Return::Host(redirect),
            None => Return::Port(Callback::bind(self.config.redirect_uri.as_deref())?),
        };
        let redirect = match &back {
            Return::Host(redirect) => redirect.uri.clone(),
            Return::Port(callback) => callback.uri.clone(),
        };
        let state = oauth2::state()?;
        let verifier = (!implicit && self.config.pkce)
            .then(oauth2::code_verifier)
            .transpose()?;
        let challenge = verifier.as_deref().map(oauth2::code_challenge);
        let url = self
            .config
            .authorize_url(&state, challenge.as_deref(), &redirect)?;
        (interaction.progress)(OAuthProgress::Browser { url: url.clone() });
        let answer = match back {
            Return::Host(redirect) => {
                let returned =
                    (redirect.visit)(&url).ok_or_else(|| CoreError::new("oauth-cancelled"))?;
                accept(parameters(&returned), &state)?
                    .ok_or_else(|| CoreError::new("oauth-redirect-state"))?
            }
            Return::Port(callback) => {
                (interaction.open)(&url)?;
                callback.wait(&state, interaction)?
            }
        };
        if implicit {
            let fields: std::collections::BTreeMap<_, _> = answer.into_iter().collect();
            let json = serde_json::json!(fields).to_string();
            return oauth2::parse_tokens(json.as_bytes(), now_ms());
        }
        let code = answer
            .into_iter()
            .find_map(|(name, value)| (name == "code").then_some(value));
        // `redirect_uri` doit être celle de la demande (RFC 6749 §4.1.3).
        let mut config = self.config.clone();
        config.redirect_uri = Some(redirect);
        self.exchange(&config.token_form(code.as_deref(), verifier.as_deref(), None, None)?)
    }

    /// Flux appareil (RFC 8628) : code à saisir, puis interrogation du serveur.
    fn device(&self, interaction: &Interaction<'_>) -> Result<Tokens, CoreError> {
        let url = self.endpoint("deviceUrl", self.config.device_url.as_deref())?;
        let answer = self.post(&url, &self.config.device_form())?;
        let reply: serde_json::Value = serde_json::from_slice(&answer.body).unwrap_or_default();
        let text = |key: &str| reply.get(key).and_then(|v| v.as_str()).map(str::to_owned);
        if let Some(reason) = text("error") {
            return Err(CoreError::new("auth-oauth2-refused")
                .arg("reason", reason)
                .arg("message", text("error_description").unwrap_or_default()));
        }
        let (Some(device_code), Some(user_code), Some(page)) = (
            text("device_code"),
            text("user_code"),
            text("verification_uri").or_else(|| text("verification_url")),
        ) else {
            return Err(
                CoreError::new("oauth-token-status").arg("status", i64::from(answer.meta.status))
            );
        };
        let page = web_url("verification_uri", &page)?;
        let complete = match text("verification_uri_complete") {
            Some(url) => web_url("verification_uri_complete", &url)?,
            None => page.clone(),
        };
        let number = |key: &str| reply.get(key).and_then(serde_json::Value::as_u64);
        let mut interval = Duration::from_secs(number("interval").unwrap_or(5).min(60));
        let lifetime = Duration::from_secs(number("expires_in").unwrap_or(600).min(3600));
        let deadline = Instant::now() + lifetime;
        (interaction.progress)(OAuthProgress::Device {
            user_code,
            url: page,
        });
        (interaction.open)(&complete)?;
        let form = self
            .config
            .token_form(None, None, None, Some(&device_code))?;
        loop {
            let next = Instant::now() + interval.max(Duration::from_millis(50));
            while Instant::now() < next {
                interaction.check(deadline)?;
                std::thread::sleep(Duration::from_millis(50));
            }
            match self.exchange(&form) {
                Err(error) if error.code == "auth-oauth2-refused" => {
                    match error.args.get("reason") {
                        Some(ErrorArg::Text(reason)) if reason == "authorization_pending" => {}
                        Some(ErrorArg::Text(reason)) if reason == "slow_down" => {
                            interval += Duration::from_secs(5)
                        }
                        _ => return Err(error),
                    }
                }
                other => return other,
            }
        }
    }
}

/// Par où revient le navigateur.
enum Return<'a> {
    Host(&'a Redirect<'a>),
    Port(Callback),
}

/// Petit serveur local qui reçoit le retour du navigateur (RFC 8252 §7.3).
struct Callback {
    listener: TcpListener,
    /// Adresse annoncée au fournisseur.
    uri: String,
    path: String,
}

/// Paramètres reçus, dans l'ordre.
type Answer = Vec<(String, String)>;

fn parameters(text: &str) -> Answer {
    url::form_urlencoded::parse(text.as_bytes())
        .into_owned()
        .collect()
}

/// Vérifie un retour : `None` s'il ne porte pas `state`, donc ne répond pas à
/// cette demande ; une erreur si le fournisseur refuse.
fn accept(answer: Answer, state: &str) -> Result<Option<Answer>, CoreError> {
    let get = |key: &str| answer.iter().find(|(name, _)| name == key);
    if get("state").is_none_or(|(_, value)| value != state) {
        return Ok(None);
    }
    if let Some((_, reason)) = get("error") {
        let message = get("error_description").map(|(_, value)| value.clone());
        return Err(CoreError::new("auth-oauth2-refused")
            .arg("reason", reason.clone())
            .arg("message", message.unwrap_or_default()));
    }
    Ok(Some(answer))
}

impl Callback {
    /// Sans `redirectUri` : port libre. Avec : cette adresse, qui doit être locale.
    fn bind(redirect: Option<&str>) -> Result<Self, CoreError> {
        let failed = |error: std::io::Error| {
            CoreError::new("oauth-redirect-port").arg("message", error.to_string())
        };
        let (address, uri) = match redirect {
            None => (SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), None),
            Some(text) => {
                let not_local =
                    || CoreError::new("oauth-redirect-local").arg("uri", text.to_owned());
                let url = url::Url::parse(text).map_err(|_| not_local())?;
                let port = url.port_or_known_default().unwrap_or(80);
                let address = match (url.scheme(), url.host()) {
                    ("http", Some(url::Host::Domain("localhost"))) => {
                        SocketAddr::from((Ipv4Addr::LOCALHOST, port))
                    }
                    ("http", Some(url::Host::Ipv4(ip))) if ip.is_loopback() => {
                        SocketAddr::from((ip, port))
                    }
                    ("http", Some(url::Host::Ipv6(ip))) if ip == Ipv6Addr::LOCALHOST => {
                        SocketAddr::from((ip, port))
                    }
                    _ => return Err(not_local()),
                };
                (address, Some((text.to_owned(), url.path().to_owned())))
            }
        };
        let listener = TcpListener::bind(address).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let (uri, path) = uri.unwrap_or_else(|| {
            (
                format!("http://127.0.0.1:{port}/callback"),
                "/callback".into(),
            )
        });
        Ok(Self {
            listener,
            uri,
            path,
        })
    }

    /// Attend le retour portant `state` ; tout autre appel est ignoré.
    fn wait(&self, state: &str, interaction: &Interaction<'_>) -> Result<Answer, CoreError> {
        let deadline = Instant::now() + LOGIN_TIMEOUT;
        loop {
            interaction.check(deadline)?;
            let mut stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                Err(_) => continue,
            };
            let Some((target, body)) = read_request(&mut stream) else {
                continue;
            };
            let (path, query) = target.split_once('?').unwrap_or((&target, ""));
            if path != self.path {
                respond(&mut stream, 404, "");
                continue;
            }
            let form = if query.is_empty() { &body } else { query };
            let answer = parameters(form);
            if answer.is_empty() {
                // Flux implicite : le fragment n'est visible que de la page.
                respond(&mut stream, 200, &relay_page());
                continue;
            }
            return match accept(answer, state) {
                Ok(None) => {
                    respond(&mut stream, 400, &page(&interaction.page.failed));
                    continue;
                }
                Ok(Some(answer)) => {
                    respond(&mut stream, 200, &page(&interaction.page.done));
                    Ok(answer)
                }
                Err(refused) => {
                    respond(&mut stream, 200, &page(&interaction.page.failed));
                    Err(refused)
                }
            };
        }
    }
}

/// Cible et corps d'une requête HTTP ; `None` si elle est vide ou illisible
/// (les navigateurs ouvrent des connexions d'avance).
fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    stream.set_nonblocking(false).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(1500)))
        .ok()?;
    let mut data = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let text = String::from_utf8_lossy(&data);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if body.len() >= length {
                let target = head.lines().next()?.split_whitespace().nth(1)?;
                return Some((target.to_owned(), body.to_owned()));
            }
        }
        if data.len() > CALLBACK_LIMIT {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(read) => data.extend_from_slice(&chunk[..read]),
        }
    }
}

fn respond(stream: &mut TcpStream, status: u16, html: &str) {
    let reason = if status == 200 { "OK" } else { "Error" };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Connection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.flush();
}

fn page(message: &str) -> String {
    let message = message
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<!doctype html><meta charset=utf-8><title>u-fetch</title>\
         <body style=\"font:16px system-ui;margin:4rem;text-align:center\"><p id=m>{message}</p>"
    )
}

/// Page qui renvoie le fragment (`#access_token=…`) au serveur local, puis
/// l'efface de l'adresse affichée.
fn relay_page() -> String {
    format!(
        "{}<script>const f=location.hash.slice(1);history.replaceState(null,'',location.pathname);\
         if(f)fetch(location.pathname,{{method:'POST',body:f}})\
         .then(r=>r.text()).then(t=>document.body.innerHTML=\
         new DOMParser().parseFromString(t,'text/html').body.innerHTML);</script>",
        page("…")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_opened() {
        assert!(web_url("authUrl", "https://login.example/authorize").is_ok());
        for text in [
            "file:///C:/Windows/System32/calc.exe",
            "ms-settings:privacy",
        ] {
            assert_eq!(
                web_url("authUrl", text).unwrap_err().code,
                "oauth-url-scheme"
            );
        }
    }

    #[test]
    fn the_callback_only_listens_locally() {
        let free = Callback::bind(None).unwrap();
        assert!(free.listener.local_addr().unwrap().ip().is_loopback());
        assert!(free.uri.starts_with("http://127.0.0.1:"));
        for text in [
            "https://app.example/cb",
            "http://192.0.2.1:8000/cb",
            "http://0.0.0.0:80/",
        ] {
            assert_eq!(
                Callback::bind(Some(text)).err().map(|error| error.code),
                Some("oauth-redirect-local".to_owned())
            );
        }
    }
}
