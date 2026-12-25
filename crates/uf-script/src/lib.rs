//! Scripts des requêtes (plan 26) : QuickJS sandboxé, API `pm.*` de Postman,
//! bibliothèques du sandbox et dialectes `insomnia`, `bru`, `jetbrains`.
//!
//! Chaque exécution a un contexte neuf ; un [`ScriptPool`] garde un runtime
//! QuickJS par thread. La seule sortie réseau est `pm.sendRequest`, déléguée à
//! l'hôte ([`ScriptHost`]).

mod pool;
mod sandbox;
mod types;

pub use pool::ScriptPool;
pub use types::*;

/// Vérifie la syntaxe d'un script sans l'exécuter (éditeur de scripts).
pub fn lint(code: &str, _dialect: Dialect) -> Vec<ScriptDiagnostic> {
    sandbox::lint(code)
}

/// Accès de l'hôte depuis un script : `pm.sendRequest` et `pm.require` local.
pub trait ScriptHost: Send + Sync {
    /// Envoie une requête de `pm.sendRequest` (moteur HTTP de l'application).
    fn send(&self, request: &SendRequest) -> Result<SendResponse, String>;
    /// Source d'une bibliothèque de la collection (`scripts/lib/<path>.js`).
    fn local_library(&self, path: &str) -> Option<String>;
    /// Cookies de la collection (`pm.cookies.jar()`) : `{op: "list" | "set" |
    /// "unset", url, header?, name?}`.
    fn cookies(&self, _call: &serde_json::Value) -> Result<serde_json::Value, String> {
        Err("pm.cookies.jar() is not available here".into())
    }
    /// Action de `uf.rt` sur la session temps réel qui a déclenché le script.
    fn realtime(&self, _call: &serde_json::Value) -> Result<serde_json::Value, String> {
        Err("uf.rt is not available here".into())
    }
}

/// Hôte sans réseau ni bibliothèque locale (tests, aperçu).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoHost;

impl ScriptHost for NoHost {
    fn send(&self, _request: &SendRequest) -> Result<SendResponse, String> {
        Err("pm.sendRequest is not available here".into())
    }

    fn local_library(&self, _path: &str) -> Option<String> {
        None
    }
}

/// Pile des threads qui exécutent des scripts (QuickJS en garde 4 Mo pour lui).
pub(crate) const STACK_SIZE: usize = 8 * 1024 * 1024;

/// Exécute un job hors pool, sur un thread dédié (pile suffisante) ; utile au
/// CLI et aux tests.
pub fn run_once(job: &ScriptJob, host: &std::sync::Arc<dyn ScriptHost>) -> ScriptResult {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("uf-script".into())
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, || sandbox::Sandbox::new().run(job, host));
        match worker.map(|handle| handle.join()) {
            Ok(Ok(result)) => result,
            _ => ScriptResult {
                errors: vec![ScriptFailure {
                    code: "script-error".into(),
                    message: "script worker unavailable".into(),
                    origin: String::new(),
                    source: None,
                    line: None,
                }],
                ..ScriptResult::default()
            },
        }
    })
}
