//! Fichiers échangés avec la page : ce qu'elle choisit, ce qu'elle enregistre.
//! La page ne nomme jamais un chemin, seulement un identifiant donné ici.

use std::collections::HashMap;
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt as _;
use serde::Deserialize;
use tokio::io::AsyncWriteExt as _;
use tokio_util::io::ReaderStream;
use uf_app::page::{self, Files as _};

use crate::Shared;

/// Dossier temporaire, effacé avec l'agent.
pub struct Files {
    dir: tempfile::TempDir,
    next: AtomicU64,
    known: Mutex<HashMap<String, PathBuf>>,
}

impl Files {
    pub fn new() -> std::io::Result<Self> {
        Ok(Self {
            dir: tempfile::Builder::new()
                .prefix("u-fetch-agent-")
                .tempdir()?,
            next: AtomicU64::new(1),
            known: Mutex::default(),
        })
    }

    fn known(&self) -> MutexGuard<'_, HashMap<String, PathBuf>> {
        self.known
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl page::Files for Files {
    fn place(&self, name: &str) -> std::io::Result<(String, PathBuf)> {
        let id = self.next.fetch_add(1, Ordering::Relaxed).to_string();
        let dir = self.dir.path().join(&id);
        std::fs::create_dir_all(&dir)?;
        Ok((id, dir.join(page::safe_name(name))))
    }

    fn publish(&self, id: &str, path: &FsPath) {
        self.known().insert(id.to_owned(), path.to_owned());
    }

    /// Retiré de la liste : un identifiant ne sert qu'une fois.
    fn take(&self, id: &str) -> Option<PathBuf> {
        self.known().remove(id)
    }
}

#[derive(Deserialize)]
pub struct Upload {
    name: String,
}

/// Reçoit un fichier choisi dans la page ; rend son identifiant.
pub async fn upload(
    State(shared): State<Arc<Shared>>,
    Query(upload): Query<Upload>,
    body: Body,
) -> Response {
    let Ok((id, path)) = shared.files.place(&upload.name) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if write(&path, body).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    shared.files.publish(&id, &path);
    id.into_response()
}

async fn write(path: &FsPath, body: Body) -> std::io::Result<()> {
    let mut file = tokio::fs::File::create(path).await?;
    let mut chunks = body.into_data_stream();
    while let Some(chunk) = chunks.next().await {
        file.write_all(&chunk.map_err(std::io::Error::other)?)
            .await?;
    }
    file.flush().await
}

/// Donne à la page le fichier que l'utilisateur a demandé d'enregistrer.
pub async fn download(State(shared): State<Arc<Shared>>, Path(id): Path<String>) -> Response {
    let Some(path) = shared.files.take(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::File::open(&path).await {
        Ok(file) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            Body::from_stream(ReaderStream::new(file)),
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
