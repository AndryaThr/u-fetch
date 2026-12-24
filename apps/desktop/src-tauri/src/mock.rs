//! Serveur de mock local (plan 55) : un seul serveur à la fois dans l'app.

use std::sync::Mutex;

use uf_core::CoreError;
use uf_mock::{MockInfo, MockRequest, MockServer, Options, Running};

/// Le serveur de mock en marche, s'il y en a un.
#[derive(Default)]
pub struct MockServerState {
    running: Mutex<Option<Running>>,
}

impl MockServerState {
    fn take(&self) -> Option<Running> {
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
) -> Result<MockInfo, CoreError> {
    use tauri::Manager;
    let previous = app.state::<MockServerState>().take();
    if let Some(mut previous) = previous {
        crate::blocking(move || {
            previous.stop();
            Ok(())
        })
        .await?;
    }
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
    let running = crate::blocking(move || MockServer::load(&tree, options)?.start()).await?;
    let info = running.info();
    if let Ok(mut slot) = app.state::<MockServerState>().running.lock() {
        *slot = Some(running);
    }
    Ok(info)
}

/// Arrête le mock en marche, sans effet s'il n'y en a pas.
#[tauri::command]
pub async fn mock_stop(app: tauri::AppHandle) -> Result<(), CoreError> {
    use tauri::Manager;
    let running = app.state::<MockServerState>().take();
    if let Some(mut running) = running {
        crate::blocking(move || {
            running.stop();
            Ok(())
        })
        .await?;
    }
    Ok(())
}

/// État du mock, `None` s'il est arrêté.
#[tauri::command]
pub fn mock_info(app: tauri::AppHandle) -> Option<MockInfo> {
    use tauri::Manager;
    let state = app.state::<MockServerState>();
    let guard = state
        .running
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().map(|running| running.info())
}

/// Journal des requêtes reçues, le plus récent d'abord.
#[tauri::command]
pub fn mock_requests(app: tauri::AppHandle, limit: Option<u32>) -> Vec<MockRequest> {
    use tauri::Manager;
    let state = app.state::<MockServerState>();
    let guard = state
        .running
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .as_ref()
        .map(|running| running.requests(limit.unwrap_or(100) as usize))
        .unwrap_or_default()
}
