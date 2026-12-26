//! Requête effective : fusion défauts → collection → dossiers → requête, puis
//! conversion en [`ResolvedRequest`] pour le moteur HTTP.
//!
//! Ordre d'un envoi : fusion (ici), scripts pre-request (plan 26), templates
//! (plan 14), auth (plan 16), transfert.

use std::path::{Component, Path};

use serde::Serialize;
use uf_exec::{ClientCert, FormPart, Header, PartValue, RequestBody, ResolvedRequest};
use uf_model::CoreError;
use uf_model::collection::{
    Auth, AuthConfig, Body, BodyType, FieldType, FormField, GraphqlTransport, KeyValue, SoapVersion,
};
pub use uf_model::expect::Expect;
use uf_model::node::{Map, Node};
use uf_model::protocol::McpTransport;
use uf_model::record::{FromNode, ToNode};
use uf_model::settings::{CaCertificate, ClientCertificate, ProxyConfig, RequestDefaults};
use uf_store::collection::read_file;
use uf_store::file::{Item, Kind};
use uf_store::index::ROOT_DIR;
use uf_store::storage::Storage;

use crate::grpc;
use crate::settings::{self, Layer, SettingsStore};

/// Requête après fusion des dossiers et des réglages, avant variables et auth.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveRequest {
    pub method: String,
    /// URL avec les paramètres de chemin (`:id`) remplacés.
    pub url: String,
    /// Headers actifs ; un nom repris par une couche plus proche remplace l'ancien.
    pub headers: Vec<KeyValue>,
    pub body: Option<Body>,
    /// Paramètres de requête déclarés dans le fichier (`params`).
    pub params: Vec<KeyValue>,
    /// Paramètres de chemin déclarés (`pathParams`).
    pub path_params: Vec<KeyValue>,
    /// Auth la plus proche qui n'est pas `inherit`.
    pub auth: Option<Auth>,
    /// Fichier d'où vient cette auth (requête ou dossier).
    pub auth_source: Option<AuthProvenance>,
    pub settings: RequestDefaults,
    /// CA, certificats client et proxy hérités des couches (plan 29).
    pub ca_certificates: Vec<CaCertificate>,
    pub client_certificates: Vec<ClientCertificate>,
    pub proxy: Option<ProxyConfig>,
    /// Présent pour une requête GraphQL hors session (plan 45).
    pub graphql: Option<GraphqlWire>,
    /// Présent pour une requête SOAP (plan 46).
    pub soap: Option<crate::soap::SoapWire>,
    /// Présent pour une requête LLM (plan 50).
    pub llm: Option<crate::llm::LlmWire>,
    /// `timeoutMs` est celui de l'application, que personne n'a choisi (plan 82).
    pub idle_timeout: bool,
}

/// Forme d'envoi d'une requête GraphQL, appliquée une fois les variables rendues.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GraphqlWire {
    /// N'envoyer que l'empreinte de la requête.
    pub persisted: bool,
}

/// CA, certificats client et proxy d'une requête, valables aussi pour les envois
/// qu'elle entraîne (`pm.sendRequest`).
#[derive(Debug, Clone, Default)]
pub struct Network {
    pub ca_certificates: Vec<CaCertificate>,
    pub client_certificates: Vec<ClientCertificate>,
    pub proxy: Option<ProxyConfig>,
}

impl Network {
    /// Lit les mots de passe désignés par un nom de variable secrète. Un secret
    /// sans valeur n'est une erreur que s'il sert (voir [`Network::apply`]).
    pub fn read_secrets(&mut self, loaded: &crate::variables::LoadedVariables) {
        let read = |name: &Option<String>, value: &mut Option<String>| {
            if let (Some(name), None) = (name, &value) {
                *value = loaded
                    .resolver
                    .resolve(name)
                    .and_then(|_| render_text(loaded, &format!("{{{{{name}}}}}")).ok());
            }
        };
        for cert in &mut self.client_certificates {
            read(&cert.passphrase_secret, &mut cert.passphrase);
        }
        if let Some(auth) = self.proxy.as_mut().and_then(|proxy| proxy.auth.as_mut()) {
            let name = Some(auth.password_secret.clone()).filter(|name| !name.is_empty());
            read(&name, &mut auth.password);
        }
    }

    /// Choisit, pour l'hôte de `resolved`, ses autorités, son certificat et son proxy.
    pub fn apply(&self, resolved: &mut ResolvedRequest, root: &Path) -> Result<(), CoreError> {
        let host = url::Url::parse(&resolved.url)
            .ok()
            .and_then(|parsed| parsed.host_str().map(str::to_owned))
            .unwrap_or_default();
        let matches = |hosts: &[String]| {
            hosts.is_empty() || hosts.iter().any(|pattern| host_matches(pattern, &host))
        };
        // `join` garde un chemin absolu tel quel.
        let path = |value: &String| root.join(value);
        let missing =
            |name: &str| CoreError::new("network-secret-missing").arg("name", name.to_owned());
        resolved.ca_files = self
            .ca_certificates
            .iter()
            .filter(|ca| matches(&ca.hosts))
            .map(|ca| path(&ca.path))
            .collect();
        if resolved.url.starts_with("https:")
            && let Some(cert) = self
                .client_certificates
                .iter()
                .find(|cert| matches(&cert.hosts))
        {
            if let (Some(name), None) = (&cert.passphrase_secret, &cert.passphrase) {
                return Err(missing(name));
            }
            resolved.client_cert = Some(ClientCert {
                cert: cert.cert.as_ref().map(path),
                key: cert.key.as_ref().map(path),
                pfx: cert.pfx.as_ref().map(path),
                passphrase: cert.passphrase.clone(),
            });
        }
        // Le proxy écrit dans la requête (URL ou `none`) l'emporte.
        let own = resolved.settings.proxy.as_deref().unwrap_or("system");
        if own == "system"
            && let Some(proxy) = &self.proxy
        {
            if proxy.mode == "custom"
                && let Some(auth) = &proxy.auth
                && auth.password.is_none()
                && !auth.password_secret.is_empty()
            {
                return Err(missing(&auth.password_secret));
            }
            resolved.proxy = Some(proxy.clone());
        }
        Ok(())
    }
}

impl EffectiveRequest {
    pub fn network(&self) -> Network {
        Network {
            ca_certificates: self.ca_certificates.clone(),
            client_certificates: self.client_certificates.clone(),
            proxy: self.proxy.clone(),
        }
    }
}

/// Provenance de l'authentification effective.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AuthProvenance {
    pub item_id: String,
    pub path: String,
}

/// Auth effective (héritage résolu) et provenance, pour l'onglet Auth de l'UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EffectiveAuth {
    pub config: settings::JsonValue,
    pub kind: String,
    pub source: Option<AuthProvenance>,
}

/// Calcule l'auth effective d'un brouillon d'après les règles d'héritage.
pub fn effective_auth(
    storage: &dyn Storage,
    root: &Path,
    path: &str,
    item: &Item,
    settings_store: &SettingsStore,
) -> Result<EffectiveAuth, CoreError> {
    let effective = effective(storage, root, path, item, settings_store)?;
    let config = effective.auth.clone().unwrap_or(AuthConfig::None);
    Ok(EffectiveAuth {
        config: settings::JsonValue(settings::to_json(&config.to_node())),
        kind: config.kind_code().to_owned(),
        source: effective.auth_source,
    })
}

/// Header ajouté à l'envoi sans figurer dans la requête (grisé dans l'éditeur).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImplicitHeader {
    pub name: String,
    /// `None` : calculé au moment de l'envoi (boundary, taille d'un fichier).
    pub value: Option<String>,
}

/// Contenu d'un fichier de requête d'après un brouillon JSON de l'UI.
pub fn item_from_json(path: &str, value: &serde_json::Value) -> Result<Item, CoreError> {
    let kind = Kind::of(path)
        .filter(|kind| kind.is_request())
        .ok_or_else(|| CoreError::new("item-unknown").arg("path", path))?;
    Item::from_node(kind, settings::from_json(value))
}

/// `item` changé par `patch` : objets fusionnés, `null` retire, le reste remplace.
pub fn patched(path: &str, item: &Item, patch: &serde_json::Value) -> Result<Item, CoreError> {
    let kind = Kind::of(path)
        .filter(|kind| kind.is_request())
        .ok_or_else(|| CoreError::new("item-unknown").arg("path", path))?;
    let mut node = item.to_node();
    if let uf_model::node::Node::Map(map) = crate::automation::patch_node(patch) {
        uf_model::automation::Patch(map).apply(&mut node);
    }
    Item::from_node(kind, node)
}

/// Brouillon JSON d'un fichier de requête.
pub fn item_to_json(item: &Item) -> serde_json::Value {
    settings::to_json(&item.to_node())
}

/// Attentes `expect:` portées par une requête (HTTP, GraphQL ou SOAP).
pub fn expectation(item: &Item) -> Option<&Expect> {
    match item {
        Item::Request(request) => request.expect.as_ref(),
        Item::Graphql(request) => request.expect.as_ref(),
        Item::Soap(request) => request.expect.as_ref(),
        _ => None,
    }
}

/// Dossiers `_folder.yaml` de la racine jusqu'au dossier de `path`, avec leur chemin.
pub fn folder_chain(
    storage: &dyn Storage,
    path: &str,
) -> Result<Vec<(String, uf_model::collection::Folder)>, CoreError> {
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let mut out = Vec::new();
    let mut current = String::new();
    for segment in dir.split('/').filter(|s| !s.is_empty()) {
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(segment);
        if !current.starts_with(ROOT_DIR) {
            continue;
        }
        let file = format!("{current}/_folder.yaml");
        if storage.exists(&file)
            && let Item::Folder(folder) = read_file(storage, &file)?.item
        {
            out.push((file, folder));
        }
    }
    Ok(out)
}

/// Ajoute les headers actifs de `layer` ; un nom déjà présent est remplacé.
fn merge_headers(into: &mut Vec<KeyValue>, layer: &[KeyValue]) {
    for header in layer.iter().filter(|h| h.enabled) {
        into.retain(|h| !h.name.eq_ignore_ascii_case(&header.name));
        into.push(header.clone());
    }
}

fn has_header(headers: &[KeyValue], name: &str) -> bool {
    headers.iter().any(|h| h.name.eq_ignore_ascii_case(name))
}

fn header(name: &str, value: impl Into<String>) -> KeyValue {
    KeyValue {
        name: name.to_owned(),
        value: Some(value.into()),
        enabled: true,
        description: None,
        extra: Map::new(),
    }
}

/// Remplace les segments `:nom` du chemin par la valeur du paramètre actif.
pub fn apply_path_params(url: &str, params: &[KeyValue]) -> String {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let (path, rest) = url.split_at(end);
    let start = path.find("://").map_or(0, |i| {
        path[i + 3..].find('/').map_or(path.len(), |j| i + 3 + j)
    });
    let (origin, path) = path.split_at(start);
    let replaced: Vec<String> = path
        .split('/')
        .map(|segment| {
            let value = segment.strip_prefix(':').and_then(|name| {
                params
                    .iter()
                    .find(|p| p.enabled && p.name == name)
                    .and_then(|p| p.value.clone())
                    .filter(|v| !v.is_empty())
            });
            value.unwrap_or_else(|| segment.to_owned())
        })
        .collect();
    format!("{origin}{}{rest}", replaced.join("/"))
}

/// Requête effective du fichier `path`, d'après son contenu `item` (le fichier
/// ou un brouillon). `settings` fournit les couches installation → CLI.
pub fn effective(
    storage: &dyn Storage,
    root: &Path,
    path: &str,
    item: &Item,
    settings: &SettingsStore,
) -> Result<EffectiveRequest, CoreError> {
    let chain = folder_chain(storage, path)?;
    let folders: Vec<uf_model::collection::Folder> =
        chain.iter().map(|(_, folder)| folder.clone()).collect();
    let wrap = |defaults: &RequestDefaults| {
        let mut map = Map::new();
        map.push("requestDefaults", defaults.to_node());
        Node::Map(map)
    };
    let mut layers: Vec<(Layer, Node)> = folders
        .iter()
        .filter_map(|f| f.settings.as_ref().map(|s| (Layer::Folder, wrap(s))))
        .collect();
    let own = match item {
        Item::Request(r) => r.settings.clone(),
        Item::Soap(r) => r.settings.clone(),
        Item::Graphql(r) => r.settings.clone(),
        Item::Sse(r) => r.settings.clone(),
        Item::Llm(r) => r.settings.clone(),
        Item::Mcp(r) => r.settings.clone(),
        Item::Ws(r) => r.settings.as_ref().map(realtime_defaults).transpose()?,
        Item::Sio(r) => r.settings.as_ref().map(realtime_defaults).transpose()?,
        Item::Grpc(r) => r.settings.as_ref().map(grpc_defaults).transpose()?,
        Item::Mqtt(r) => r.settings.as_ref().map(realtime_defaults).transpose()?,
        _ => return Err(CoreError::new("item-unknown").arg("path", path)),
    };
    layers.extend(own.as_ref().map(|s| (Layer::Request, wrap(s))));
    let resolved = settings.resolve_for(root, layers);
    let mut defaults = resolved
        .settings
        .request_defaults
        .clone()
        .ok_or_else(|| CoreError::new("settings-invalid"))?;
    let own_timeout = resolved.origin.get("requestDefaults.timeoutMs") != Some(&Layer::Builtin);
    if matches!(item, Item::Llm(_)) && !own_timeout {
        defaults.timeout_ms = Some(crate::llm::TIMEOUT_MS);
    }
    let ca_certificates = resolved.settings.ca_certificates.clone();
    let client_certificates = resolved.settings.client_certificates.clone();
    let proxy = resolved.settings.proxy.clone();

    let mut headers = Vec::new();
    merge_headers(&mut headers, &defaults.default_headers);
    for folder in &folders {
        merge_headers(&mut headers, &folder.headers);
    }
    let inherited = || {
        chain.iter().rev().find_map(|(folder_path, folder)| {
            folder
                .auth
                .as_ref()
                .filter(|auth| !auth.is_inherit())
                .map(|auth| {
                    (
                        auth.clone(),
                        AuthProvenance {
                            item_id: folder.id.clone(),
                            path: folder_path.clone(),
                        },
                    )
                })
        })
    };

    // Auth propre à l'élément, sinon héritée du dossier le plus proche.
    let own_auth = |auth: &Option<Auth>, id: &str| match auth {
        Some(auth) if !auth.is_inherit() => (
            Some(auth.clone()),
            Some(AuthProvenance {
                item_id: id.to_owned(),
                path: path.to_owned(),
            }),
        ),
        _ => match inherited() {
            Some((auth, source)) => (Some(auth), Some(source)),
            None => (None, None),
        },
    };

    Ok(match item {
        Item::Request(r) => {
            merge_headers(&mut headers, &r.headers);
            let (auth, auth_source) = own_auth(&r.auth, &r.id);
            EffectiveRequest {
                method: r.method.trim().to_owned(),
                url: apply_path_params(r.url.trim(), &r.path_params),
                headers,
                body: r.body.clone().filter(|b| b.kind != BodyType::None),
                params: r.params.clone(),
                path_params: r.path_params.clone(),
                auth,
                auth_source,
                settings: defaults,
                ca_certificates: ca_certificates.clone(),
                client_certificates: client_certificates.clone(),
                proxy: proxy.clone(),
                graphql: None,
                soap: None,
                llm: None,
                idle_timeout: !own_timeout,
            }
        }
        Item::Soap(r) => {
            merge_headers(&mut headers, &r.headers);
            let (auth, auth_source) = own_auth(&r.auth, &r.id);
            let action = r.action.clone().unwrap_or_default();
            if !has_header(&headers, "content-type") {
                headers.push(header(
                    "Content-Type",
                    match r.soap_version {
                        SoapVersion::V11 => "text/xml; charset=utf-8".to_owned(),
                        SoapVersion::V12 => {
                            format!("application/soap+xml; charset=utf-8; action=\"{action}\"")
                        }
                    },
                ));
            }
            if r.soap_version == SoapVersion::V11 && !has_header(&headers, "soapaction") {
                headers.push(header("SOAPAction", format!("\"{action}\"")));
            }
            EffectiveRequest {
                method: "POST".to_owned(),
                url: r.url.trim().to_owned(),
                headers,
                body: Some(Body {
                    kind: BodyType::Xml,
                    content: Some(r.envelope.clone()),
                    src: None,
                    fields: Vec::new(),
                    extra: Map::new(),
                }),
                params: Vec::new(),
                path_params: Vec::new(),
                auth,
                auth_source,
                settings: defaults,
                ca_certificates: ca_certificates.clone(),
                client_certificates: client_certificates.clone(),
                proxy: proxy.clone(),
                graphql: None,
                soap: Some(crate::soap::SoapWire::of(r)),
                llm: None,
                idle_timeout: !own_timeout,
            }
        }
        Item::Llm(r) => {
            merge_headers(&mut headers, &r.headers);
            let outline = crate::llm::outline(r);
            for (name, value) in outline.headers {
                if !has_header(&headers, name) {
                    headers.push(header(name, value));
                }
            }
            let (auth, auth_source) = own_auth(&r.auth, &r.id);
            EffectiveRequest {
                method: "POST".to_owned(),
                url: outline.url,
                headers,
                body: Some(Body {
                    kind: BodyType::Json,
                    content: Some(outline.body),
                    src: None,
                    fields: Vec::new(),
                    extra: Map::new(),
                }),
                params: Vec::new(),
                path_params: Vec::new(),
                auth: auth.map(|auth| crate::llm::auth(r.provider, auth)),
                auth_source,
                settings: defaults,
                ca_certificates,
                client_certificates,
                proxy,
                graphql: None,
                soap: None,
                llm: Some(outline.wire),
                idle_timeout: !own_timeout,
            }
        }
        Item::Graphql(r) => {
            merge_headers(&mut headers, &r.headers);
            let (auth, auth_source) = own_auth(&r.auth, &r.id);
            let entry = |name: &str, value: String| KeyValue {
                name: name.to_owned(),
                value: Some(value),
                enabled: true,
                description: None,
                extra: Map::new(),
            };
            let payload = || Body {
                kind: BodyType::Json,
                content: Some(graphql_payload(r)),
                src: None,
                fields: Vec::new(),
                extra: Map::new(),
            };
            let (method, body, params, accept) = match r.transport {
                GraphqlTransport::Post => (
                    "POST",
                    Some(payload()),
                    Vec::new(),
                    Some("application/graphql-response+json, application/json"),
                ),
                GraphqlTransport::Sse => (
                    "POST",
                    Some(payload()),
                    Vec::new(),
                    Some("text/event-stream"),
                ),
                GraphqlTransport::Multipart => (
                    "POST",
                    Some(graphql_upload(r)),
                    Vec::new(),
                    Some("application/graphql-response+json, application/json"),
                ),
                // Les opérations passent par la connexion, une fois ouverte.
                GraphqlTransport::Ws => ("GET", None, Vec::new(), None),
                GraphqlTransport::Get => {
                    let mut params = vec![entry("query", r.graphql.query.clone())];
                    if let Some(variables) = filled(r.graphql.variables.as_deref()) {
                        params.push(entry("variables", variables.to_owned()));
                    }
                    if let Some(name) = filled(r.operation_name.as_deref()) {
                        params.push(entry("operationName", name.to_owned()));
                    }
                    (
                        "GET",
                        None,
                        params,
                        Some("application/graphql-response+json, application/json"),
                    )
                }
            };
            if body.as_ref().is_some_and(|b| b.kind == BodyType::Json)
                && !has_header(&headers, "content-type")
            {
                headers.push(header("Content-Type", "application/json".to_owned()));
            }
            if let Some(accept) = accept.filter(|_| !has_header(&headers, "accept")) {
                // `@defer` et `@stream` : la réponse arrive en plusieurs parties.
                let deferred =
                    r.graphql.query.contains("@defer") || r.graphql.query.contains("@stream");
                headers.push(header(
                    "Accept",
                    if deferred && r.transport != GraphqlTransport::Sse {
                        format!("multipart/mixed; deferSpec=20220824, {accept}")
                    } else {
                        accept.to_owned()
                    },
                ));
            }
            EffectiveRequest {
                method: method.to_owned(),
                url: r.url.trim().to_owned(),
                headers,
                body,
                params,
                path_params: Vec::new(),
                auth,
                auth_source,
                settings: defaults,
                ca_certificates,
                client_certificates,
                proxy,
                graphql: (!matches!(r.transport, GraphqlTransport::Ws | GraphqlTransport::Sse))
                    .then_some(GraphqlWire {
                        persisted: r.graphql.persisted_query
                            && r.transport != GraphqlTransport::Multipart,
                    }),
                soap: None,
                llm: None,
                idle_timeout: !own_timeout,
            }
        }
        Item::Ws(_) | Item::Sse(_) | Item::Sio(_) => {
            let (own, auth, id) = match item {
                Item::Ws(r) => (&r.headers, &r.auth, &r.id),
                Item::Sio(r) => (&r.headers, &r.auth, &r.id),
                Item::Sse(r) => (&r.headers, &r.auth, &r.id),
                _ => unreachable!("vérifié plus haut"),
            };
            merge_headers(&mut headers, own);
            let (auth, auth_source) = own_auth(auth, id);
            let (method, url, params, path_params, body) = match item {
                Item::Sse(r) => (
                    r.method.trim(),
                    r.url.trim(),
                    r.params.clone(),
                    r.path_params.clone(),
                    r.body.clone().filter(|b| b.kind != BodyType::None),
                ),
                Item::Ws(r) => ("GET", r.url.trim(), r.params.clone(), Vec::new(), None),
                Item::Sio(r) => ("GET", r.url.trim(), r.params.clone(), Vec::new(), None),
                _ => unreachable!("vérifié plus haut"),
            };
            if matches!(item, Item::Sse(_)) && !has_header(&headers, "accept") {
                headers.push(header("Accept", "text/event-stream".to_owned()));
            }
            EffectiveRequest {
                method: method.to_owned(),
                url: apply_path_params(url, &path_params),
                headers,
                body,
                params,
                path_params,
                auth,
                auth_source,
                settings: defaults,
                ca_certificates,
                client_certificates,
                proxy,
                graphql: None,
                soap: None,
                llm: None,
                idle_timeout: !own_timeout,
            }
        }
        Item::Grpc(r) => {
            merge_headers(&mut headers, &r.metadata);
            let (auth, auth_source) = own_auth(&r.auth, &r.id);
            EffectiveRequest {
                method: "POST".to_owned(),
                url: grpc::address(r),
                headers,
                body: None,
                params: Vec::new(),
                path_params: Vec::new(),
                auth,
                auth_source,
                settings: defaults,
                ca_certificates,
                client_certificates,
                proxy,
                graphql: None,
                soap: None,
                llm: None,
                idle_timeout: !own_timeout,
            }
        }
        Item::Mqtt(r) => EffectiveRequest {
            method: "GET".to_owned(),
            url: r.broker.trim().to_owned(),
            headers,
            body: None,
            params: Vec::new(),
            path_params: Vec::new(),
            // Le nom et le mot de passe sont dans le fichier, pas dans un en-tête.
            auth: None,
            auth_source: None,
            settings: defaults,
            ca_certificates,
            client_certificates,
            proxy,
            graphql: None,
            soap: None,
            llm: None,
            idle_timeout: !own_timeout,
        },
        Item::Mcp(r) => {
            merge_headers(&mut headers, &r.headers);
            // En stdio, ni adresse ni auth : le processus reçoit son environnement.
            let http = r.transport == McpTransport::Http;
            let (auth, auth_source) = if http {
                own_auth(&r.auth, &r.id)
            } else {
                (None, None)
            };
            EffectiveRequest {
                method: "POST".to_owned(),
                url: if http {
                    r.url.as_deref().unwrap_or_default().trim().to_owned()
                } else {
                    "http://localhost/".to_owned()
                },
                headers,
                body: None,
                params: Vec::new(),
                path_params: Vec::new(),
                auth,
                auth_source,
                settings: defaults,
                ca_certificates,
                client_certificates,
                proxy,
                graphql: None,
                soap: None,
                llm: None,
                idle_timeout: !own_timeout,
            }
        }
        _ => unreachable!("vérifié plus haut"),
    })
}

fn filled(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// Opérations du fichier : la principale, puis celles du lot. Les variables sont
/// insérées telles quelles : leurs `{{…}}` sont rendues ensuite, le JSON n'est
/// valide qu'après rendu (vérifié par `graphql_validate`).
pub(crate) fn graphql_operations(r: &uf_model::collection::GraphqlRequest) -> Vec<String> {
    let operation = |query: &str, variables: Option<&str>, name: Option<&str>| {
        let mut content = format!(
            "{{\"query\":{},\"variables\":{}",
            serde_json::Value::String(query.to_owned()),
            filled(variables).unwrap_or("{}")
        );
        if let Some(name) = filled(name) {
            content.push_str(&format!(
                ",\"operationName\":{}",
                serde_json::Value::String(name.to_owned())
            ));
        }
        content.push('}');
        content
    };
    let body = &r.graphql;
    std::iter::once(operation(
        &body.query,
        body.variables.as_deref(),
        r.operation_name.as_deref(),
    ))
    .chain(body.batch.iter().map(|extra| {
        operation(
            filled(extra.query.as_deref()).unwrap_or(&body.query),
            extra.variables.as_deref(),
            extra.operation_name.as_deref(),
        )
    }))
    .collect()
}

fn graphql_payload(r: &uf_model::collection::GraphqlRequest) -> String {
    let operations = graphql_operations(r);
    if r.graphql.batch.is_empty() {
        operations.concat()
    } else {
        format!("[{}]", operations.join(","))
    }
}

/// Body de la « GraphQL multipart request » : `operations`, `map`, fichiers.
fn graphql_upload(r: &uf_model::collection::GraphqlRequest) -> Body {
    let prefix = if r.graphql.batch.is_empty() {
        "variables."
    } else {
        "0.variables."
    };
    let map: serde_json::Map<String, serde_json::Value> = r
        .graphql
        .files
        .iter()
        .enumerate()
        .map(|(at, file)| {
            let path = file.variable.trim().trim_start_matches("variables.");
            (
                at.to_string(),
                serde_json::json!([format!("{prefix}{path}")]),
            )
        })
        .collect();
    let field = |name: String| FormField {
        name,
        value: None,
        kind: None,
        src: None,
        content_type: None,
        enabled: true,
        extra: Map::new(),
    };
    let mut fields = vec![
        FormField {
            value: Some(graphql_payload(r)),
            ..field("operations".to_owned())
        },
        FormField {
            value: Some(serde_json::Value::Object(map).to_string()),
            ..field("map".to_owned())
        },
    ];
    fields.extend(
        r.graphql
            .files
            .iter()
            .enumerate()
            .map(|(at, file)| FormField {
                kind: Some(FieldType::File),
                src: Some(file.src.clone()),
                content_type: file.content_type.clone(),
                ..field(at.to_string())
            }),
    );
    Body {
        kind: BodyType::Form,
        content: None,
        src: None,
        fields,
        extra: Map::new(),
    }
}

/// Met `null` au bout du chemin, en créant ce qui manque : une liste de `limit`
/// fichiers au plus peut être laissée vide dans l'éditeur.
fn blank(at: &mut serde_json::Value, steps: &[&str], limit: usize) {
    use serde_json::Value;
    let Some((step, rest)) = steps.split_first() else {
        *at = Value::Null;
        return;
    };
    let index = step.parse::<usize>().ok().filter(|index| *index < limit);
    if at.is_null() {
        *at = match index {
            Some(_) => Value::Array(Vec::new()),
            None => Value::Object(serde_json::Map::new()),
        };
    }
    match (at, index) {
        (Value::Array(items), Some(index)) => {
            if index >= items.len() {
                items.resize(index + 1, Value::Null);
            }
            blank(&mut items[index], rest, limit);
        }
        (Value::Object(object), _) => {
            blank(object.entry(*step).or_insert(Value::Null), rest, limit);
        }
        _ => {}
    }
}

/// La spécification veut `null` à la place de chaque fichier dans les variables.
fn blank_uploads(body: &mut Body) {
    use serde_json::Value;
    let read = |name: &str| {
        let field = body.fields.iter().find(|f| f.name == name)?;
        serde_json::from_str::<Value>(field.value.as_deref()?).ok()
    };
    let (Some(mut operations), Some(Value::Object(map))) = (read("operations"), read("map")) else {
        return;
    };
    for path in map.values().filter_map(|paths| paths[0].as_str()) {
        let steps: Vec<&str> = path.split('.').collect();
        blank(&mut operations, &steps, map.len());
    }
    if let Some(field) = body.fields.iter_mut().find(|f| f.name == "operations") {
        field.value = Some(operations.to_string());
    }
}

/// Requête persistée automatique : ajoute l'empreinte, et retire le texte sauf
/// si `text` (renvoi à un serveur qui ne la connaît pas).
fn persist(request: &mut EffectiveRequest, text: bool) -> Result<(), CoreError> {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    let extension = |query: &str| {
        let hash: String = Sha256::digest(query.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        json!({ "persistedQuery": { "version": 1, "sha256Hash": hash } })
    };
    if let Some(content) = request.body.as_mut().and_then(|body| body.content.as_mut()) {
        let mut payload: Value = serde_json::from_str(content)
            .map_err(|e| CoreError::new("graphql-invalid").arg("message", e.to_string()))?;
        let operations = match &mut payload {
            Value::Array(items) => items.iter_mut().collect(),
            single => vec![single],
        };
        for operation in operations {
            operation["extensions"] = extension(operation["query"].as_str().unwrap_or_default());
            if let Some(operation) = operation.as_object_mut().filter(|_| !text) {
                operation.remove("query");
            }
        }
        *content = payload.to_string();
        return Ok(());
    }
    let mut url = url::Url::parse(&request.url)
        .map_err(|_| CoreError::new("url-invalid").arg("url", request.url.as_str()))?;
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();
    let query = pairs
        .iter()
        .rev()
        .find(|(name, _)| name == "query")
        .map(|(_, value)| extension(value).to_string())
        .unwrap_or_default();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(pairs.iter().filter(|(name, _)| text || name != "query"))
        .append_pair("extensions", &query);
    request.url = url.into();
    Ok(())
}

/// Réglages réseau d'une connexion temps réel, dans la forme commune.
fn realtime_defaults(
    settings: &uf_model::protocol::RealtimeSettings,
) -> Result<RequestDefaults, CoreError> {
    let mut map = Map::new();
    if let Some(ms) = settings.connect_timeout_ms {
        map.push("connectTimeoutMs", ms.to_node());
    }
    if let Some(verify) = settings.verify_tls {
        map.push("verifyTls", verify.to_node());
    }
    if let Some(proxy) = &settings.proxy {
        map.push("proxy", proxy.to_node());
    }
    RequestDefaults::from_node(Node::Map(map), "settings")
}

/// Réglages réseau d'un appel gRPC, dans la forme commune.
fn grpc_defaults(
    settings: &uf_model::protocol::GrpcSettings,
) -> Result<RequestDefaults, CoreError> {
    let mut map = Map::new();
    if let Some(ms) = settings.connect_timeout_ms {
        map.push("connectTimeoutMs", ms.to_node());
    }
    if let Some(verify) = settings.verify_tls {
        map.push("verifyTls", verify.to_node());
    }
    RequestDefaults::from_node(Node::Map(map), "settings")
}

/// `ws://` et `mqtt://` s'ouvrent comme `http://`, `wss://` et `mqtts://` comme
/// `https://` ; MQTT garde son port par défaut.
fn http_scheme(url: String) -> String {
    if let Some(url) = grpc::http_url(&url) {
        return url;
    }
    for (scheme, http, port) in [
        ("ws://", "http://", None),
        ("wss://", "https://", None),
        ("mqtt://", "http://", Some(1883)),
        ("mqtts://", "https://", Some(8883)),
    ] {
        if url
            .get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        {
            let rest = &url[scheme.len()..];
            let (authority, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
            // `[::1]` : le dernier `:` appartient à l'adresse.
            let host = authority.rsplit(['@', ']']).next().unwrap_or(authority);
            return match port.filter(|_| !host.contains(':')) {
                Some(port) => format!("{http}{authority}:{port}{path}"),
                None => format!("{http}{rest}"),
            };
        }
    }
    url
}

/// Content-Type d'un body selon son type ; `None` pour form-data (boundary de libcurl).
fn content_type(kind: BodyType) -> Option<&'static str> {
    Some(match kind {
        BodyType::Json => "application/json",
        BodyType::Xml => "application/xml",
        BodyType::Text => "text/plain",
        BodyType::Html => "text/html",
        BodyType::Javascript => "application/javascript",
        BodyType::Urlencoded => "application/x-www-form-urlencoded",
        BodyType::Binary => "application/octet-stream",
        BodyType::Form | BodyType::None => return None,
    })
}

/// Encode une composante `application/x-www-form-urlencoded`.
fn form_encode(text: &str, out: &mut String) {
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
}

/// Body urlencoded des champs actifs.
fn urlencoded(fields: &[uf_model::collection::FormField]) -> String {
    let mut out = String::new();
    for f in fields.iter().filter(|f| f.enabled) {
        if !out.is_empty() {
            out.push('&');
        }
        form_encode(&f.name, &mut out);
        out.push('=');
        form_encode(f.value.as_deref().unwrap_or_default(), &mut out);
    }
    out
}

/// Encode les caractères qui ne peuvent pas figurer tels quels dans une URL
/// (espaces, non-ASCII…) ; les `%XX` existants sont gardés.
pub fn encode_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for byte in url.bytes() {
        if byte.is_ascii_graphic()
            && !matches!(
                byte,
                b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}'
            )
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    out
}

/// Retire de la requête de l'URL un paramètre, écrit en clair ou encodé.
pub(crate) fn without_query_param(url: &str, name: &str) -> String {
    let (before_hash, hash) = url.split_at(url.find('#').unwrap_or(url.len()));
    let Some((base, query)) = before_hash.split_once('?') else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| {
            let raw = part.split('=').next().unwrap_or("");
            raw != name && String::from_utf8_lossy(&percent_decode(raw)) != name
        })
        .collect();
    if kept.is_empty() {
        return format!("{base}{hash}");
    }
    format!("{base}?{}{hash}", kept.join("&"))
}

/// Ajoute à la requête de l'URL les paramètres actifs qui n'y figurent pas
/// déjà (le nom est comparé décodé), sans toucher au fragment ni à l'ordre.
pub fn apply_query_params(url: &str, params: &[KeyValue]) -> String {
    let (before_hash, hash) = match url.find('#') {
        Some(at) => (&url[..at], &url[at..]),
        None => (url, ""),
    };
    let (base, query) = match before_hash.find('?') {
        Some(at) => (&before_hash[..at], Some(&before_hash[at + 1..])),
        None => (before_hash, None),
    };
    let mut parts: Vec<String> = query
        .unwrap_or("")
        .split('&')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    let mut names: Vec<String> = parts
        .iter()
        .map(|part| part.split('=').next().unwrap_or("").to_owned())
        .collect();
    for param in params.iter().filter(|p| p.enabled && !p.name.is_empty()) {
        let already = names.iter().any(|raw| {
            raw == &param.name || String::from_utf8_lossy(&percent_decode(raw)) == param.name
        });
        if already {
            continue;
        }
        let mut pair = String::new();
        form_encode(&param.name, &mut pair);
        pair.push('=');
        form_encode(param.value.as_deref().unwrap_or_default(), &mut pair);
        names.push(param.name.clone());
        parts.push(pair);
    }
    if parts.is_empty() {
        return format!("{base}{hash}");
    }
    format!("{base}?{}{hash}", parts.join("&"))
}

fn missing_secret_error(missing: &crate::variables::MissingSecret) -> CoreError {
    CoreError::new("secret-missing")
        .arg("name", missing.name.clone())
        .arg(
            "environment",
            missing
                .environment
                .clone()
                .unwrap_or_else(|| "collection".to_owned()),
        )
}

fn check_missing_secrets(
    loaded: &crate::variables::LoadedVariables,
    rendered_text: &str,
    refs: &[uf_vars::VarRef],
) -> Result<(), CoreError> {
    for reference in refs {
        if reference.resolved.is_none()
            && let Some(missing) = loaded
                .missing_secrets
                .iter()
                .find(|missing| missing.name == reference.name)
        {
            return Err(missing_secret_error(missing));
        }
    }
    // Un secret manquant peut être imbriqué dans la valeur d'une autre variable.
    for name in uf_vars::token_names(rendered_text) {
        if let Some(missing) = loaded
            .missing_secrets
            .iter()
            .find(|missing| missing.name == name)
        {
            return Err(missing_secret_error(missing));
        }
    }
    Ok(())
}

pub(crate) fn render_text(
    loaded: &crate::variables::LoadedVariables,
    template: &str,
) -> Result<String, CoreError> {
    let rendered = loaded.resolver.render(template)?;
    check_missing_secrets(loaded, &rendered.text, &rendered.refs)?;
    Ok(rendered.text)
}

fn render_auth_node(
    node: &Node,
    loaded: &crate::variables::LoadedVariables,
) -> Result<Node, CoreError> {
    match node {
        Node::Scalar(scalar) => {
            let mut rendered = scalar.clone();
            rendered.text = render_text(loaded, &scalar.text)?;
            Ok(Node::Scalar(rendered))
        }
        Node::Seq(items) => items
            .iter()
            .map(|item| render_auth_node(item, loaded))
            .collect::<Result<Vec<_>, _>>()
            .map(Node::Seq),
        Node::Map(map) => map
            .0
            .iter()
            .map(|(key, value)| Ok((key.clone(), render_auth_node(value, loaded)?)))
            .collect::<Result<Vec<_>, CoreError>>()
            .map(|entries| Node::Map(Map(entries))),
    }
}

fn render_auth_map(
    map: &Map,
    loaded: &crate::variables::LoadedVariables,
) -> Result<Map, CoreError> {
    let mut rendered = Vec::with_capacity(map.0.len());
    for (key, value) in &map.0 {
        rendered.push((key.clone(), render_auth_node(value, loaded)?));
    }
    Ok(Map(rendered))
}

fn render_auth(
    auth: &AuthConfig,
    loaded: &crate::variables::LoadedVariables,
) -> Result<AuthConfig, CoreError> {
    Ok(match auth {
        AuthConfig::None => AuthConfig::None,
        AuthConfig::Inherit => AuthConfig::Inherit,
        AuthConfig::ApiKey { key, value, place } => AuthConfig::ApiKey {
            key: render_text(loaded, key)?,
            value: render_text(loaded, value)?,
            place: *place,
        },
        AuthConfig::Bearer { token, prefix } => AuthConfig::Bearer {
            token: render_text(loaded, token)?,
            prefix: match prefix {
                Some(prefix) => Some(render_text(loaded, prefix)?),
                None => None,
            },
        },
        AuthConfig::Basic { username, password } => AuthConfig::Basic {
            username: render_text(loaded, username)?,
            password: render_text(loaded, password)?,
        },
        AuthConfig::Digest { username, password } => AuthConfig::Digest {
            username: render_text(loaded, username)?,
            password: render_text(loaded, password)?,
        },
        AuthConfig::Plugin { plugin, config } => AuthConfig::Plugin {
            plugin: plugin.clone(),
            config: render_auth_map(config, loaded)?,
        },
        AuthConfig::Other(map) => AuthConfig::Other(map.clone()),
        AuthConfig::OAuth2(map) => AuthConfig::OAuth2(render_auth_map(map, loaded)?),
        AuthConfig::OAuth1(map) => AuthConfig::OAuth1(render_auth_map(map, loaded)?),
        AuthConfig::AwsV4(map) => AuthConfig::AwsV4(render_auth_map(map, loaded)?),
        AuthConfig::Ntlm(map) => AuthConfig::Ntlm(render_auth_map(map, loaded)?),
        AuthConfig::Negotiate(map) => AuthConfig::Negotiate(render_auth_map(map, loaded)?),
        AuthConfig::Hawk(map) => AuthConfig::Hawk(render_auth_map(map, loaded)?),
        AuthConfig::EdgeGrid(map) => AuthConfig::EdgeGrid(render_auth_map(map, loaded)?),
        AuthConfig::Asap(map) => AuthConfig::Asap(render_auth_map(map, loaded)?),
        AuthConfig::Jwt(map) => AuthConfig::Jwt(render_auth_map(map, loaded)?),
    })
}

/// Étape 4 du cycle : rend les variables dans l'URL, les paramètres, les
/// en-têtes, le corps, l'auth et les réglages textuels de la requête effective.
pub fn render_variables(
    request: &EffectiveRequest,
    loaded: &crate::variables::LoadedVariables,
) -> Result<EffectiveRequest, CoreError> {
    let mut out = request.clone();
    out.url = http_scheme(render_text(loaded, &request.url)?);
    if let Some(llm) = &out.llm {
        out.url = llm.address(&out.url);
    }
    for header in &mut out.headers {
        header.name = render_text(loaded, &header.name)?;
        if let Some(value) = &header.value {
            header.value = Some(render_text(loaded, value)?);
        }
    }
    for param in out.params.iter_mut().chain(out.path_params.iter_mut()) {
        if !param.enabled {
            continue;
        }
        param.name = render_text(loaded, &param.name)?;
        if let Some(value) = &param.value {
            param.value = Some(render_text(loaded, value)?);
        }
    }
    if let Some(body) = &mut out.body {
        if let Some(content) = &body.content {
            body.content = Some(match &mut out.llm {
                Some(llm) => llm.render(content, &|text| render_text(loaded, text))?,
                None => render_text(loaded, content)?,
            });
        }
        if let Some(src) = &body.src {
            body.src = Some(render_text(loaded, src)?);
        }
        for field in &mut body.fields {
            if !field.enabled {
                continue;
            }
            field.name = render_text(loaded, &field.name)?;
            if let Some(value) = &field.value {
                field.value = Some(render_text(loaded, value)?);
            }
            if let Some(src) = &field.src {
                field.src = Some(render_text(loaded, src)?);
            }
            if let Some(content_type) = &field.content_type {
                field.content_type = Some(render_text(loaded, content_type)?);
            }
        }
    }
    for text in [
        &mut out.settings.user_agent,
        &mut out.settings.tls_ciphers,
        &mut out.settings.proxy,
    ]
    .into_iter()
    .flatten()
    {
        *text = render_text(loaded, text)?;
    }
    for entry in &mut out.settings.dns_overrides {
        entry.host = render_text(loaded, &entry.host)?;
        entry.address = render_text(loaded, &entry.address)?;
    }
    if let Some(auth) = &request.auth {
        out.auth = Some(render_auth(auth, loaded)?);
    }
    if let Some(soap) = &mut out.soap {
        soap.render(&|text| render_text(loaded, text))?;
    }
    out.url = apply_query_params(&out.url, &out.params);
    let mut network = out.network();
    network.read_secrets(loaded);
    out.client_certificates = network.client_certificates;
    out.proxy = network.proxy;
    Ok(out)
}

fn host_of(url: &str) -> Option<&str> {
    let rest = &url[url.find("://")? + 3..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    (!host.is_empty()).then_some(host)
}

/// Headers que l'envoi ajoute lui-même, s'ils ne sont pas déjà définis.
pub fn implicit_headers(request: &EffectiveRequest) -> Vec<ImplicitHeader> {
    let mut out = Vec::new();
    let mut add = |name: &str, value: Option<String>| {
        if !has_header(&request.headers, name) {
            out.push(ImplicitHeader {
                name: name.to_owned(),
                value,
            });
        }
    };
    if let Some(host) = host_of(&request.url) {
        add("Host", Some(host.to_owned()));
    }
    if let Some(agent) = request
        .settings
        .user_agent
        .clone()
        .filter(|a| !a.is_empty())
    {
        add("User-Agent", Some(agent));
    }
    add("Accept", Some("*/*".to_owned()));
    if request.settings.decompress.unwrap_or(true) {
        add("Accept-Encoding", Some(ACCEPT_ENCODING.to_owned()));
    }
    if let Some(body) = &request.body {
        match body.kind {
            BodyType::Form => add("Content-Type", None),
            kind => add("Content-Type", content_type(kind).map(str::to_owned)),
        }
        let length = match body.kind {
            BodyType::Urlencoded => Some(urlencoded(&body.fields).len()),
            BodyType::Form | BodyType::Binary => None,
            _ if body.src.is_some() => None,
            _ => Some(body.content.as_deref().unwrap_or_default().len()),
        };
        add("Content-Length", length.map(|n| n.to_string()));
    }
    out
}

/// `Accept-Encoding` envoyé quand la décompression est active (décodé par uf-exec).
pub const ACCEPT_ENCODING: &str = "gzip, deflate, br";

/// Ajoute le `Cookie` du jar à une requête rendue, en fusionnant un `Cookie` déjà présent.
pub fn add_cookie_header(request: &mut EffectiveRequest, cookie: &str) {
    if let Some(existing) = request
        .headers
        .iter_mut()
        .find(|header| header.enabled && header.name.eq_ignore_ascii_case("cookie"))
    {
        let value = existing.value.clone().unwrap_or_default();
        existing.value = Some(if value.is_empty() {
            cookie.to_owned()
        } else {
            format!("{value}; {cookie}")
        });
    } else {
        request.headers.push(KeyValue {
            name: "Cookie".to_owned(),
            value: Some(cookie.to_owned()),
            enabled: true,
            description: None,
            extra: Map::new(),
        });
    }
}

/// Fichier référencé par la collection (`./collection/…`), qui doit y rester :
/// une collection clonée ne fait lire ni un fichier de l'utilisateur, même par un
/// lien symbolique, ni les jetons de `.git` ou l'historique de `.ufetch`.
pub fn collection_file(root: &Path, src: &str) -> Result<std::path::PathBuf, CoreError> {
    let outside = || CoreError::new("http-body-outside").arg("path", src);
    let mut relative = std::path::PathBuf::new();
    for component in Path::new(src).components() {
        match component {
            Component::Normal(name) => relative.push(name),
            Component::CurDir => {}
            Component::ParentDir if relative.pop() => {}
            _ => return Err(outside()),
        }
    }
    let path = root.join(relative);
    match crate::output::location(root, &path)? {
        crate::output::Location::Inside => Ok(path),
        _ => Err(outside()),
    }
}

/// Requête prête pour le moteur HTTP : URL encodée, headers implicites utiles
/// (User-Agent, Content-Type), body lu ou référencé.
pub fn resolve(request: &EffectiveRequest, root: &Path) -> Result<ResolvedRequest, CoreError> {
    let Some(wire) = request.graphql else {
        return build(request, root);
    };
    let mut request = request.clone();
    if let Some(body) = request.body.as_mut().filter(|b| b.kind == BodyType::Form) {
        blank_uploads(body);
    }
    let mut fallback = None;
    if wire.persisted {
        let mut full = request.clone();
        persist(&mut full, true)?;
        fallback = Some(build(&full, root)?);
        persist(&mut request, false)?;
    }
    let mut resolved = build(&request, root)?;
    resolved.graphql = Some(Box::new(uf_exec::GraphqlSend { fallback }));
    Ok(resolved)
}

fn build(request: &EffectiveRequest, root: &Path) -> Result<ResolvedRequest, CoreError> {
    if request.url.is_empty() {
        return Err(CoreError::new("http-url-missing"));
    }
    let mut headers: Vec<Header> = request
        .headers
        .iter()
        .map(|h| Header::new(&h.name, h.value.clone().unwrap_or_default()))
        .collect();
    for implicit in implicit_headers(request) {
        if matches!(implicit.name.as_str(), "User-Agent" | "Content-Type")
            && let Some(value) = implicit.value
        {
            headers.push(Header::new(implicit.name, value));
        }
    }
    let body = match &request.body {
        None => RequestBody::None,
        Some(b) => match b.kind {
            BodyType::None => RequestBody::None,
            BodyType::Urlencoded => RequestBody::Bytes(urlencoded(&b.fields).into_bytes()),
            BodyType::Form => RequestBody::Form(
                b.fields
                    .iter()
                    .filter(|f| f.enabled)
                    .map(|f| {
                        let value = match (f.kind, &f.src) {
                            (Some(FieldType::File), Some(src)) => {
                                PartValue::File(collection_file(root, src)?)
                            }
                            _ => PartValue::Text(f.value.clone().unwrap_or_default()),
                        };
                        Ok(FormPart {
                            name: f.name.clone(),
                            value,
                            content_type: f.content_type.clone(),
                        })
                    })
                    .collect::<Result<_, CoreError>>()?,
            ),
            _ => match (&b.src, &b.content) {
                (Some(src), _) => RequestBody::File(collection_file(root, src)?),
                (None, content) => {
                    RequestBody::Bytes(content.clone().unwrap_or_default().into_bytes())
                }
            },
        },
    };
    let url = if request.settings.encode_url.unwrap_or(true) {
        encode_url(&request.url)
    } else {
        request.url.clone()
    };
    let mut resolved = ResolvedRequest {
        method: request.method.clone(),
        url,
        headers,
        body,
        settings: request.settings.clone(),
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
        graphql: None,
        decode: request.soap.as_ref().map(|_| crate::soap::decode as _),
        inspect: None,
        llm: request.llm.map(|llm| llm.send),
        reception: uf_exec::Reception {
            idle: request.idle_timeout,
            ..uf_exec::Reception::default()
        },
    };
    // Avant l'auth : une signature porte sur l'enveloppe envoyée.
    if let Some(soap) = &request.soap {
        soap.apply(&mut resolved, root)?;
    }
    request.network().apply(&mut resolved, root)?;
    if let Some(auth) = &request.auth {
        let context = uf_exec::auth::AuthContext {
            item_id: request
                .auth_source
                .as_ref()
                .map(|source| source.item_id.clone()),
            path: request
                .auth_source
                .as_ref()
                .map(|source| source.path.clone()),
        };
        match auth {
            AuthConfig::Plugin { plugin, config } => {
                let collection =
                    crate::plugins::of_collection(&uf_store::storage::FsStorage::new(root));
                let plugins = crate::plugins::current();
                plugins.auth(plugin, config, &collection, &mut resolved, &context)?;
            }
            _ => uf_exec::auth::apply_auth(&mut resolved, auth, &context)?,
        }
    }
    Ok(resolved)
}

/// `*.domaine` accepte les sous-domaines ; un hôte sans joker doit correspondre.
pub(crate) fn host_matches(pattern: &str, host: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    let host = host.to_ascii_lowercase();
    if pattern == host {
        return true;
    }
    pattern
        .strip_prefix("*.")
        .is_some_and(|suffix| host.ends_with(&format!(".{suffix}")))
}

/// Convertit une requête résolue pour la génération de code (plan 23).
pub fn codegen_request(request: &ResolvedRequest) -> uf_convert::codegen::CodegenRequest {
    use uf_convert::codegen::{CodegenBody, CodegenHeader, CodegenPart, CodegenRequest};
    let body = match &request.body {
        RequestBody::None => CodegenBody::None,
        RequestBody::Bytes(bytes) => CodegenBody::Text(String::from_utf8_lossy(bytes).into_owned()),
        RequestBody::File(path) => CodegenBody::File(path.to_string_lossy().into_owned()),
        RequestBody::Form(parts) => CodegenBody::Form(
            parts
                .iter()
                .map(|part| CodegenPart {
                    name: part.name.clone(),
                    value: match &part.value {
                        PartValue::Text(text) => Some(text.clone()),
                        PartValue::File(_) => None,
                    },
                    file: match &part.value {
                        PartValue::File(path) => Some(path.to_string_lossy().into_owned()),
                        PartValue::Text(_) => None,
                    },
                    content_type: part.content_type.clone(),
                })
                .collect(),
        ),
    };
    CodegenRequest {
        method: request.method.clone(),
        url: request.url.clone(),
        headers: request
            .headers
            .iter()
            .map(|header| CodegenHeader {
                name: header.name.clone(),
                value: header.value.clone(),
            })
            .collect(),
        body,
    }
}

/// Convertit une requête effective dont les variables n'ont pas été rendues :
/// les marqueurs {{nom}} restent dans l'URL, les en-têtes et le body.
pub fn codegen_request_unrendered(
    request: &EffectiveRequest,
    root: &Path,
) -> Result<uf_convert::codegen::CodegenRequest, CoreError> {
    let mut effective = request.clone();
    // apply_query_params encode les accolades ; on les rétablit pour laisser
    // les variables visibles dans l'URL générée.
    effective.url = apply_query_params(&effective.url, &effective.params)
        .replace("%7B%7B", "{{")
        .replace("%7D%7D", "}}");
    effective.params.clear();
    effective.settings.encode_url = Some(false);
    let resolved = resolve(&effective, root)?;
    Ok(codegen_request(&resolved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_store::storage::MemStorage;

    fn store() -> (MemStorage, SettingsStore) {
        let s = MemStorage::default();
        let files = |p: &str, t: &str| s.write(p, t.as_bytes()).unwrap();
        files(
            "collection/_folder.yaml",
            "format: 1\nid: R\nheaders:\n  - name: X-Root\n    value: r\n  - name: X-Shared\n    value: root\nauth:\n  type: bearer\n  token: tok\nsettings:\n  timeoutMs: 1000\n  followRedirects: false\n",
        );
        files(
            "collection/users/_folder.yaml",
            "format: 1\nid: U\nheaders:\n  - name: x-shared\n    value: users\n  - name: X-Off\n    value: o\n    enabled: false\nauth:\n  type: inherit\nsettings:\n  timeoutMs: 2000\n",
        );
        files(
            "collection/users/get.req.yaml",
            "format: 1\nid: G\nname: Get\nmethod: GET\nurl: http://h:8080/users/:id/posts/:missing?q=1\npathParams:\n  - name: id\n    value: \"42\"\nheaders:\n  - name: X-Req\n    value: q\nsettings:\n  timeoutMs: 3000\n",
        );
        let dir = std::env::temp_dir().join("uf-core-request-tests");
        let settings = SettingsStore::new(crate::settings::SettingsFiles {
            install: None,
            user: dir.join("absent.yaml"),
        });
        (s, settings)
    }

    fn eff(s: &MemStorage, settings: &SettingsStore, path: &str) -> EffectiveRequest {
        let item = read_file(s, path).unwrap().item;
        effective(s, Path::new("absent-root"), path, &item, settings).unwrap()
    }

    #[test]
    fn merges_folders_then_request() {
        let (s, settings) = store();
        let e = eff(&s, &settings, "collection/users/get.req.yaml");
        assert_eq!(e.url, "http://h:8080/users/42/posts/:missing?q=1");
        let names: Vec<_> = e
            .headers
            .iter()
            .map(|h| format!("{}={}", h.name, h.value.clone().unwrap_or_default()))
            .collect();
        assert_eq!(names, ["X-Root=r", "x-shared=users", "X-Req=q"]);
        assert_eq!(e.auth.unwrap().kind_code(), "bearer");
        assert_eq!(e.settings.timeout_ms, Some(3000));
        assert_eq!(e.settings.follow_redirects, Some(false));
        // Défaut intégré non surchargé.
        assert_eq!(e.settings.max_redirects, Some(10));
    }

    #[test]
    fn codegen_unrendered_keeps_variable_markers() {
        let (s, settings) = store();
        let mut request = eff(&s, &settings, "collection/users/get.req.yaml");
        request.url = "http://h/{{base}}/users?q={{deja}}".into();
        request.params.push(KeyValue {
            name: "x".into(),
            value: Some("{{valeur}}".into()),
            enabled: true,
            description: None,
            extra: Map::new(),
        });
        request.headers.push(KeyValue {
            name: "X-Auth".into(),
            value: Some("Bearer {{jeton}}".into()),
            enabled: true,
            description: None,
            extra: Map::new(),
        });
        request.body = Some(Body {
            kind: BodyType::Json,
            content: Some("{\"a\":\"{{variable}}\"}".into()),
            src: None,
            fields: Vec::new(),
            extra: Map::new(),
        });
        let codegen = codegen_request_unrendered(&request, Path::new("absent-root")).unwrap();
        assert!(codegen.url.contains("{{base}}"), "{}", codegen.url);
        assert!(codegen.url.contains("q={{deja}}"), "{}", codegen.url);
        assert!(codegen.url.contains("x={{valeur}}"), "{}", codegen.url);
        let auth = codegen.headers.iter().find(|h| h.name == "X-Auth").unwrap();
        assert_eq!(auth.value, "Bearer {{jeton}}");
        assert!(
            matches!(&codegen.body, uf_convert::codegen::CodegenBody::Text(text) if text.contains("{{variable}}"))
        );
    }

    #[test]
    fn a_draft_replaces_the_file() {
        let (s, settings) = store();
        let path = "collection/users/get.req.yaml";
        let mut json = item_to_json(&read_file(&s, path).unwrap().item);
        json["method"] = "PURGE".into();
        json["settings"] = serde_json::json!({});
        let item = item_from_json(path, &json).unwrap();
        let e = effective(&s, Path::new("absent-root"), path, &item, &settings).unwrap();
        assert_eq!(e.method, "PURGE");
        assert_eq!(e.settings.timeout_ms, Some(2000));
        assert_eq!(
            item_from_json(path, &serde_json::json!({"format": 1}))
                .unwrap_err()
                .code,
            "format-missing-field"
        );
    }

    #[test]
    fn soap_requests_become_post_with_soap_headers() {
        let (s, settings) = store();
        s.write(
            "collection/add.soap.yaml",
            b"format: 1\nid: S\nname: Add\nurl: http://h/soap\nsoapVersion: \"1.1\"\naction: urn:Add\nenvelope: <e/>\n",
        )
        .unwrap();
        let e = eff(&s, &settings, "collection/add.soap.yaml");
        assert_eq!(e.method, "POST");
        let h = |n: &str| {
            e.headers
                .iter()
                .find(|h| h.name == n)
                .and_then(|h| h.value.clone())
        };
        assert_eq!(h("SOAPAction").as_deref(), Some("\"urn:Add\""));
        assert_eq!(
            h("Content-Type").as_deref(),
            Some("text/xml; charset=utf-8")
        );
        assert_eq!(e.body.unwrap().content.as_deref(), Some("<e/>"));
    }

    #[test]
    fn implicit_headers_skip_explicit_ones() {
        let (s, settings) = store();
        let mut e = eff(&s, &settings, "collection/users/get.req.yaml");
        e.body = Some(Body {
            kind: BodyType::Urlencoded,
            content: None,
            src: None,
            fields: vec![uf_model::collection::FormField {
                name: "a b".into(),
                kind: None,
                value: Some("é&".into()),
                src: None,
                content_type: None,
                enabled: true,
                extra: Map::new(),
            }],
            extra: Map::new(),
        });
        e.headers.push(header("accept", "text/plain"));
        let implicit = implicit_headers(&e);
        let pairs: Vec<_> = implicit
            .iter()
            .map(|h| (h.name.as_str(), h.value.as_deref().unwrap_or("?")))
            .collect();
        assert_eq!(pairs[0], ("Host", "h:8080"));
        assert!(pairs[1].1.starts_with("u-fetch/"));
        assert!(!pairs.iter().any(|(n, _)| *n == "Accept"));
        assert!(pairs.contains(&("Content-Type", "application/x-www-form-urlencoded")));
        assert!(pairs.contains(&("Content-Length", "13")));
        let resolved = resolve(&e, Path::new("root")).unwrap();
        assert_eq!(resolved.body, RequestBody::Bytes(b"a+b=%C3%A9%26".to_vec()));
        assert!(resolved.headers.iter().any(|h| h.name == "User-Agent"));
        assert!(!resolved.headers.iter().any(|h| h.name == "Host"));
    }

    #[test]
    fn body_files_must_stay_in_the_collection() {
        let root = Path::new("root");
        assert!(collection_file(root, "./collection/a.bin").is_ok());
        assert!(collection_file(root, "collection/../a.bin").is_ok());
        for bad in ["../secret", "collection/../../x", "/etc/passwd"] {
            assert_eq!(
                collection_file(root, bad).unwrap_err().code,
                "http-body-outside",
                "{bad}"
            );
        }
    }

    #[test]
    fn body_files_never_reach_the_local_state_or_a_link_target() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("shop");
        for file in [
            "shop/.git/config",
            "shop/.ufetch/local.db",
            "key",
            "shop/a.bin",
        ] {
            let file = temp.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "secret").unwrap();
        }
        assert!(collection_file(&root, "missing/../a.bin").is_ok());
        assert!(collection_file(&root, "missing/a.bin").is_ok());
        let mut refused = vec![".git/config", "./.ufetch/local.db"];
        if cfg!(unix) {
            refused.push("link");
            #[cfg(unix)]
            std::os::unix::fs::symlink("../key", root.join("link")).unwrap();
        }
        for bad in refused {
            let error = collection_file(&root, bad).unwrap_err();
            assert_eq!(error.code, "http-body-outside", "{bad}");
        }
    }

    #[test]
    fn urls_are_encoded_unless_disabled() {
        assert_eq!(
            encode_url("http://h/a b?q=é&x=%20"),
            "http://h/a%20b?q=%C3%A9&x=%20"
        );
        assert_eq!(apply_path_params("/:a/:b", &[]), "/:a/:b");
        assert_eq!(
            apply_path_params("https://h/:a?x=:a", &[header("a", "1")]),
            "https://h/1?x=:a"
        );
    }
}
