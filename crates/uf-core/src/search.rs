//! Recherche floue (palette `Ctrl+K`, plan 07) : `nucleo-matcher`, comme Helix.
//! Recherche dans le contenu des collections (plan 12) : `memchr::memmem`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use memchr::memmem;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use rayon::prelude::*;
use regex::{Regex, RegexBuilder};
use serde::Serialize;
use uf_model::CoreError;
use uf_store::file::{self, Kind};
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

/// Remplacement effectué dans un fichier, avec son aperçu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FileEdit {
    pub collection_id: String,
    pub path: String,
    /// Nombre de remplacements dans ce fichier.
    pub count: u32,
    /// Lignes du fichier avant le remplacement.
    pub before: Vec<String>,
    /// Lignes du fichier après le remplacement : ce qui sera écrit (forme canonique).
    pub after: Vec<String>,
}

/// Fichier contenant des occurrences mais laissé intact (illisible, format en
/// lecture seule ou texte remplacé invalide).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReplaceSkip {
    pub collection_id: String,
    pub path: String,
    pub error: CoreError,
}

/// Bilan d'un remplacement appliqué ou annulé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReplaceApplied {
    /// Nombre de fichiers écrits.
    pub files: u32,
    /// Nombre d'occurrences remplacées.
    pub count: u32,
}

/// Un stockage de collection où chercher et remplacer.
pub struct ReplaceSource<'a> {
    pub collection_id: &'a str,
    pub storage: &'a dyn Storage,
}

impl std::fmt::Debug for ReplaceSource<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplaceSource")
            .field("collection_id", &self.collection_id)
            .finish_non_exhaustive()
    }
}

/// Aperçu d'un remplacement et contenu d'origine gardé en mémoire pour
/// annuler ([ReplacePlan::apply] puis [ReplacePlan::undo]).
#[derive(Debug, Clone, Default)]
pub struct ReplacePlan {
    /// Fichiers touchés, dans l'ordre collection puis chemin.
    pub edits: Vec<FileEdit>,
    /// Fichiers écartés, avec la raison.
    pub skipped: Vec<ReplaceSkip>,
    files: Vec<PlannedFile>,
}

#[derive(Debug, Clone)]
struct PlannedFile {
    original: Vec<u8>,
    replaced: Vec<u8>,
}

/// Occurrence trouvée dans un fichier, avec son remplacement.
enum Finder {
    Literal(String),
    Regex(Regex),
}

impl Finder {
    /// Texte remplacé et nombre d'occurrences, ou None sans occurrence.
    fn replace(&self, text: &str, replacement: &str) -> Option<(String, u32)> {
        match self {
            Finder::Literal(needle) => replace_literal(text, needle, replacement),
            Finder::Regex(regex) => {
                let count = regex.find_iter(text).count();
                if count == 0 {
                    return None;
                }
                let replaced = regex.replace_all(text, replacement);
                Some((replaced.into_owned(), count as u32))
            }
        }
    }
}

/// Remplace needle (déjà en minuscules ASCII) sans tenir compte de la casse
/// ASCII, comme [content]. replacement est inséré tel quel.
fn replace_literal(text: &str, needle: &str, replacement: &str) -> Option<(String, u32)> {
    let lower = text.to_ascii_lowercase();
    let finder = memmem::Finder::new(needle.as_bytes());
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut count = 0u32;
    for at in finder.find_iter(lower.as_bytes()) {
        out.push_str(&text[last..at]);
        out.push_str(replacement);
        last = at + needle.len();
        count += 1;
    }
    if count == 0 {
        return None;
    }
    out.push_str(&text[last..]);
    Some((out, count))
}

struct PlannedEdit {
    edit: FileEdit,
    file: PlannedFile,
}

enum Outcome {
    Edited(PlannedEdit),
    Skipped(ReplaceSkip),
    Unchanged,
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

fn io_error(path: &str, error: &std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.to_owned())
        .arg("message", error.to_string())
}

fn skipped(collection_id: &str, path: &str, error: CoreError) -> ReplaceSkip {
    ReplaceSkip {
        collection_id: collection_id.to_owned(),
        path: path.to_owned(),
        error,
    }
}

/// Réécrit un fichier reconnu en forme canonique ; un body externalisé reste
/// du texte libre.
fn canonical(path: &str, text: &str) -> Result<String, CoreError> {
    match Kind::of(path) {
        Some(kind) => file::write(&file::read(kind, text)?),
        None => Ok(text.to_owned()),
    }
}

fn plan_file(
    sources: &[ReplaceSource<'_>],
    source: usize,
    path: &str,
    finder: &Finder,
    replacement: &str,
) -> Outcome {
    let collection_id = sources[source].collection_id;
    let storage = sources[source].storage;
    let bytes = match storage.read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return Outcome::Skipped(skipped(collection_id, path, io_error(path, &error)));
        }
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Outcome::Skipped(skipped(
            collection_id,
            path,
            CoreError::new("file-not-utf8").arg("path", path),
        ));
    };
    let Some((replaced_text, count)) = finder.replace(text, replacement) else {
        return Outcome::Unchanged;
    };
    let replaced_text = match canonical(path, &replaced_text) {
        Ok(text) => text,
        Err(error) => return Outcome::Skipped(skipped(collection_id, path, error)),
    };
    let after = lines(&replaced_text);
    let replaced = replaced_text.into_bytes();
    if replaced == bytes {
        return Outcome::Unchanged;
    }
    Outcome::Edited(PlannedEdit {
        edit: FileEdit {
            collection_id: collection_id.to_owned(),
            path: path.to_owned(),
            count,
            before: lines(text),
            after,
        },
        file: PlannedFile {
            original: bytes,
            replaced,
        },
    })
}

/// Prépare un remplacement query → replacement dans tous les fichiers
/// cherchables des sources, sans rien écrire. Si regex, query est une
/// expression régulière (groupes $1… dans replacement), insensible à la
/// casse ; sinon la recherche est littérale, insensible à la casse ASCII comme
/// [content], et replacement est inséré tel quel. Un fichier touché est
/// réécrit en forme canonique ; un fichier illisible ou dont le résultat n'est
/// pas valide est écarté dans [ReplacePlan::skipped].
pub fn replace_plan(
    sources: &[ReplaceSource<'_>],
    query: &str,
    replacement: &str,
    regex: bool,
) -> Result<ReplacePlan, CoreError> {
    if query.trim().is_empty() {
        return Ok(ReplacePlan::default());
    }
    let finder = if regex {
        Finder::Regex(
            RegexBuilder::new(query)
                .case_insensitive(true)
                .build()
                .map_err(|e| {
                    CoreError::new("replace-regex-invalid").arg("message", e.to_string())
                })?,
        )
    } else {
        Finder::Literal(query.to_ascii_lowercase())
    };

    let mut targets: Vec<(usize, String)> = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let paths = source.storage.list("").map_err(|e| io_error("", &e))?;
        for path in paths {
            if searchable(&path) {
                targets.push((index, path));
            }
        }
    }
    let outcomes: Vec<Outcome> = targets
        .par_iter()
        .map(|(index, path)| plan_file(sources, *index, path, &finder, replacement))
        .collect();

    let mut plan = ReplacePlan::default();
    let mut edits: Vec<PlannedEdit> = Vec::new();
    for outcome in outcomes {
        match outcome {
            Outcome::Edited(edit) => edits.push(edit),
            Outcome::Skipped(skip) => plan.skipped.push(skip),
            Outcome::Unchanged => {}
        }
    }
    edits.sort_by(|a, b| {
        (&a.edit.collection_id, &a.edit.path).cmp(&(&b.edit.collection_id, &b.edit.path))
    });
    plan.skipped
        .sort_by(|a, b| (&a.collection_id, &a.path).cmp(&(&b.collection_id, &b.path)));
    plan.edits = edits.iter().map(|edit| edit.edit.clone()).collect();
    plan.files = edits.into_iter().map(|edit| edit.file).collect();
    Ok(plan)
}

fn storage_of<'a>(
    sources: &'a [ReplaceSource<'_>],
    collection_id: &str,
) -> Result<&'a dyn Storage, CoreError> {
    sources
        .iter()
        .find(|source| source.collection_id == collection_id)
        .map(|source| source.storage)
        .ok_or_else(|| CoreError::new("collection-unknown").arg("id", collection_id))
}

impl ReplacePlan {
    /// Écrit les fichiers désignés par leur indice dans edits. Vérifie
    /// d'abord qu'aucun n'a changé depuis l'aperçu (replace-stale), puis
    /// annule les écritures déjà faites si l'une échoue.
    pub fn apply(
        &self,
        sources: &[ReplaceSource<'_>],
        selected: &[usize],
    ) -> Result<ReplaceApplied, CoreError> {
        let indexes = self.indexes(selected)?;
        for &index in &indexes {
            self.verify(sources, index, true)?;
        }
        let mut written: Vec<usize> = Vec::with_capacity(indexes.len());
        for &index in &indexes {
            if let Err(error) = self.write(sources, index, false) {
                for &done in &written {
                    let _ = self.write(sources, done, true);
                }
                return Err(error);
            }
            written.push(index);
        }
        Ok(self.applied(&indexes))
    }

    /// Remet les fichiers d'un apply dans leur état d'origine (octets gardés
    /// en mémoire), si aucun n'a changé depuis.
    pub fn undo(
        &self,
        sources: &[ReplaceSource<'_>],
        applied: &[usize],
    ) -> Result<ReplaceApplied, CoreError> {
        let indexes = self.indexes(applied)?;
        for &index in &indexes {
            self.verify(sources, index, false)?;
        }
        let mut written: Vec<usize> = Vec::with_capacity(indexes.len());
        for &index in &indexes {
            if let Err(error) = self.write(sources, index, true) {
                for &done in &written {
                    let _ = self.write(sources, done, false);
                }
                return Err(error);
            }
            written.push(index);
        }
        Ok(self.applied(&indexes))
    }

    fn indexes(&self, selected: &[usize]) -> Result<Vec<usize>, CoreError> {
        let mut indexes = selected.to_vec();
        indexes.sort_unstable();
        indexes.dedup();
        if indexes.iter().any(|&index| index >= self.edits.len()) {
            return Err(CoreError::new("replace-plan-unknown"));
        }
        Ok(indexes)
    }

    fn verify(
        &self,
        sources: &[ReplaceSource<'_>],
        index: usize,
        original: bool,
    ) -> Result<(), CoreError> {
        let edit = &self.edits[index];
        let storage = storage_of(sources, &edit.collection_id)?;
        let current = storage
            .read(&edit.path)
            .map_err(|error| io_error(&edit.path, &error))?;
        let expected = if original {
            &self.files[index].original
        } else {
            &self.files[index].replaced
        };
        if &current != expected {
            return Err(CoreError::new("replace-stale").arg("path", edit.path.clone()));
        }
        Ok(())
    }

    fn write(
        &self,
        sources: &[ReplaceSource<'_>],
        index: usize,
        original: bool,
    ) -> Result<(), CoreError> {
        let edit = &self.edits[index];
        let storage = storage_of(sources, &edit.collection_id)?;
        let bytes = if original {
            &self.files[index].original
        } else {
            &self.files[index].replaced
        };
        storage
            .write(&edit.path, bytes)
            .map_err(|error| io_error(&edit.path, &error))
    }

    fn applied(&self, indexes: &[usize]) -> ReplaceApplied {
        ReplaceApplied {
            files: indexes.len() as u32,
            count: indexes.iter().map(|&index| self.edits[index].count).sum(),
        }
    }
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

    use uf_model::ErrorArg;
    use uf_store::storage::MemStorage;

    #[test]
    fn replace_previews_each_file_in_canonical_form() {
        let s = MemStorage::new();
        s.write(
            "collection/users.req.yaml",
            b"name: Old users\nformat: 1\nid: R1\nmethod: GET\nurl: https://old.example/users\n",
        )
        .unwrap();
        s.write(
            "collection/other.req.yaml",
            b"format: 1\nid: R2\nname: Other\nmethod: GET\nurl: https://example.test/other\n",
        )
        .unwrap();
        s.write("collection/data.body.txt", b"old OLD\nrest\n")
            .unwrap();
        s.write(".ufetch/local.yaml", b"old\n").unwrap();
        let before = s.snapshot();
        let sources = [ReplaceSource {
            collection_id: "C1",
            storage: &s,
        }];
        let plan = replace_plan(&sources, "old", "new", false).unwrap();
        assert_eq!(s.snapshot(), before, "l'aperçu n'écrit rien");
        assert!(plan.skipped.is_empty());
        assert_eq!(plan.edits.len(), 2);
        let body = &plan.edits[0];
        assert_eq!(body.path, "collection/data.body.txt");
        assert_eq!(body.count, 2);
        assert_eq!(body.before, ["old OLD", "rest"]);
        assert_eq!(body.after, ["new new", "rest"]);
        let request = &plan.edits[1];
        assert_eq!(request.path, "collection/users.req.yaml");
        assert_eq!(request.count, 2);
        assert_eq!(request.before[0], "name: Old users");
        assert_eq!(
            request.after,
            [
                "format: 1",
                "id: R1",
                "name: new users",
                "method: GET",
                "url: https://new.example/users",
            ]
        );
    }

    #[test]
    fn apply_writes_only_the_selected_file_and_undo_restores_its_bytes() {
        let s = MemStorage::new();
        s.write(
            "collection/a.req.yaml",
            b"name: old A\nformat: 1\nid: A\nmethod: GET\nurl: /old\n",
        )
        .unwrap();
        s.write(
            "collection/b.req.yaml",
            b"format: 1\nid: B\nname: old B\nmethod: GET\nurl: /old\n",
        )
        .unwrap();
        let before = s.snapshot();
        let sources = [ReplaceSource {
            collection_id: "C1",
            storage: &s,
        }];
        let plan = replace_plan(&sources, "old", "new", false).unwrap();
        assert_eq!(plan.edits.len(), 2);
        let applied = plan.apply(&sources, &[0, 0]).unwrap();
        assert_eq!(applied, ReplaceApplied { files: 1, count: 2 });
        let after = s.snapshot();
        let changed: Vec<&String> = after
            .keys()
            .filter(|key| before[*key] != after[*key])
            .collect();
        assert_eq!(changed, ["collection/a.req.yaml"]);
        assert_eq!(
            String::from_utf8(after["collection/a.req.yaml"].clone()).unwrap(),
            "format: 1\nid: A\nname: new A\nmethod: GET\nurl: /new\n"
        );
        assert_eq!(
            after["collection/b.req.yaml"],
            before["collection/b.req.yaml"]
        );
        let undone = plan.undo(&sources, &[0]).unwrap();
        assert_eq!(undone, ReplaceApplied { files: 1, count: 2 });
        assert_eq!(s.snapshot(), before);
    }

    #[test]
    fn refuses_to_overwrite_a_file_changed_since_the_preview() {
        let s = MemStorage::new();
        s.write(
            "collection/a.req.yaml",
            b"format: 1\nid: A\nname: old\nmethod: GET\nurl: /old\n",
        )
        .unwrap();
        let sources = [ReplaceSource {
            collection_id: "C1",
            storage: &s,
        }];
        let plan = replace_plan(&sources, "old", "new", false).unwrap();
        s.write(
            "collection/a.req.yaml",
            b"format: 1\nid: A\nname: external\nmethod: GET\nurl: /old\n",
        )
        .unwrap();
        let external = s.snapshot();
        let error = plan.apply(&sources, &[0]).unwrap_err();
        assert_eq!(error.code, "replace-stale");
        assert_eq!(
            error.args.get("path"),
            Some(&ErrorArg::from("collection/a.req.yaml"))
        );
        assert_eq!(s.snapshot(), external);
        assert_eq!(
            plan.apply(&sources, &[9]).unwrap_err().code,
            "replace-plan-unknown"
        );
    }

    #[test]
    fn regex_uses_captures_and_reports_invalid_patterns() {
        let s = MemStorage::new();
        s.write(
            "collection/users.req.yaml",
            b"format: 1\nid: R1\nname: Users\nmethod: GET\nurl: https://api.example/users/42\n",
        )
        .unwrap();
        let sources = [ReplaceSource {
            collection_id: "C1",
            storage: &s,
        }];
        let plan = replace_plan(&sources, r"users/(\d+)", "accounts/$1", true).unwrap();
        assert_eq!(plan.edits.len(), 1);
        assert_eq!(plan.edits[0].count, 1);
        assert_eq!(plan.edits[0].before[4], "url: https://api.example/users/42");
        assert_eq!(
            plan.edits[0].after[4],
            "url: https://api.example/accounts/42"
        );
        let upper = replace_plan(&sources, "USERS/[0-9]+", "x", true).unwrap();
        assert_eq!(upper.edits[0].count, 1);
        assert_eq!(upper.edits[0].after[4], "url: https://api.example/x");
        assert_eq!(
            replace_plan(&sources, r"api\.example", "x", true)
                .unwrap()
                .edits
                .len(),
            1
        );
        assert!(
            replace_plan(&sources, "apiXexample", "x", true)
                .unwrap()
                .edits
                .is_empty()
        );
        let error = replace_plan(&sources, "(", "x", true).unwrap_err();
        assert_eq!(error.code, "replace-regex-invalid");
        assert!(error.args.contains_key("message"));
    }

    #[test]
    fn literal_replacement_is_verbatim_and_case_insensitive() {
        let s = MemStorage::new();
        s.write("collection/data.body.txt", b"old OLD Old\n")
            .unwrap();
        let sources = [ReplaceSource {
            collection_id: "C1",
            storage: &s,
        }];
        let plan = replace_plan(&sources, "old", "$1\\n", false).unwrap();
        assert_eq!(plan.edits[0].count, 3);
        assert_eq!(plan.edits[0].after, ["$1\\n $1\\n $1\\n"]);
        plan.apply(&sources, &[0]).unwrap();
        assert_eq!(
            s.read("collection/data.body.txt").unwrap(),
            b"$1\\n $1\\n $1\\n\n"
        );
        assert!(
            replace_plan(&sources, "  ", "x", false)
                .unwrap()
                .edits
                .is_empty()
        );
        assert!(
            replace_plan(&sources, "absent", "x", false)
                .unwrap()
                .edits
                .is_empty()
        );
        assert!(
            replace_plan(&sources, "(", "x", false)
                .unwrap()
                .edits
                .is_empty(),
            "en littéral, tout est échappé"
        );
    }

    #[test]
    fn matches_utf8_boundaries_and_regex_anchors() {
        let s = MemStorage::new();
        s.write("collection/t.body.txt", "café Café\nx\n".as_bytes())
            .unwrap();
        let sources = [ReplaceSource {
            collection_id: "C1",
            storage: &s,
        }];
        let plan = replace_plan(&sources, "é", "e", false).unwrap();
        assert_eq!(plan.edits[0].count, 2);
        assert_eq!(plan.edits[0].after, ["cafe Cafe", "x"]);
        // La casse non ASCII n'est pas repliée, comme content.
        assert!(
            replace_plan(&sources, "É", "e", false)
                .unwrap()
                .edits
                .is_empty()
        );
        // Un motif qui accepte le vide (ancre) reste borné : une occurrence au début.
        let anchored = replace_plan(&sources, "^", "> ", true).unwrap();
        assert_eq!(anchored.edits[0].count, 1);
        assert_eq!(anchored.edits[0].after[0], "> café Café");
    }

    #[test]
    fn skips_files_whose_replacement_is_not_valid_yaml() {
        let s = MemStorage::new();
        s.write(
            "collection/a.req.yaml",
            b"format: 1\nid: A\nname: a\nmethod: GET\nurl: /x\n",
        )
        .unwrap();
        s.write(
            "collection/future.req.yaml",
            b"format: 2\nid: F\nname: old\nmethod: POST\nurl: /x\n",
        )
        .unwrap();
        let sources = [ReplaceSource {
            collection_id: "C1",
            storage: &s,
        }];
        let before = s.snapshot();
        let plan = replace_plan(&sources, "GET", "[", false).unwrap();
        assert!(plan.edits.is_empty());
        assert_eq!(plan.skipped.len(), 1);
        assert_eq!(plan.skipped[0].path, "collection/a.req.yaml");
        assert_eq!(plan.skipped[0].error.code, "yaml-syntax");
        assert_eq!(s.snapshot(), before);

        let plan = replace_plan(&sources, "old", "new", false).unwrap();
        assert_eq!(plan.skipped.len(), 1);
        assert_eq!(plan.skipped[0].path, "collection/future.req.yaml");
        assert_eq!(plan.skipped[0].error.code, "format-too-new");
    }
}
