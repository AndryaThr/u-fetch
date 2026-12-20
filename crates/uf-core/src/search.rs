//! Recherche floue (palette `Ctrl+K`, plan 07) : `nucleo-matcher`, comme Helix.
//! Recherche dans le contenu des collections (plan 12) : `memchr::memmem`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use memchr::memmem;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use rayon::prelude::*;
use serde::Serialize;
use uf_store::file::Kind;
use uf_store::storage::{FsStorage, Storage};

/// Un élément retenu par [`fuzzy`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Match {
    /// Position de l'élément dans la liste reçue.
    pub index: u32,
    pub score: u32,
    /// Positions (en caractères Unicode, pas en octets) des lettres trouvées, croissantes.
    pub positions: Vec<u32>,
}

/// Classe `items` selon `query`, meilleur score d'abord (ordre d'origine à
/// égalité). Requête vide : tous les éléments, dans l'ordre.
pub fn fuzzy<S: AsRef<str>>(query: &str, items: &[S]) -> Vec<Match> {
    if query.trim().is_empty() {
        return (0..items.len() as u32)
            .map(|index| Match {
                index,
                score: 0,
                positions: Vec::new(),
            })
            .collect();
    }
    let mut config = Config::DEFAULT;
    config.prefer_prefix = true;
    let mut matcher = Matcher::new(config);
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut buf = Vec::new();
    let mut matches: Vec<Match> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let mut positions = Vec::new();
            let haystack = Utf32Str::new(item.as_ref(), &mut buf);
            let score = pattern.indices(haystack, &mut matcher, &mut positions)?;
            positions.sort_unstable();
            positions.dedup();
            Some(Match {
                index: index as u32,
                score,
                positions,
            })
        })
        .collect();
    matches.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
    matches
}

/// Occurrence trouvée dans un fichier de collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub collection_id: String,
    pub path: String,
    /// `id` du fichier, s'il en a un.
    pub item_id: Option<String>,
    /// Ligne et colonne (en caractères), à partir de 1.
    pub line: u32,
    pub column: u32,
    /// Ligne de l'occurrence, raccourcie.
    pub preview: String,
}

/// Résultats au plus, toutes collections confondues.
pub const MAX_HITS: usize = 1000;
const PREVIEW_CHARS: usize = 160;

/// Fichiers parcourus : ceux des éléments et les bodies externalisés.
fn searchable(path: &str) -> bool {
    Kind::of(path).is_some() || (path.starts_with("collection/") && path.contains(".body."))
}

fn item_id(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("id: "))
        .map(|id| id.trim().trim_matches('"').to_owned())
}

/// Ligne raccourcie autour de la colonne `column` (en caractères).
fn preview(line: &str, column: usize) -> String {
    let start = column.saturating_sub(PREVIEW_CHARS / 2);
    let text: String = line.chars().skip(start).take(PREVIEW_CHARS).collect();
    let text = text.trim();
    if start > 0 {
        format!("…{text}")
    } else {
        text.to_owned()
    }
}

/// Cherche `query` (sans casse, ASCII) dans les fichiers de chaque collection
/// `(id, dossier)`, en parallèle. Chaque occurrence part vers `on_hit` dès
/// qu'elle est trouvée ; `cancel` arrête la recherche. Renvoie le nombre d'occurrences.
pub fn content(
    collections: &[(String, &Path)],
    query: &str,
    on_hit: impl Fn(SearchHit) + Sync,
    cancel: &AtomicBool,
) -> usize {
    let needle = query.to_ascii_lowercase();
    if needle.trim().is_empty() {
        return 0;
    }
    let finder = memmem::Finder::new(needle.as_bytes());
    let count = AtomicUsize::new(0);
    let files: Vec<(&str, FsStorage, String)> = collections
        .iter()
        .flat_map(|(id, root)| {
            let storage = FsStorage::new(root);
            let paths = storage.list("").unwrap_or_default();
            paths
                .into_iter()
                .filter(|p| searchable(p))
                .map(move |p| (id.as_str(), FsStorage::new(root), p))
        })
        .collect();
    files.par_iter().for_each(|(id, storage, path)| {
        if cancel.load(Ordering::Relaxed) || count.load(Ordering::Relaxed) >= MAX_HITS {
            return;
        }
        let Ok(bytes) = storage.read(path) else {
            return;
        };
        let lower = bytes.to_ascii_lowercase();
        let mut found = finder.find_iter(&lower).peekable();
        if found.peek().is_none() {
            return;
        }
        let text = String::from_utf8_lossy(&bytes);
        let item = item_id(&text);
        let mut line_start = 0;
        let mut line_no = 1;
        for at in found {
            if count.fetch_add(1, Ordering::Relaxed) >= MAX_HITS || cancel.load(Ordering::Relaxed) {
                break;
            }
            line_no += memchr::memchr_iter(b'\n', &bytes[line_start..at]).count();
            line_start = bytes[..at]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |i| i + 1);
            let line_end = memchr::memchr(b'\n', &bytes[at..]).map_or(bytes.len(), |i| at + i);
            let line = String::from_utf8_lossy(&bytes[line_start..line_end]);
            let column = String::from_utf8_lossy(&bytes[line_start..at])
                .chars()
                .count();
            on_hit(SearchHit {
                collection_id: (*id).to_owned(),
                path: path.clone(),
                item_id: item.clone(),
                line: line_no as u32,
                column: column as u32 + 1,
                preview: preview(&line, column),
            });
        }
    });
    count.load(Ordering::Relaxed).min(MAX_HITS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_prefix_ranks_first() {
        let items = [
            "Close other tabs",
            "New tab",
            "Reopen closed tab",
            "Close tab",
        ];
        let found = fuzzy("close", &items);
        assert_eq!(found[0].index, 0);
        assert!(found.iter().take(2).all(|m| [0, 3].contains(&m.index)));
        assert_eq!(found[0].positions, [0, 1, 2, 3, 4]);
        assert!(!found.iter().any(|m| m.index == 1));
    }

    #[test]
    fn empty_query_keeps_everything_in_order() {
        let found = fuzzy("  ", &["b", "a"]);
        assert_eq!(found.iter().map(|m| m.index).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn ignores_case_and_accents() {
        let found = fuzzy("fenetre", &["Nouvelle fenêtre", "Onglet"]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].index, 0);
    }

    #[test]
    fn finds_content_across_collections() {
        let root = std::env::temp_dir().join(format!("uf-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let a = FsStorage::new(root.join("a"));
        a.write(
            "collection/users.req.yaml",
            b"format: 1\nid: R1\nname: Users\nmethod: GET\nurl: https://API.example/users\n",
        )
        .unwrap();
        a.write(
            "collection/big.body.json",
            b"{\n  \"token\": \"api-key\"\n}\n",
        )
        .unwrap();
        a.write(".ufetch/overrides.yaml", b"api: secret\n").unwrap();
        let b = FsStorage::new(root.join("b"));
        b.write(
            "environments/dev.yaml",
            b"format: 1\nid: E\nname: dev\nbaseUrl: api\n",
        )
        .unwrap();
        let hits = std::sync::Mutex::new(Vec::new());
        let collections = [
            ("A".to_owned(), root.join("a")),
            ("B".to_owned(), root.join("b")),
        ];
        let refs: Vec<(String, &Path)> = collections
            .iter()
            .map(|(id, p)| (id.clone(), p.as_path()))
            .collect();
        let n = content(
            &refs,
            "api",
            |h| hits.lock().unwrap().push(h),
            &AtomicBool::new(false),
        );
        let mut hits = hits.into_inner().unwrap();
        hits.sort_by(|x, y| (&x.collection_id, &x.path).cmp(&(&y.collection_id, &y.path)));
        assert_eq!(n, 3);
        assert_eq!(hits[0].path, "collection/big.body.json");
        assert_eq!((hits[0].line, hits[0].column), (2, 13));
        let users = &hits[1];
        assert_eq!(users.item_id.as_deref(), Some("R1"));
        assert_eq!((users.line, users.column), (5, 14));
        assert_eq!(users.preview, "url: https://API.example/users");
        assert_eq!(hits[2].collection_id, "B");
        assert_eq!(content(&refs, "api", |_| {}, &AtomicBool::new(true)), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
