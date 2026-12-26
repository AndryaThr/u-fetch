//! Historique des envois (plan 18) : enregistrement, recherche, rejeu et purge.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use similar::TextDiff;
use uf_db::{HistoryEntry, HistoryFilter, HistoryRow, LocalDb, NewHistory};
use uf_exec::auth::DigestAuth;
use uf_exec::http::{Header, PartValue, RequestBody, ResolvedRequest, ResponseMeta};
use uf_model::CoreError;
use uf_model::collection::{Body, BodyType, FieldType, FormField, KeyValue, Request};
use uf_model::node::Map;
use uf_model::record::{FromNode, ToNode};
use uf_model::settings::RequestDefaults;

use crate::secrets::mask;
use crate::settings::{JsonValue, Resolved, from_json, to_json};

/// Taille maximale du body enregistré (octets) ; au-delà, tronqué et marqué.
pub const MAX_SAVED_BODY: usize = 1 << 20;

/// Politique d'historique issue des paramètres (plan 09).
#[derive(Debug, Clone, Copy)]
pub struct HistoryPolicy {
    pub retention_days: Option<u32>,
    pub max_entries: u32,
    pub save_bodies: bool,
    pub save_secrets: bool,
}

impl Default for HistoryPolicy {
    fn default() -> Self {
        Self {
            retention_days: Some(30),
            max_entries: 10_000,
            save_bodies: true,
            save_secrets: false,
        }
    }
}

impl HistoryPolicy {
    /// Lit `history.*` depuis les paramètres résolus ; garde les valeurs par défaut sinon.
    pub fn from_resolved(resolved: &Resolved) -> Self {
        let fallback = Self::default();
        let Some(history) = &resolved.settings.history else {
            return fallback;
        };
        Self {
            retention_days: history.retention_days.or(fallback.retention_days),
            max_entries: history.max_entries.unwrap_or(fallback.max_entries),
            save_bodies: history.save_bodies.unwrap_or(fallback.save_bodies),
            save_secrets: history.save_secrets.unwrap_or(fallback.save_secrets),
        }
    }
}

/// Représentation sérialisable de la requête résolue (les réglages passent par leur Node).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredRequest {
    method: String,
    url: String,
    headers: Vec<Header>,
    body: RequestBody,
    settings: Value,
    #[serde(default)]
    ca_files: Vec<PathBuf>,
    digest: Option<DigestAuth>,
}

impl StoredRequest {
    fn from_request(request: &ResolvedRequest) -> Self {
        Self {
            method: request.method.clone(),
            url: request.url.clone(),
            headers: request.headers.clone(),
            body: request.body.clone(),
            settings: to_json(&request.settings.to_node()),
            ca_files: request.ca_files.clone(),
            digest: request.digest.clone(),
        }
    }

    fn into_request(self) -> Result<ResolvedRequest, CoreError> {
        let settings = RequestDefaults::from_node(from_json(&self.settings), "settings")?;
        Ok(ResolvedRequest {
            method: self.method,
            url: self.url,
            headers: self.headers,
            body: self.body,
            settings,
            ca_files: self.ca_files,
            digest: self.digest,
            client_cert: None,
            proxy: None,
            graphql: None,
            decode: None,
            inspect: None,
            llm: None,
            reception: uf_exec::Reception::default(),
        })
    }
}

/// Données d'un envoi à archiver.
#[derive(Debug)]
pub struct HistoryRecord<'a> {
    pub exec_id: u32,
    pub collection_id: &'a str,
    pub item_id: &'a str,
    pub request: &'a ResolvedRequest,
    pub meta: &'a ResponseMeta,
    pub body: &'a [u8],
    pub secret_values: &'a [String],
    pub policy: HistoryPolicy,
    /// Tests de scripts et validations `expect:` de cet envoi.
    pub tests: &'a [uf_script::TestResult],
    /// Exécution du runner à laquelle cet envoi appartient (plan 30).
    pub run_id: Option<&'a str>,
    /// `mcp:<client>` pour l'envoi d'un agent.
    pub origin: Option<&'a str>,
}

/// Détail décodé pour l'UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryDetail {
    pub row: HistoryRow,
    pub request: JsonValue,
    pub response_meta: Option<JsonValue>,
    pub response_body: Option<String>,
    /// Résultats `pm.test` / `expect` enregistrés avec cet envoi (plan 27).
    pub tests: Vec<uf_script::TestResult>,
}

/// Filtre de recherche côté UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryQuery {
    pub text: Option<String>,
    pub status: Option<u16>,
    pub method: Option<String>,
    pub host: Option<String>,
    /// Millisecondes Unix incluses.
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub collection: Option<String>,
    /// N'garder que les envois d'une exécution du runner (plan 30).
    pub run: Option<String>,
    /// Envois d'un seul élément (panneau latéral).
    pub item: Option<String>,
    pub offset: u32,
    pub limit: u32,
}

impl HistoryQuery {
    fn filter(&self) -> HistoryFilter {
        HistoryFilter {
            text: self.text.clone(),
            status: self.status,
            method: self.method.clone(),
            host: self.host.clone(),
            from: self.from.map(|value| value as i64),
            to: self.to.map(|value| value as i64),
            collection: self.collection.clone(),
            run: self.run.clone(),
            item: self.item.clone(),
        }
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

fn history_error(context: &str, error: impl std::fmt::Display) -> CoreError {
    CoreError::new("history-failed")
        .arg("context", context.to_owned())
        .arg("message", error.to_string())
}

fn encode_blob(bytes: &[u8]) -> Result<Vec<u8>, CoreError> {
    // Un compresseur par thread : le créer coûte plus que compresser un échange.
    thread_local! {
        static ZSTD: std::cell::RefCell<Option<zstd::bulk::Compressor<'static>>> =
            const { std::cell::RefCell::new(None) };
    }
    ZSTD.with_borrow_mut(|slot| {
        let compressor = match slot {
            Some(compressor) => compressor,
            None => slot.insert(zstd::bulk::Compressor::new(0)?),
        };
        compressor.compress(bytes)
    })
    .map_err(|error: std::io::Error| history_error("zstd", error))
}

fn decode_blob(bytes: &[u8]) -> Result<Vec<u8>, CoreError> {
    zstd::decode_all(bytes).map_err(|error| history_error("zstd", error))
}

/// Masque récursivement les chaînes d'un JSON (gérait les en-têtes, l'URL, le body…).
fn mask_value(value: &mut Value, secrets: &[String]) {
    if secrets.is_empty() {
        return;
    }
    match value {
        Value::String(text) => *text = mask(text, secrets),
        Value::Array(items) => {
            for item in items {
                mask_value(item, secrets);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                mask_value(item, secrets);
            }
        }
        _ => {}
    }
}

pub(crate) fn host_of(url: &str) -> String {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if authority.starts_with('[') {
        return authority
            .split(']')
            .next()
            .map_or_else(|| authority.to_lowercase(), |host| format!("{host}]"));
    }
    authority
        .split(':')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

/// Enregistre un envoi, applique les masques et les plafonds puis purge l'historique.
pub fn record(db: &LocalDb, input: &HistoryRecord<'_>) -> Result<f64, CoreError> {
    let mut request = serde_json::to_value(StoredRequest::from_request(input.request))
        .map_err(|error| history_error("request", error))?;
    let mut meta =
        serde_json::to_value(input.meta).map_err(|error| history_error("meta", error))?;
    let mut response_body = if input.policy.save_bodies {
        let limit = input.body.len().min(MAX_SAVED_BODY);
        let mut value = input.body[..limit].to_vec();
        if !input.policy.save_secrets && !input.secret_values.is_empty() {
            value = mask(&String::from_utf8_lossy(&value), input.secret_values).into_bytes();
        }
        Some(value)
    } else {
        None
    };
    if !input.policy.save_secrets {
        mask_value(&mut request, input.secret_values);
        mask_value(&mut meta, input.secret_values);
        if let Some(body) = response_body.as_mut() {
            *body = mask(&String::from_utf8_lossy(body), input.secret_values).into_bytes();
        }
    }
    let request_text = request.to_string();
    let response_text = response_body
        .as_deref()
        .map(|body| String::from_utf8_lossy(body).into_owned())
        .unwrap_or_default();
    let request_blob = encode_blob(request_text.as_bytes())?;
    let meta_blob = encode_blob(meta.to_string().as_bytes())?;
    let body_blob = match response_body.as_deref() {
        Some(body) => Some(encode_blob(body)?),
        None => None,
    };
    let stored_url = if input.policy.save_secrets {
        input.request.url.clone()
    } else {
        mask(&input.request.url, input.secret_values)
    };
    let tests = if input.tests.is_empty() {
        None
    } else {
        let mut text =
            serde_json::to_string(input.tests).map_err(|error| history_error("tests", error))?;
        if !input.policy.save_secrets {
            text = mask(&text, input.secret_values);
        }
        Some(text)
    };
    let id = db.history_insert(&NewHistory {
        exec_id: i64::from(input.exec_id),
        collection_id: input.collection_id.to_owned(),
        item_id: input.item_id.to_owned(),
        sent_at: now_ms(),
        method: input.request.method.to_uppercase(),
        url: stored_url,
        host: host_of(&input.request.url),
        status: Some(i64::from(input.meta.status)),
        duration_ms: input.meta.timings.total,
        size: input.meta.size,
        request: request_blob,
        response_meta: Some(meta_blob),
        response_body: body_blob,
        body_truncated: input.meta.partial.is_some() || input.meta.size > MAX_SAVED_BODY as f64,
        request_text: mask_object(
            &request_text,
            input.secret_values,
            input.policy.save_secrets,
        ),
        response_text: mask_object(
            &response_text,
            input.secret_values,
            input.policy.save_secrets,
        ),
        tests,
        run_id: input.run_id.map(str::to_owned),
        origin: input.origin.map(str::to_owned),
    })?;
    let cutoff = input
        .policy
        .retention_days
        .map(|days| now_ms() - i64::from(days) * 86_400_000);
    db.history_prune(cutoff, input.policy.max_entries as usize)
        .map_err(|error| history_error("prune", error))?;
    Ok(id)
}

fn mask_object(text: &str, secrets: &[String], keep: bool) -> String {
    if keep {
        text.to_owned()
    } else {
        mask(text, secrets)
    }
}

/// Recherche paginée, du plus récent au plus ancien.
pub fn query(db: &LocalDb, query: &HistoryQuery) -> Result<Vec<HistoryRow>, CoreError> {
    db.history_query(&query.filter(), query.offset, query.limit)
}

/// Détail décodé, ou `None` si l'entrée a été purgée.
pub fn get(db: &LocalDb, id: f64) -> Result<Option<HistoryDetail>, CoreError> {
    let Some(entry) = db
        .history_get(id)
        .map_err(|error| history_error("get", error))?
    else {
        return Ok(None);
    };
    let request_bytes = decode_blob(&entry.request)?;
    let request: Value = serde_json::from_slice(&request_bytes)
        .map_err(|error| history_error("request-json", error))?;
    let response_meta = match entry.response_meta.as_deref() {
        Some(bytes) => Some(JsonValue(
            serde_json::from_slice(&decode_blob(bytes)?)
                .map_err(|error| history_error("meta-json", error))?,
        )),
        None => None,
    };
    let response_body = match entry.response_body.as_deref() {
        Some(bytes) => Some(String::from_utf8_lossy(&decode_blob(bytes)?).into_owned()),
        None => None,
    };
    let tests = match entry.tests.as_deref() {
        Some(text) => {
            serde_json::from_str(text).map_err(|error| history_error("tests-json", error))?
        }
        None => Vec::new(),
    };
    Ok(Some(HistoryDetail {
        row: entry.row,
        request: JsonValue(request),
        response_meta,
        response_body,
        tests,
    }))
}

fn entry(db: &LocalDb, id: f64) -> Result<HistoryEntry, CoreError> {
    db.history_get(id)
        .map_err(|error| history_error("get", error))?
        .ok_or_else(|| CoreError::new("history-unknown").arg("id", id.to_string()))
}

fn stored(entry: &HistoryEntry) -> Result<StoredRequest, CoreError> {
    let request_bytes = decode_blob(&entry.request)?;
    serde_json::from_slice(&request_bytes).map_err(|error| history_error("request-json", error))
}

/// Rejoue la requête résolue exactement telle qu'elle a été enregistrée.
pub fn replay_exact(db: &LocalDb, id: f64) -> Result<ResolvedRequest, CoreError> {
    stored(&entry(db, id)?)?.into_request()
}

/// Identifiant de la requête source d'une entrée (rejeu avec l'environnement courant).
pub fn source_item(db: &LocalDb, id: f64) -> Result<String, CoreError> {
    let entry = entry(db, id)?;
    if entry.row.item_id.is_empty() {
        return Err(CoreError::new("history-no-source").arg("id", id.to_string()));
    }
    Ok(entry.row.item_id)
}

/// Remplit `target` (méthode, URL, headers, body) avec la requête enregistrée :
/// valeurs résolues, variables non reconstituées, secrets masqués s'ils l'étaient.
pub fn fill_request(db: &LocalDb, id: f64, target: &mut Request) -> Result<(), CoreError> {
    let stored = stored(&entry(db, id)?)?;
    let content_type = stored
        .headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case("content-type"))
        .map(|header| header.value.to_ascii_lowercase())
        .unwrap_or_default();
    target.method = stored.method;
    target.url = stored.url;
    target.params.clear();
    target.path_params.clear();
    target.headers = stored
        .headers
        .into_iter()
        .map(|header| KeyValue {
            name: header.name,
            value: Some(header.value),
            enabled: true,
            description: None,
            extra: Map::new(),
        })
        .collect();
    let body = |kind, content, src, fields| Body {
        kind,
        content,
        src,
        fields,
        extra: Map::new(),
    };
    target.body = match stored.body {
        RequestBody::None => None,
        RequestBody::Bytes(bytes) => {
            let kind = if content_type.contains("json") {
                BodyType::Json
            } else if content_type.contains("xml") {
                BodyType::Xml
            } else if content_type.contains("html") {
                BodyType::Html
            } else {
                BodyType::Text
            };
            let text = String::from_utf8_lossy(&bytes).into_owned();
            Some(body(kind, Some(text), None, Vec::new()))
        }
        RequestBody::File(path) => Some(body(
            BodyType::Binary,
            None,
            Some(path.to_string_lossy().into_owned()),
            Vec::new(),
        )),
        RequestBody::Form(parts) => {
            let fields = parts
                .into_iter()
                .map(|part| {
                    let (kind, value, src) = match part.value {
                        PartValue::Text(text) => (FieldType::Text, Some(text), None),
                        PartValue::File(path) => (
                            FieldType::File,
                            None,
                            Some(path.to_string_lossy().into_owned()),
                        ),
                    };
                    FormField {
                        name: part.name,
                        kind: Some(kind),
                        value,
                        src,
                        content_type: part.content_type,
                        enabled: true,
                        extra: Map::new(),
                    }
                })
                .collect();
            Some(body(BodyType::Form, None, None, fields))
        }
    };
    Ok(())
}

/// Enregistre l'entrée `id` comme nouvelle requête `.req.yaml` nommée `name` sous
/// `parent` (valeurs résolues) ; renvoie son chemin.
pub fn save_to_collection(
    db: &LocalDb,
    tree: &crate::tree::Tree,
    id: f64,
    parent: Option<&str>,
    name: &str,
) -> Result<String, CoreError> {
    // Lire l'entrée avant de créer le fichier : une entrée purgée ne laisse rien.
    entry(db, id)?;
    let path = tree.create(uf_store::index::EntryKind::Request, parent, name)?;
    let uf_store::file::Item::Request(mut request) = tree.read_request(&path)? else {
        return Err(CoreError::new("item-unknown").arg("path", path));
    };
    fill_request(db, id, &mut request)?;
    tree.save_item(&path, uf_store::file::Item::Request(request))?;
    Ok(path)
}

/// Diff texte ligne à ligne (préfixes `+`, `-`, ` `).
pub fn diff(a: &str, b: &str) -> String {
    let diff = TextDiff::from_lines(a, b);
    let mut out = String::new();
    for change in diff.iter_all_changes() {
        let sign = match change.tag() {
            similar::ChangeTag::Delete => '-',
            similar::ChangeTag::Insert => '+',
            similar::ChangeTag::Equal => ' ',
        };
        out.push(sign);
        out.push_str(change.value());
        if !change.value().ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

/// Vide complètement l'historique de la collection.
pub fn clear(db: &LocalDb) -> Result<usize, CoreError> {
    db.history_clear()
        .map_err(|error| history_error("clear", error))
}
