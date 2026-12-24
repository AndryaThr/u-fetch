//! Serveur de mock local (plan 55) : un seul serveur à la fois dans l'app.

use std::sync::Mutex;

use uf_core::CoreError;
use uf_mock::{MockInfo, MockRequest, MockServer, Options, Running};

/// Serveur en marche et la collection qu'il sert.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MockStatus {
    pub collection_id: String,
    pub info: MockInfo,
}

/// Le serveur de mock en marche, s'il y en a un.
#[derive(Default)]
pub struct MockServerState {
    /// Collection servie et son serveur.
    running: Mutex<Option<(String, Running)>>,
}

impl MockServerState {
    fn take(&self) -> Option<(String, Running)> {
        self.running
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

/// Démarre le mock de `collection_id` ; un serveur déjà lancé est arrêté.
#[tauri::command]
pub async fn mock_start(
    app: tauri::AppHandle,
    collection_id: String,
    port: Option<u16>,
    host: Option<String>,
    record: Option<String>,
) -> Result<MockStatus, CoreError> {
    use tauri::Manager;
    let (tree, _) = {
        let app = app.clone();
        let id = collection_id.clone();
        crate::blocking(move || crate::open_tree(&app, &id, None)).await?
    };
    let options = Options {
        host: host.unwrap_or_else(|| uf_mock::DEFAULT_HOST.to_owned()),
        port: port.unwrap_or(uf_mock::DEFAULT_PORT),
        record: record.filter(|url| !url.trim().is_empty()),
        ..Options::default()
    };
    let handle = app.clone();
    crate::blocking(move || {
        // Une collection illisible laisse le serveur précédent en marche.
        let server = MockServer::load(&tree, options)?;
        let state = handle.state::<MockServerState>();
        // Verrou gardé : deux démarrages simultanés n'en laissent qu'un.
        let mut slot = state
            .running
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, mut previous)) = slot.take() {
            previous.stop();
        }
        let running = server.start()?;
        let info = running.info();
        *slot = Some((collection_id.clone(), running));
        Ok(MockStatus {
            collection_id,
            info,
        })
    })
    .await
}

/// Arrête le mock en marche, sans effet s'il n'y en a pas.
#[tauri::command]
pub async fn mock_stop(app: tauri::AppHandle) -> Result<(), CoreError> {
    use tauri::Manager;
    let running = app.state::<MockServerState>().take();
    if let Some((_, mut running)) = running {
        crate::blocking(move || {
            running.stop();
            Ok(())
        })
        .await?;
    }
    Ok(())
}

/// État du mock, `None` s'il est arrêté.
#[tauri::command(async)]
pub fn mock_info(app: tauri::AppHandle) -> Option<MockStatus> {
    use tauri::Manager;
    let state = app.state::<MockServerState>();
    let guard = state
        .running
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().map(|(collection_id, running)| MockStatus {
        collection_id: collection_id.clone(),
        info: running.info(),
    })
}

/// Journal des requêtes reçues, le plus récent d'abord.
#[tauri::command(async)]
pub fn mock_requests(app: tauri::AppHandle, limit: Option<u32>) -> Vec<MockRequest> {
    use tauri::Manager;
    let state = app.state::<MockServerState>();
    let guard = state
        .running
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .as_ref()
        .map(|(_, running)| running.requests(limit.unwrap_or(100) as usize))
        .unwrap_or_default()
}
