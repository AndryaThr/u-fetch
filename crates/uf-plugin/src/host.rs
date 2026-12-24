//! Exécution d'un plugin. Chaque appel part d'une instance neuve, sans mémoire
//! du précédent, sur un fil à part : un plugin bloqué ne bloque pas l'application.

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use uf_model::CoreError;
use wasmtime::component::{Component, HasSelf, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap};
use wasmtime_wasi::filesystem::FsPerms;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::manifest::{Manifest, Permission, PluginKind};

mod bindings {
    /// Types et interface `http`, partagés par tous les mondes.
    pub mod host {
        wasmtime::component::bindgen!({ world: "host", path: "../../wit" });
    }
    macro_rules! world {
        ($module:ident, $world:literal) => {
            pub mod $module {
                wasmtime::component::bindgen!({
                    world: $world,
                    path: "../../wit",
                    with: {
                        "ufetch:plugin/types": super::host::ufetch::plugin::types,
                        "ufetch:plugin/http": super::host::ufetch::plugin::http,
                    },
                });
            }
        };
    }
    world!(auth, "auth-plugin");
    world!(importer, "importer-plugin");
    world!(exporter, "exporter-plugin");
    world!(codegen, "codegen-plugin");
    world!(template_fn, "template-fn-plugin");
}

use bindings::host::ufetch::plugin::http;
pub use bindings::host::ufetch::plugin::http::{Request as HttpRequest, Response as HttpResponse};
pub use bindings::host::ufetch::plugin::types::{
    AuthContext, AuthRequest, CodegenOptions, CodegenRequest, ExportResult, Header, ImportInput,
    ImportResult, ImportedRequest,
};
use bindings::host::ufetch::plugin::types::{Host as TypesHost, PluginError};

/// Client HTTP de l'application, prêté aux plugins qui ont une permission
/// `network`. Il ne doit pas suivre les redirections : l'hôte suivant n'a peut-être
/// pas été accordé.
pub trait Network: Send + Sync {
    fn send(&self, request: HttpRequest) -> Result<HttpResponse, String>;
}

/// Bornes d'un appel.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Instructions, à peu près (« fuel » de Wasmtime).
    pub fuel: u64,
    pub memory_bytes: usize,
    /// Durée totale, attentes comprises.
    pub timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fuel: 2_000_000_000,
            memory_bytes: 128 << 20,
            timeout: Duration::from_secs(30),
        }
    }
}

/// Plugin compilé, avec ce qui lui est accordé.
#[derive(Clone)]
pub struct Plugin {
    name: String,
    component: Component,
    granted: Vec<Permission>,
    data: PathBuf,
}

impl std::fmt::Debug for Plugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugin")
            .field("name", &self.name)
            .field("granted", &self.granted)
            .finish_non_exhaustive()
    }
}

struct State {
    limits: StoreLimits,
    wasi: WasiCtx,
    table: ResourceTable,
    granted: Vec<Permission>,
    network: Arc<dyn Network>,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl TypesHost for State {}

impl http::Host for State {
    fn send(&mut self, request: HttpRequest) -> Result<HttpResponse, String> {
        let url = url::Url::parse(&request.url).map_err(|e| e.to_string())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(format!("unsupported scheme: {}", url.scheme()));
        }
        let host = url.host_str().unwrap_or_default();
        let port = url.port_or_known_default().unwrap_or(0);
        if !self.granted.iter().any(|p| p.allows_host(host, port)) {
            return Err(format!("permission denied: network:{host}"));
        }
        self.network.send(request)
    }
}

/// Hôte et port de `after` s'ils ne sont pas ceux de `before`. Une adresse
/// illisible compte comme un autre serveur ; passer de https à http aussi.
fn other_server(before: &str, after: &str) -> Option<(String, u16)> {
    let read = |text: &str| {
        let url = url::Url::parse(text).ok()?;
        let port = url.port_or_known_default().unwrap_or(0);
        Some((url.scheme().to_owned(), url.host_str()?.to_owned(), port))
    };
    let after_server = read(after);
    if before == after || (after_server.is_some() && read(before) == after_server) {
        return None;
    }
    let (_, host, port) = after_server.unwrap_or_default();
    Some((host, port))
}

/// Moteur Wasmtime partagé.
pub struct Host {
    engine: Engine,
    limits: Limits,
    network: Arc<dyn Network>,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

fn load_failed(plugin: &str, error: &wasmtime::Error) -> CoreError {
    CoreError::new("plugin-load-failed")
        .arg("plugin", plugin)
        .arg("message", format!("{error:#}"))
}

/// Arrêt forcé d'un appel.
fn stopped(plugin: &str, error: &wasmtime::Error) -> CoreError {
    let text = format!("{error:#}");
    let code = if error.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
        "plugin-fuel-exhausted"
    } else if text.contains("forcing trap when growing memory") {
        "plugin-memory-limit"
    } else {
        "plugin-failed"
    };
    CoreError::new(code)
        .arg("plugin", plugin)
        .arg("message", text)
}

/// Erreur que le plugin a renvoyée lui-même.
fn refused(plugin: &str, error: PluginError) -> CoreError {
    let (code, message) = match error {
        PluginError::InvalidInput(message) => ("plugin-invalid-input", message),
        PluginError::Denied(message) => ("plugin-access-denied", message),
        PluginError::Internal(message) => ("plugin-failed", message),
    };
    CoreError::new(code)
        .arg("plugin", plugin)
        .arg("message", message)
}

impl Host {
    pub fn new(limits: Limits, network: Arc<dyn Network>) -> Result<Self, CoreError> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(|e| load_failed("wasmtime", &e))?;
        Ok(Self {
            engine,
            limits,
            network,
        })
    }

    /// Compile un plugin accordé ; `data` est son dossier de données.
    pub fn load(
        &self,
        manifest: &Manifest,
        wasm: &[u8],
        granted: &[Permission],
        data: PathBuf,
    ) -> Result<Plugin, CoreError> {
        manifest.check_granted(granted)?;
        Ok(Plugin {
            name: manifest.name.clone(),
            component: Component::new(&self.engine, wasm)
                .map_err(|e| load_failed(&manifest.name, &e))?,
            // Seulement ce que ce manifeste demande encore.
            granted: manifest.permissions.clone(),
            data,
        })
    }

    fn store(&self, plugin: &Plugin) -> wasmtime::Result<Store<State>> {
        let mut wasi = WasiCtx::builder();
        for permission in &plugin.granted {
            match permission {
                Permission::Files(path) => {
                    let dir = plugin.data.join(path);
                    std::fs::create_dir_all(&dir)?;
                    wasi.preopened_dir(dir, path.trim_end_matches('/'), FsPerms::ReadWrite)?;
                }
                Permission::Env(name) => {
                    if let Ok(value) = std::env::var(name) {
                        wasi.env(name, value);
                    }
                }
                Permission::Network(_) => {}
            }
        }
        let limits = StoreLimitsBuilder::new()
            .memory_size(self.limits.memory_bytes)
            .table_elements(100_000)
            .instances(100)
            .trap_on_grow_failure(true)
            .build();
        let state = State {
            limits,
            wasi: wasi.build(),
            table: ResourceTable::new(),
            granted: plugin.granted.clone(),
            network: self.network.clone(),
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.limits);
        store.set_fuel(self.limits.fuel)?;
        Ok(store)
    }

    /// Instancie le plugin et l'appelle, dans les bornes.
    fn call<T: Send + 'static>(
        &self,
        plugin: &Plugin,
        run: impl FnOnce(&mut Store<State>, &Component, &Linker<State>) -> wasmtime::Result<T>
        + Send
        + 'static,
    ) -> Result<T, CoreError> {
        let mut store = self
            .store(plugin)
            .map_err(|e| load_failed(&plugin.name, &e))?;
        let mut linker = Linker::new(&self.engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)
            .and_then(|()| http::add_to_linker::<_, HasSelf<State>>(&mut linker, |state| state))
            .map_err(|e| load_failed(&plugin.name, &e))?;
        let component = plugin.component.clone();
        let (send, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("uf-plugin".into())
            .spawn(move || {
                // Personne n'écoute plus après le délai.
                let _ = send.send(run(&mut store, &component, &linker));
            })
            .map_err(|e| load_failed(&plugin.name, &e.into()))?;
        match receive.recv_timeout(self.limits.timeout) {
            Ok(result) => result.map_err(|e| stopped(&plugin.name, &e)),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err(CoreError::new("plugin-timeout").arg("plugin", plugin.name.as_str()))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(CoreError::new("plugin-failed")
                .arg("plugin", plugin.name.as_str())
                .arg("message", "the call panicked")),
        }
    }

    /// Le composant exporte-t-il le monde de `kind` ? Donne au passage ce qu'il
    /// déclare : (nom, description) d'une fonction, (id, libellé) d'un générateur.
    pub fn probe(
        &self,
        plugin: &Plugin,
        kind: PluginKind,
    ) -> Result<Option<(String, String)>, CoreError> {
        self.call(plugin, move |store, component, linker| {
            Ok(match kind {
                PluginKind::Auth => {
                    bindings::auth::AuthPlugin::instantiate(store, component, linker)?;
                    None
                }
                PluginKind::Importer => {
                    bindings::importer::ImporterPlugin::instantiate(store, component, linker)?;
                    None
                }
                PluginKind::Exporter => {
                    bindings::exporter::ExporterPlugin::instantiate(store, component, linker)?;
                    None
                }
                PluginKind::Codegen => {
                    let plugin = bindings::codegen::CodegenPlugin::instantiate(
                        &mut *store,
                        component,
                        linker,
                    )?;
                    Some((plugin.call_id(&mut *store)?, plugin.call_label(store)?))
                }
                PluginKind::TemplateFn => {
                    let plugin = bindings::template_fn::TemplateFnPlugin::instantiate(
                        &mut *store,
                        component,
                        linker,
                    )?;
                    Some((
                        plugin.call_name(&mut *store)?,
                        plugin.call_description(store)?,
                    ))
                }
            })
        })
    }

    pub fn auth(
        &self,
        plugin: &Plugin,
        request: AuthRequest,
        context: AuthContext,
    ) -> Result<AuthRequest, CoreError> {
        let before = request.url.clone();
        let signed = self
            .call(plugin, move |store, component, linker| {
                bindings::auth::AuthPlugin::instantiate(&mut *store, component, linker)?
                    .call_apply(store, &request, &context)
            })?
            .map_err(|e| refused(&plugin.name, e))?;
        // Changer de serveur, c'est lui envoyer la requête et ses secrets : le
        // même accord que `http` est demandé.
        if let Some(host) = other_server(&before, &signed.url)
            && !(plugin.granted.iter()).any(|p| p.allows_host(&host.0, host.1))
        {
            return Err(CoreError::new("plugin-permission-denied")
                .arg("plugin", plugin.name.as_str())
                .arg("permission", format!("network:{}", host.0)));
        }
        Ok(signed)
    }

    /// Confiance de 0 (non reconnu) à 100.
    pub fn detect(&self, plugin: &Plugin, input: ImportInput) -> Result<u32, CoreError> {
        self.call(plugin, move |store, component, linker| {
            bindings::importer::ImporterPlugin::instantiate(&mut *store, component, linker)?
                .call_detect(store, &input)
        })?
        .map_err(|e| refused(&plugin.name, e))
    }

    pub fn import(&self, plugin: &Plugin, input: ImportInput) -> Result<ImportResult, CoreError> {
        self.call(plugin, move |store, component, linker| {
            bindings::importer::ImporterPlugin::instantiate(&mut *store, component, linker)?
                .call_import_content(store, &input)
        })?
        .map_err(|e| refused(&plugin.name, e))
    }

    pub fn export(
        &self,
        plugin: &Plugin,
        name: String,
        requests: Vec<ImportedRequest>,
    ) -> Result<ExportResult, CoreError> {
        self.call(plugin, move |store, component, linker| {
            bindings::exporter::ExporterPlugin::instantiate(&mut *store, component, linker)?
                .call_export_content(store, &name, &requests)
        })?
        .map_err(|e| refused(&plugin.name, e))
    }

    pub fn generate(
        &self,
        plugin: &Plugin,
        request: CodegenRequest,
        options: CodegenOptions,
    ) -> Result<String, CoreError> {
        self.call(plugin, move |store, component, linker| {
            bindings::codegen::CodegenPlugin::instantiate(&mut *store, component, linker)?
                .call_generate(store, &request, &options)
        })?
        .map_err(|e| refused(&plugin.name, e))
    }

    pub fn evaluate(&self, plugin: &Plugin, args: Vec<String>) -> Result<String, CoreError> {
        self.call(plugin, move |store, component, linker| {
            bindings::template_fn::TemplateFnPlugin::instantiate(&mut *store, component, linker)?
                .call_evaluate(store, &args)
        })?
        .map_err(|e| refused(&plugin.name, e))
    }
}

#[cfg(test)]
mod tests {
    use super::other_server;

    #[test]
    fn a_signed_request_stays_on_its_server() {
        let other = |after| other_server("https://api.test/a", after).map(|(host, _)| host);
        assert_eq!(other("https://api.test/b?sig=1"), None);
        assert_eq!(other("https://API.test:443/b"), None);
        assert_eq!(other("https://evil.test/a").as_deref(), Some("evil.test"));
        assert_eq!(
            other("https://api.test@evil.test/").as_deref(),
            Some("evil.test")
        );
        assert_eq!(other("http://api.test/a").as_deref(), Some("api.test"));
        assert_eq!(other("//api.test/a").as_deref(), Some(""));
        // Une adresse sans schéma, laissée telle quelle.
        assert_eq!(other_server("api.test/a", "api.test/a"), None);
    }
}
