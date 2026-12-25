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

    /// Emplacement d'un nouveau fichier `name`, seul dans son dossier.
    pub fn place(&self, name: &str) -> std::io::Result<(String, PathBuf)> {
        let id = self.next.fetch_add(1, Ordering::Relaxed).to_string();
        let dir = self.dir.path().join(&id);
        std::fs::create_dir_all(&dir)?;
        Ok((id, dir.join(safe_name(name))))
    }

    pub fn publish(&self, id: String, path: PathBuf) {
        self.known().insert(id, path);
    }

    /// Le fichier `id`, retiré de la liste : il ne sert qu'une fois.
    pub fn take(&self, id: &str) -> Option<PathBuf> {
        self.known().remove(id)
    }
}

/// Dernier composant du nom, sans caractère interdit sous Windows.
fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let clean = clean.trim_matches(['.', ' ']);
    if clean.is_empty() {
        "file".to_owned()
    } else {
        clean.to_owned()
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
    shared.files.publish(id.clone(), path);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_never_leaves_its_folder() {
        for (given, kept) in [
            ("a.json", "a.json"),
            ("../../etc/passwd", "passwd"),
            ("C:\\Windows\\x.txt", "x.txt"),
            ("..", "file"),
            ("a:b?.txt", "a_b_.txt"),
        ] {
            assert_eq!(safe_name(given), kept);
        }
    }
}
