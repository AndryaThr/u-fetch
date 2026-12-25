//! Le cœur d'u-fetch dans un navigateur (plan 66) : les commandes du bureau,
//! appelées par la page avec les messages d'`uf_app::page`.
//!
//! Le module tourne dans des workers qui partagent sa mémoire. Celui qui l'a
//! démarré garde sa boucle d'événements : la page et le réseau (`uf_exec::web`)
//! lui parlent par les exports `uf_*`, qui rendent la main aussitôt. Threads et
//! fichiers viennent de l'hôte JavaScript (`apps/web/src/core/`).
#![cfg(target_os = "wasi")]
#![allow(unsafe_code)]

mod git;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::json;
use tokio::runtime::{Builder, Handle};
use uf_app::App;
use uf_app::page::{Files, Nobody, Session, safe_name};
use uf_core::vault::{Ask, Vault};

#[link(wasm_import_module = "uf")]
unsafe extern "C" {
    /// Message JSON pour la page, copié avant le retour.
    fn message(text: *const u8, len: usize);
    /// Extrait demandé par `uf_read_body` ; `size` : taille du body entier.
    fn body(id: u32, found: u32, size: f64, data: *const u8, len: usize);
}

/// Opérations bloquantes à la fois : chacune occupe un worker.
const BLOCKING: usize = 8;
/// Un worker au repos coûte moins qu'un nouveau à démarrer.
const KEEP_ALIVE: Duration = Duration::from_secs(120);

struct Core {
    app: App,
    session: Session,
    runtime: Handle,
}

static CORE: OnceLock<Core> = OnceLock::new();

/// Fichiers déposés par la page dans `/tmp`, désignés par leur chemin.
struct Exchange(AtomicU64);

impl Files for Exchange {
    fn take(&self, id: &str) -> Option<PathBuf> {
        Some(id.into())
    }

    fn place(&self, name: &str) -> std::io::Result<(String, PathBuf)> {
        let id = self.0.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(format!("/tmp/save/{id}"));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(safe_name(name));
        Ok((path.display().to_string(), path))
    }

    fn publish(&self, _id: &str, _path: &Path) {}
}

/// Demande à la page la phrase de passe du coffre.
fn passphrase(ask: Ask) -> Option<String> {
    let (create, refused) = match ask {
        Ask::Create => (true, false),
        Ask::Unlock { refused } => (false, refused),
    };
    let question = json!({ "kind": "passphrase", "create": create, "refused": refused });
    question_page(question)?.as_str().map(str::to_owned)
}

/// Pose une question à la page ; `None` : l'utilisateur renonce.
fn question_page(question: serde_json::Value) -> Option<serde_json::Value> {
    CORE.get()?.session.ask(question)
}

/// Démarre le cœur ; à appeler une fois, avant `uf_message`.
#[unsafe(no_mangle)]
extern "C" fn uf_start() {
    let runtime = Builder::new_current_thread()
        .enable_time()
        .max_blocking_threads(BLOCKING)
        .thread_keep_alive(KEEP_ALIVE)
        .build()
        .expect("runtime");
    let handle = runtime.handle().clone();
    std::thread::spawn(move || runtime.block_on(std::future::pending::<()>()));
    let vault = Arc::new(Vault::new(
        uf_core::paths::data_dir().join("vault.json"),
        Box::new(passphrase),
    ));
    uf_core::git::set_web(Arc::new(git::Remote::new(vault.clone(), question_page)));
    let app = uf_app::start_with(Arc::new(Nobody), vault);
    let session = Session::new(
        &app,
        Arc::new(uf_app::commands()),
        Arc::new(Exchange(AtomicU64::new(1))),
        Arc::new(|text| {
            // SAFETY : l'hôte copie le texte avant de rendre la main.
            unsafe { message(text.as_ptr(), text.len()) }
            true
        }),
    );
    let _ = CORE.set(Core {
        app,
        session,
        runtime: handle,
    });
}

/// Message de la page, dans un bloc de `uf_alloc`.
#[unsafe(no_mangle)]
extern "C" fn uf_message(text: *mut u8, len: usize) {
    // SAFETY : l'hôte rend un bloc de `uf_alloc`, une seule fois.
    let text = unsafe { uf_core::exec::web::take(text, len) };
    if let (Some(core), Ok(text)) = (CORE.get(), std::str::from_utf8(&text)) {
        let _runtime = core.runtime.enter();
        core.session.receive(text);
    }
}

/// Lit un extrait d'une réponse ([`uf_app::read_body`]) ; `target` : chemin et
/// requête, dans un bloc de `uf_alloc`. La réponse passe par l'import `body`.
#[unsafe(no_mangle)]
extern "C" fn uf_read_body(id: u32, target: *mut u8, len: usize) {
    // SAFETY : l'hôte rend un bloc de `uf_alloc`, une seule fois.
    let target = unsafe { uf_core::exec::web::take(target, len) };
    let Some(core) = CORE.get() else { return };
    core.runtime.spawn_blocking(move || {
        let target = String::from_utf8_lossy(&target);
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        let chunk = uf_app::read_body(&core.app, path, query).ok().flatten();
        let bytes = chunk.as_ref().map_or(&[][..], |chunk| &chunk.bytes);
        let size = chunk.as_ref().and_then(|chunk| chunk.size);
        let size = size.unwrap_or(bytes.len() as u64) as f64;
        // SAFETY : l'hôte copie les octets avant de rendre la main.
        unsafe {
            body(
                id,
                u32::from(chunk.is_some()),
                size,
                bytes.as_ptr(),
                bytes.len(),
            )
        }
    });
}
