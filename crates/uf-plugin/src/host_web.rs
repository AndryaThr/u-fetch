//! Le navigateur n'exécute pas de plugin : Wasmtime n'y tourne pas. Mêmes types,
//! et un hôte qui le dit dès sa création.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use uf_model::CoreError;

use crate::manifest::{Manifest, Permission, PluginKind};

#[derive(Debug, Clone)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<Header>,
    pub body: Vec<u8>,
}

pub type AuthRequest = HttpRequest;

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub item_id: Option<String>,
    pub path: Option<String>,
    pub config: String,
}

#[derive(Debug, Clone)]
pub struct ImportInput {
    pub name: String,
    pub text: String,
    pub files: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct ImportedRequest {
    pub folder: Vec<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ImportResult {
    pub name: String,
    pub requests: Vec<ImportedRequest>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ExportResult {
    pub filename: String,
    pub text: String,
    pub files: Vec<(String, String)>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CodegenRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<Header>,
    pub body_kind: String,
    pub body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CodegenOptions {
    pub indent: u32,
    pub keep_variables: bool,
    pub secret_names: Vec<String>,
}

pub trait Network: Send + Sync {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, String>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Limits {
    pub fuel: u64,
    pub memory_bytes: usize,
    pub timeout: Duration,
}

/// N'existe jamais ici.
#[derive(Debug, Clone)]
pub enum Plugin {}

#[derive(Debug)]
pub enum Host {}

impl Host {
    pub fn new(_limits: Limits, _network: Arc<dyn Network>) -> Result<Self, CoreError> {
        Err(CoreError::new("browser-unsupported").arg("feature", "plugins"))
    }

    pub fn load(
        &self,
        _manifest: &Manifest,
        _wasm: &[u8],
        _granted: &[Permission],
        _data: PathBuf,
    ) -> Result<Plugin, CoreError> {
        match *self {}
    }

    pub fn probe(
        &self,
        _plugin: &Plugin,
        _kind: PluginKind,
    ) -> Result<Option<(String, String)>, CoreError> {
        match *self {}
    }

    pub fn auth(
        &self,
        _plugin: &Plugin,
        _request: AuthRequest,
        _context: AuthContext,
    ) -> Result<AuthRequest, CoreError> {
        match *self {}
    }

    pub fn detect(&self, _plugin: &Plugin, _input: ImportInput) -> Result<u32, CoreError> {
        match *self {}
    }

    pub fn import(&self, _plugin: &Plugin, _input: ImportInput) -> Result<ImportResult, CoreError> {
        match *self {}
    }

    pub fn export(
        &self,
        _plugin: &Plugin,
        _name: String,
        _requests: Vec<ImportedRequest>,
    ) -> Result<ExportResult, CoreError> {
        match *self {}
    }

    pub fn generate(
        &self,
        _plugin: &Plugin,
        _request: CodegenRequest,
        _options: CodegenOptions,
    ) -> Result<String, CoreError> {
        match *self {}
    }

    pub fn evaluate(&self, _plugin: &Plugin, _args: Vec<String>) -> Result<String, CoreError> {
        match *self {}
    }
}
