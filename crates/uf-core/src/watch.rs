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
            // inotify signale aussi les lectures : relire après un changement
            // relancerait la surveillance sans fin.
            Ok(event) if event.kind.is_access() => return,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_a_watched_file_is_not_a_change() {
        let dir = std::env::temp_dir().join(format!("uf-watch-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.yaml");
        std::fs::write(&file, "a").unwrap();
        let (tx, rx) = mpsc::channel();
        let read = file.clone();
        let _watcher = watch(
            &dir,
            true,
            |_| true,
            move |batch| {
                // Comme l'arbre : chaque lot relit les fichiers.
                let _ = std::fs::read(&read);
                let _ = tx.send(batch);
            },
        )
        .unwrap();
        std::fs::write(&file, "b").unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
        // Un système lent peut couper l'écriture en deux lots, jamais plus.
        let extra = std::iter::from_fn(|| rx.recv_timeout(Duration::from_millis(400)).ok())
            .take(5)
            .count();
        assert!(extra <= 1, "{extra} lots sans modification");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
