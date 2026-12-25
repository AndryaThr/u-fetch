//! Body écrit par nous (HTTP/3, navigateur) : libcurl compose le sien.

use std::fs::File;
use std::time::Instant;

use bytes::Bytes;
use uf_model::CoreError;

use crate::http::{PartValue, RequestBody, body_file_error};

/// Morceau d'un body à envoyer.
pub(crate) enum Piece {
    Bytes(Bytes),
    File(
        File,
        /// Taille, annoncée par HTTP/3.
        #[cfg_attr(target_os = "wasi", expect(dead_code))]
        u64,
    ),
}

/// Body en morceaux, et le `Content-Type` qu'il impose.
pub(crate) fn pieces(body: &RequestBody) -> Result<(Vec<Piece>, Option<String>), CoreError> {
    let open = |path: &std::path::Path| {
        let failed = |e: std::io::Error| body_file_error(path, &e);
        let file = File::open(path).map_err(failed)?;
        let len = file.metadata().map_err(failed)?.len();
        Ok(Piece::File(file, len))
    };
    let parts = match body {
        RequestBody::None => return Ok((Vec::new(), None)),
        RequestBody::Bytes(bytes) => {
            return Ok((vec![Piece::Bytes(bytes.clone().into())], None));
        }
        RequestBody::File(path) => return Ok((vec![open(path)?], None)),
        RequestBody::Form(parts) => parts,
    };
    let boundary = boundary();
    let quote = |text: &str| {
        text.replace('"', "%22")
            .replace('\r', "%0D")
            .replace('\n', "%0A")
    };
    let mut out = Vec::new();
    for part in parts {
        let mut head = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"",
            quote(&part.name)
        );
        let (content, default) = match &part.value {
            PartValue::Text(text) => (Piece::Bytes(text.clone().into_bytes().into()), None),
            PartValue::File(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                head.push_str(&format!("; filename=\"{}\"", quote(&name)));
                (open(path)?, Some("application/octet-stream"))
            }
        };
        if let Some(kind) = part.content_type.as_deref().or(default) {
            head.push_str(&format!("\r\nContent-Type: {kind}"));
        }
        head.push_str("\r\n\r\n");
        out.push(Piece::Bytes(head.into()));
        out.push(content);
        out.push(Piece::Bytes(Bytes::from_static(b"\r\n")));
    }
    out.push(Piece::Bytes(format!("--{boundary}--\r\n").into()));
    Ok((
        out,
        Some(format!("multipart/form-data; boundary={boundary}")),
    ))
}

fn boundary() -> String {
    use std::hash::{BuildHasher, RandomState};
    let random = || RandomState::new().hash_one(Instant::now());
    format!("----ufetch{:016x}{:016x}", random(), random())
}
