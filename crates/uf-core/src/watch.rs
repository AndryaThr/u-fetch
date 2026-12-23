//! Surveillance du disque avec regroupement : une rafale d'événements (écriture
//! atomique, `git checkout` de milliers de fichiers) devient un seul lot.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use notify::{RecursiveMode, Watcher as _};

pub use notify::RecommendedWatcher as Watcher;

/// Silence qui clôt un lot.
pub const DEBOUNCE: Duration = Duration::from_millis(50);

/// Surveille `dir` et appelle `on_batch` avec les chemins touchés, après
/// [`DEBOUNCE`] sans nouvel événement. `keep` filtre les chemins. Un
/// débordement du système (événement sans chemin) donne un lot vide : tout
/// relire. Garder la valeur renvoyée : la surveillance s'arrête avec elle.
pub fn watch(
    dir: &Path,
    recursive: bool,
    keep: impl Fn(&Path) -> bool + Send + 'static,
    on_batch: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> notify::Result<Watcher> {
    watch_with(dir, recursive, DEBOUNCE, keep, on_batch)
}

/// Comme [`watch`], avec un silence de regroupement propre (mode watch, plan
/// 40) : les premiers événements d'une rafale attendent `debounce` avant
/// d'être livrés.
pub fn watch_with(
    dir: &Path,
    recursive: bool,
    debounce: Duration,
    keep: impl Fn(&Path) -> bool + Send + 'static,
    on_batch: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> notify::Result<Watcher> {
    std::fs::create_dir_all(dir).map_err(notify::Error::io)?;
    let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let paths = match event {
            Ok(event) if event.need_rescan() || event.paths.is_empty() => Vec::new(),
            Ok(event) => {
                let kept: Vec<PathBuf> = event.paths.into_iter().filter(|p| keep(p)).collect();
                if kept.is_empty() {
                    return;
                }
                kept
            }
            Err(_) => Vec::new(),
        };
        let _ = tx.send(paths);
    })?;
    let mode = if recursive {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    watcher.watch(dir, mode)?;
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut rescan = first.is_empty();
            let mut batch: BTreeSet<PathBuf> = first.into_iter().collect();
            while let Ok(more) = rx.recv_timeout(debounce) {
                rescan |= more.is_empty();
                batch.extend(more);
            }
            on_batch(if rescan {
                Vec::new()
            } else {
                batch.into_iter().collect()
            });
        }
    });
    Ok(watcher)
}
