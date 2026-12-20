//! Spike du plan 02 : gros bodies lus par plages via le protocole `uf://`, et
//! flux d'événements par `Channel`. Compilé seulement avec la feature `spike`.

use std::collections::HashMap;
use std::io::Write;
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;
use tauri::http::{Request, Response, StatusCode};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime, State, UriSchemeContext, UriSchemeResponder};
use uf_core::body::LineIndex;

#[derive(Default)]
pub struct Bodies(Mutex<HashMap<u32, LineIndex>>);

#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SpikeBody {
    pub id: u32,
    pub bytes: f64,
    pub lines: f64,
    pub generate_ms: f64,
    pub index_ms: f64,
    pub index_bytes: f64,
}

/// Génère un JSON reformaté de `items` éléments (~200 o chacun) et l'indexe.
#[tauri::command]
pub fn spike_generate_body(items: u32, bodies: State<'_, Bodies>) -> Result<SpikeBody, String> {
    let start = Instant::now();
    let path = std::env::temp_dir().join(format!("uf-spike-body-{items}.json"));
    if !path.exists() {
        let mut out = std::io::BufWriter::with_capacity(
            1 << 20,
            std::fs::File::create(&path).map_err(|e| e.to_string())?,
        );
        writeln!(out, "[").map_err(|e| e.to_string())?;
        for i in 0..items {
            let comma = if i + 1 < items { "," } else { "" };
            write!(
                out,
                "  {{\n    \"id\": {i},\n    \"name\": \"Item {i}\",\n    \"price\": {}.{:02},\n    \"tags\": [\"alpha\", \"beta\"],\n    \"active\": {}\n  }}{comma}\n",
                i % 997,
                i % 100,
                i % 2 == 0
            )
            .map_err(|e| e.to_string())?;
        }
        writeln!(out, "]").map_err(|e| e.to_string())?;
    }
    let generate_ms = start.elapsed().as_secs_f64() * 1000.0;
    let start = Instant::now();
    let index = LineIndex::build(&path).map_err(|e| e.to_string())?;
    let index_ms = start.elapsed().as_secs_f64() * 1000.0;
    let mut map = bodies.0.lock().unwrap();
    let id = map.len() as u32 + 1;
    let body = SpikeBody {
        id,
        bytes: index.bytes() as f64,
        lines: index.lines() as f64,
        generate_ms,
        index_ms,
        index_bytes: index.memory() as f64,
    };
    map.insert(id, index);
    Ok(body)
}

/// Pousse `count` événements numérotés sur le Channel.
#[tauri::command]
pub fn spike_stream(count: u32, on_event: Channel<u32>) -> Result<(), String> {
    for i in 0..count {
        on_event.send(i).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// RSS du process lui-même et cumulée avec ses descendants (webview), en octets.
fn tree_rss() -> (u64, u64) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else {
        return (0, 0);
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let root = sysinfo::get_current_pid().expect("pid");
    let own = sys.process(root).map_or(0, |p| p.memory());
    let mut tree = vec![root];
    let mut total = 0;
    while let Some(pid) = tree.pop() {
        if let Some(p) = sys.process(pid) {
            total += p.memory();
        }
        tree.extend(
            sys.processes()
                .iter()
                .filter(|(_, p)| p.parent() == Some(pid))
                .map(|(c, _)| *c),
        );
    }
    (own, total)
}

#[tauri::command]
pub fn spike_rss() -> (f64, f64) {
    let (own, total) = tree_rss();
    (own as f64, total as f64)
}

/// Affiche le rapport du spike sur stdout et quitte.
#[tauri::command]
pub fn spike_report<R: Runtime>(app: AppHandle<R>, report: String) {
    println!("SPIKE_REPORT {report}");
    app.exit(0);
}

fn respond(responder: UriSchemeResponder, status: StatusCode, mime: &str, body: Vec<u8>) {
    let response = Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "no-store")
        .body(body)
        .expect("réponse valide");
    responder.respond(response);
}

/// `uf://localhost/lines/{id}?start=&count=` → lignes en JSON ;
/// `uf://localhost/bytes/{id}?offset=&len=` → octets bruts (lecture par plage).
/// Ne sert que des identifiants connus, jamais un chemin.
pub fn protocol<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    std::thread::spawn(move || {
        let uri = request.uri();
        let query: HashMap<String, u64> = uri
            .query()
            .unwrap_or("")
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .filter_map(|(k, v)| Some((k.to_owned(), v.parse().ok()?)))
            .collect();
        let mut parts = uri.path().trim_start_matches('/').split('/');
        let (kind, id) = (
            parts.next(),
            parts.next().and_then(|s| s.parse::<u32>().ok()),
        );
        let bodies = app.state::<Bodies>();
        let index = id.and_then(|id| bodies.0.lock().unwrap().get(&id).cloned());
        let Some(index) = index else {
            return respond(
                responder,
                StatusCode::NOT_FOUND,
                "text/plain",
                b"inconnu".to_vec(),
            );
        };
        match kind {
            Some("lines") => {
                let start = query.get("start").copied().unwrap_or(0);
                let count = query.get("count").copied().unwrap_or(100).min(10_000);
                match index.read(start, count) {
                    Ok(lines) => respond(
                        responder,
                        StatusCode::OK,
                        "application/json",
                        serde_json::to_vec(&lines).unwrap(),
                    ),
                    Err(e) => respond(
                        responder,
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "text/plain",
                        e.to_string().into_bytes(),
                    ),
                }
            }
            Some("bytes") => {
                use std::io::{Read, Seek, SeekFrom};
                let offset = query.get("offset").copied().unwrap_or(0);
                let len = query.get("len").copied().unwrap_or(65536).min(16 << 20);
                let read = || -> std::io::Result<Vec<u8>> {
                    let mut file = std::fs::File::open(index_path(&index))?;
                    file.seek(SeekFrom::Start(offset))?;
                    let mut buf = Vec::new();
                    file.take(len).read_to_end(&mut buf)?;
                    Ok(buf)
                };
                match read() {
                    Ok(buf) => respond(responder, StatusCode::OK, "application/octet-stream", buf),
                    Err(e) => respond(
                        responder,
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "text/plain",
                        e.to_string().into_bytes(),
                    ),
                }
            }
            _ => respond(
                responder,
                StatusCode::NOT_FOUND,
                "text/plain",
                b"route inconnue".to_vec(),
            ),
        }
    });
}

fn index_path(index: &LineIndex) -> std::path::PathBuf {
    index.path().to_path_buf()
}
