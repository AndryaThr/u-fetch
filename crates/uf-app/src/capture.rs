//! Proxy de capture (plan 61) : un seul par application. Le journal survit à
//! l'arrêt du proxy ; les échanges choisis passent par l'import HAR.

use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::Serialize;
use uf_app_macros::command;
use uf_core::CoreError;
use uf_core::import::ImportSummary;
use uf_proxy::{
    CaptureDetail, CapturePage, CaptureProxy, CaptureQuery, DEFAULT_MAX_BODY_MB, DEFAULT_PORT,
    Journal, MachineCa, Options,
};

use crate::{App, blocking, save_file};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
pub(crate) struct Capturing {
    running: Mutex<Option<CaptureProxy>>,
    /// Créé au premier démarrage.
    journal: OnceLock<Journal>,
}

impl Capturing {
    fn running(&self) -> MutexGuard<'_, Option<CaptureProxy>> {
        self.running
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// À la fermeture de l'application : rien de la capture ne reste sur le disque.
    pub(crate) fn erase(&self) {
        drop(self.running().take());
        if let Some(journal) = self.journal.get() {
            journal.erase();
        }
    }

    fn journal(&self) -> Result<&Journal, CoreError> {
        self.journal
            .get()
            .ok_or_else(|| CoreError::new("proxy-capture-unknown"))
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureStatus {
    /// Adresse à donner au navigateur ; absente si le proxy est arrêté.
    pub url: Option<String>,
    /// Le système fait confiance à l'autorité de cette machine.
    pub ca_installed: bool,
}

fn authority(app: &App) -> Result<MachineCa, CoreError> {
    MachineCa::load_or_create(app.state::<crate::AppSecrets>().store.as_ref())
}

fn status(app: &App) -> CaptureStatus {
    let ca = MachineCa::load(app.state::<crate::AppSecrets>().store.as_ref());
    CaptureStatus {
        url: app
            .state::<Capturing>()
            .running()
            .as_ref()
            .map(CaptureProxy::url),
        ca_installed: ca.is_some_and(|ca| ca.is_installed()),
    }
}

/// Options tirées des paramètres ; les autorités ajoutées pour les requêtes
/// valent aussi pour les serveurs capturés.
fn options(app: &App) -> Result<Options, CoreError> {
    let settings = app.state::<crate::Settings>().store.resolve().settings;
    let section = settings.capture_proxy.as_ref();
    let extra_roots = settings
        .ca_certificates
        .iter()
        .map(|certificate| {
            std::fs::read(&certificate.path).map_err(|e| {
                CoreError::new("io")
                    .arg("path", certificate.path.as_str())
                    .arg("message", e.to_string())
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Options {
        port: section
            .and_then(|s| s.port)
            .and_then(|port| u16::try_from(port).ok())
            .unwrap_or(DEFAULT_PORT),
        ignore_hosts: section.map(|s| s.ignore_hosts.clone()).unwrap_or_default(),
        max_body_bytes: u64::from(
            section
                .and_then(|s| s.max_body_mb)
                .unwrap_or(DEFAULT_MAX_BODY_MB),
        ) << 20,
        extra_roots,
    })
}

#[command]
pub(crate) async fn capture_status(app: App) -> Result<CaptureStatus, CoreError> {
    blocking(move || Ok(status(&app))).await
}

/// Démarre le proxy avec les paramètres actuels ; sans effet s'il tourne déjà.
#[command]
pub(crate) async fn capture_start(app: App) -> Result<CaptureStatus, CoreError> {
    blocking(move || {
        {
            let state = app.state::<Capturing>();
            // Verrou gardé : deux démarrages simultanés n'en laissent qu'un.
            let mut running = state.running();
            if running.is_none() {
                let journal = match state.journal.get() {
                    Some(journal) => journal.clone(),
                    None => {
                        let journal = Journal::new()?;
                        state.journal.get_or_init(|| journal).clone()
                    }
                };
                *running = Some(CaptureProxy::start(
                    options(&app)?,
                    &authority(&app)?,
                    journal,
                )?);
            }
        }
        Ok(status(&app))
    })
    .await
}

/// Arrête le proxy ; les échanges capturés restent.
#[command]
pub(crate) async fn capture_stop(app: App) -> Result<CaptureStatus, CoreError> {
    blocking(move || {
        let running = app.state::<Capturing>().running().take();
        drop(running);
        Ok(status(&app))
    })
    .await
}

/// Échanges retenus par `query` ; `None` si rien n'a changé depuis `known`, ou si
/// rien n'a encore été capturé.
#[command]
pub(crate) fn capture_list(
    app: App,
    query: CaptureQuery,
    known: Option<u32>,
) -> Option<CapturePage> {
    let state = app.state::<Capturing>();
    state.journal.get()?.captures(&query, known)
}

#[command]
pub(crate) async fn capture_detail(app: App, id: u32) -> Result<CaptureDetail, CoreError> {
    blocking(move || app.state::<Capturing>().journal()?.detail(id)).await
}

#[command]
pub(crate) async fn capture_clear(app: App) -> Result<(), CoreError> {
    blocking(move || {
        if let Some(journal) = app.state::<Capturing>().journal.get() {
            journal.clear();
        }
        Ok(())
    })
    .await
}

/// Aperçu de l'import des échanges choisis ; `import_apply` l'écrit.
#[command]
pub(crate) async fn capture_import(app: App, ids: Vec<u32>) -> Result<ImportSummary, CoreError> {
    blocking(move || {
        let har = app
            .state::<Capturing>()
            .journal()?
            .har_to_import(&ids, VERSION)?;
        crate::import_preview(&app, uf_core::convert::Input::new("capture.har", har))
    })
    .await
}

/// Enregistre un texte là où l'utilisateur le demande ; faux s'il annule.
fn save(app: &App, name: &str, text: &str) -> Result<bool, CoreError> {
    save_file(app, name, text)
}

/// Enregistre les échanges choisis en HAR 1.2, tels quels : identifiants compris.
#[command]
pub(crate) async fn capture_export(app: App, ids: Vec<u32>) -> Result<bool, CoreError> {
    blocking(move || {
        let har = app.state::<Capturing>().journal()?.har(&ids, VERSION)?;
        save(&app, "capture.har", &har)
    })
    .await
}

/// Enregistre le certificat de l'autorité, sans sa clé, pour l'ajouter ailleurs.
#[command]
pub(crate) async fn capture_ca_save(app: App) -> Result<bool, CoreError> {
    blocking(move || {
        let ca = authority(&app)?;
        save(&app, "u-fetch-proxy-ca.crt", ca.certificate_pem())
    })
    .await
}

/// Ajoute l'autorité au magasin du système, sur action explicite seulement.
#[command]
pub(crate) async fn capture_ca_install(app: App) -> Result<CaptureStatus, CoreError> {
    blocking(move || {
        authority(&app)?.install()?;
        Ok(status(&app))
    })
    .await
}

#[command]
pub(crate) async fn capture_ca_uninstall(app: App) -> Result<CaptureStatus, CoreError> {
    blocking(move || {
        authority(&app)?.uninstall()?;
        Ok(status(&app))
    })
    .await
}
