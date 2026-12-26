//! Enregistrement : proxy vers une API réelle, chaque réponse écrite en exemple (plan 55).

use std::path::Path;
use std::sync::Arc;

use uf_core::exec::{Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_core::send;
use uf_model::CoreError;
use uf_model::collection::{Example, ExampleResponse, KeyValue, Request};
use uf_model::node::Map;
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;
use uf_store::collection::save;
use uf_store::file::{Item, ItemFile};
use uf_store::storage::{FsStorage, Storage};

use crate::State;
use crate::route::find_route;

/// En-têtes qui ne se recopient pas vers l'amont.
const REQUEST_HOP: [&str; 10] = [
    "host",
    "connection",
    "content-length",
    "transfer-encoding",
    "accept-encoding",
    "keep-alive",
    "upgrade",
    "te",
    "trailer",
    "proxy-connection",
];

/// En-têtes de réponse qui ne vont pas dans un exemple.
const RESPONSE_HOP: [&str; 6] = [
    "connection",
    "content-length",
    "transfer-encoding",
    "content-encoding",
    "keep-alive",
    "date",
];

/// Réponse d'une API réelle.
#[derive(Debug, Clone)]
pub struct Forwarded {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Proxy d'enregistrement, avec le moteur HTTP du plan 13.
#[derive(Debug)]
pub struct Recorder {
    base: String,
    engine: Arc<HttpEngine>,
    storage: FsStorage,
}

impl Recorder {
    pub fn new(root: &Path, base: &str, engine: Arc<HttpEngine>) -> Self {
        Self {
            base: base.trim_end_matches('/').to_owned(),
            engine,
            storage: FsStorage::new(root),
        }
    }

    /// Transmet la requête à l'API réelle et rend sa réponse.
    pub async fn forward(
        &self,
        method: &str,
        path_and_query: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<Forwarded, CoreError> {
        let suffix = if path_and_query.starts_with('/') {
            path_and_query.to_owned()
        } else {
            format!("/{path_and_query}")
        };
        let url = format!("{}{suffix}", self.base);
        let headers: Vec<Header> = headers
            .iter()
            .filter(|(name, _)| !REQUEST_HOP.contains(&name.to_ascii_lowercase().as_str()))
            .map(|(name, value)| Header::new(name.clone(), value.clone()))
            .collect();
        let settings =
            RequestDefaults::from_node(uf_model::node::Node::Map(Map::new()), "settings")
                .expect("réglages par défaut lisibles");
        let request = ResolvedRequest {
            method: method.to_owned(),
            url,
            headers,
            body: if body.is_empty() {
                RequestBody::None
            } else {
                RequestBody::Bytes(body.to_vec())
            },
            settings,
            ca_files: Vec::new(),
            digest: None,
            client_cert: None,
            proxy: None,
            graphql: None,
            decode: None,
            inspect: None,
            llm: None,
            reception: uf_core::exec::Reception::default(),
        };
        let engine = self.engine.clone();
        let exchange = tokio::task::spawn_blocking(move || send::wait(&engine, request))
            .await
            .map_err(|error| {
                CoreError::new("mock-record-failed").arg("message", error.to_string())
            })?
            .map_err(|error| {
                CoreError::new("mock-record-failed").arg("message", error.to_string())
            })?;
        let headers = exchange
            .meta
            .headers
            .iter()
            .filter(|header| !RESPONSE_HOP.contains(&header.name.to_ascii_lowercase().as_str()))
            .map(|header| (header.name.clone(), header.value.clone()))
            .collect();
        Ok(Forwarded {
            status: exchange.meta.status,
            headers,
            body: exchange.body,
        })
    }

    /// Écrit la réponse en exemple de la requête correspondante, ou d'une nouvelle.
    pub fn save_example(
        &self,
        state: &State,
        method: &str,
        path: &str,
        query: Option<&str>,
        wanted: Option<&str>,
        response: &Forwarded,
    ) -> Result<String, CoreError> {
        let request_path = find_route(state, method, path)
            .and_then(|(route, _)| route.request_path.clone())
            .map_or_else(|| self.new_request(method, path, query), Ok)?;
        let stem = uf_store::file::request_stem(&request_path).to_owned();
        let name = wanted
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("recorded")
            .to_owned();
        let mut slug = uf_model::slug::slugify(&name);
        if slug.is_empty() {
            slug = "recorded".to_owned();
        }
        let mut file = format!("{stem}.examples/{slug}.yaml");
        let mut number = 2;
        while self.storage.exists(&file) {
            file = format!("{stem}.examples/{slug}-{number}.yaml");
            number += 1;
        }
        let headers: Vec<KeyValue> = response
            .headers
            .iter()
            .map(|(header, value)| KeyValue {
                name: header.clone(),
                value: Some(value.clone()),
                enabled: true,
                description: None,
                extra: Map::new(),
            })
            .collect();
        let example = Example {
            format: uf_model::collection::FORMAT,
            id: uf_core::collections::new_id(),
            name,
            order: None,
            request: None,
            response: ExampleResponse {
                status: response.status,
                headers,
                body: Some(String::from_utf8_lossy(&response.body).into_owned()),
                extra: Map::new(),
            },
            extra: Map::new(),
        };
        save(
            &self.storage,
            &file,
            &ItemFile {
                header: String::new(),
                item: Item::Example(example),
                read_only: None,
            },
        )?;
        Ok(file)
    }

    fn new_request(
        &self,
        method: &str,
        path: &str,
        query: Option<&str>,
    ) -> Result<String, CoreError> {
        let mut slug = uf_model::slug::slugify(&format!("{}-{path}", method.to_lowercase()));
        if slug.is_empty() {
            slug = "mock-request".to_owned();
        }
        let mut file = format!("collection/mocked/{slug}.req.yaml");
        let mut number = 2;
        while self.storage.exists(&file) {
            file = format!("collection/mocked/{slug}-{number}.req.yaml");
            number += 1;
        }
        let url = match query.filter(|query| !query.is_empty()) {
            Some(query) => format!("{{{{baseUrl}}}}{path}?{query}"),
            None => format!("{{{{baseUrl}}}}{path}"),
        };
        let request: Request = uf_core::convert::ir::request(
            uf_core::collections::new_id(),
            format!("{method} {path}"),
            method,
            url,
        );
        save(
            &self.storage,
            &file,
            &ItemFile {
                header: String::new(),
                item: Item::Request(request),
                read_only: None,
            },
        )?;
        Ok(file)
    }
}
