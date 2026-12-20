//! Spike QuickJS (rquickjs) : contexte neuf par exécution, bibliothèques du
//! sandbox Postman (chai, lodash) précompilées en bytecode, timeout et limite mémoire.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rquickjs::{Context, Ctx, Module, Runtime, WriteOptions};

/// Les bibliothèques sont des bundles UMD : on les enveloppe en module ES qui
/// expose `module.exports` en export par défaut.
fn as_module(source: &str) -> String {
    format!(
        "const module = {{ exports: {{}} }}; const exports = module.exports;\n\
         (function () {{\n{source}\n}}).call(globalThis);\n\
         export default module.exports;\n"
    )
}

/// Sources des bibliothèques, lues depuis `node_modules` (dépendances de dev du dépôt).
pub fn library_sources() -> std::io::Result<Vec<(&'static str, String)>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../node_modules");
    let read = |p: &str| std::fs::read_to_string(root.join(p));
    Ok(vec![
        ("chai", read("chai/chai.js")?),
        ("lodash", read("lodash/lodash.min.js")?),
    ])
}

/// Bytecode précompilé (une fois, au build dans la version finale).
#[derive(Debug, Clone)]
pub struct Bytecode(pub Vec<(&'static str, Vec<u8>)>);

pub fn compile(sources: &[(&'static str, String)]) -> rquickjs::Result<Bytecode> {
    let rt = Runtime::new()?;
    let ctx = Context::full(&rt)?;
    ctx.with(|ctx| {
        let modules = sources
            .iter()
            .map(|(name, source)| {
                let module = Module::declare(ctx.clone(), *name, as_module(source))?;
                Ok((*name, module.write(WriteOptions::default())?))
            })
            .collect::<rquickjs::Result<_>>()?;
        Ok(Bytecode(modules))
    })
}

/// Runtime d'un worker : limite mémoire et échéance vérifiée par le handler d'interruption.
pub struct Sandbox {
    pub runtime: Runtime,
    deadline: std::sync::Arc<std::sync::Mutex<Option<Instant>>>,
}

impl std::fmt::Debug for Sandbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sandbox").finish_non_exhaustive()
    }
}

impl Sandbox {
    pub fn new(memory_limit: usize) -> rquickjs::Result<Self> {
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(memory_limit);
        let deadline = std::sync::Arc::new(std::sync::Mutex::new(None::<Instant>));
        let check = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            check.lock().unwrap().is_some_and(|d| Instant::now() >= d)
        })));
        Ok(Self { runtime, deadline })
    }

    /// Contexte neuf (aucun état partagé entre deux exécutions).
    pub fn context(&self) -> rquickjs::Result<Context> {
        Context::full(&self.runtime)
    }

    /// Exécute `f` avec une échéance.
    pub fn run<R>(&self, timeout: Duration, f: impl FnOnce() -> R) -> R {
        *self.deadline.lock().unwrap() = Some(Instant::now() + timeout);
        let result = f();
        *self.deadline.lock().unwrap() = None;
        result
    }
}

/// Charge le bytecode dans le contexte et expose chaque bibliothèque en global.
pub fn load(ctx: &Ctx<'_>, bytecode: &Bytecode) -> rquickjs::Result<()> {
    for (name, bytes) in &bytecode.0 {
        // SAFETY: bytecode produit par `compile` avec la même version de QuickJS,
        // jamais issu de l'utilisateur.
        #[allow(unsafe_code)]
        let module = unsafe { Module::load(ctx.clone(), bytes)? };
        let (module, promise) = module.eval()?;
        promise.finish::<()>()?;
        let exports: rquickjs::Value = module.get("default")?;
        ctx.globals().set(*name, exports)?;
    }
    Ok(())
}

/// Chemin des sources, pour les messages d'erreur.
pub fn node_modules() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../node_modules")
}
