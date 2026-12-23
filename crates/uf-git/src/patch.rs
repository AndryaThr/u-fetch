//! Diff unifié par fichier et patch partiel (plan 37).
//!
//! Le cœur construit ici le patch à appliquer à l'index quand l'utilisateur ne
//! sélectionne qu'une partie des lignes d'un fichier : les ajouts non choisis
//! disparaissent, les suppressions non choisies deviennent du contexte, et les
//! en-têtes sont recalculés. Aucune E/S : tout est testable sur du texte.

use uf_model::CoreError;

/// Nature d'une ligne d'un diff unifié.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum DiffLineKind {
    Context,
    Add,
    Del,
    /// Ligne de métadonnées (`\ No newline at end of file`).
    Meta,
}

/// Ligne d'un bloc, telle que l'UI la montre et la sélectionne.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// Sans le signe initial.
    pub text: String,
    /// Numéros dans les versions ancienne et nouvelle (absents pour un ajout
    /// ou une suppression).
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    /// Identifiant dans le fichier : c'est lui que l'UI renvoie pour sélectionner.
    pub id: u32,
}

/// Bloc (`@@ … @@`) d'un fichier.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiffHunk {
    /// Rang du bloc dans le fichier.
    pub id: u32,
    /// En-tête complet, tel que git l'a produit.
    pub header: String,
    pub old_start: u32,
    pub old_count: u32,
    pub new_start: u32,
    pub new_count: u32,
    pub lines: Vec<DiffLine>,
}

/// Diff d'un fichier, découpé en blocs sélectionnables.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FilePatch {
    pub path: String,
    /// Vrai pour le diff de l'index (HEAD → index) plutôt que de la copie de
    /// travail (index → copie de travail).
    pub staged: bool,
    pub binary: bool,
    pub hunks: Vec<DiffHunk>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Context,
    Add,
    Del,
    Meta,
}

#[derive(Debug, Clone)]
struct SourceLine {
    kind: Kind,
    text: String,
}

#[derive(Debug, Clone)]
struct SourceHunk {
    old_start: u32,
    old_count: u32,
    new_start: u32,
    new_count: u32,
    section: String,
    lines: Vec<SourceLine>,
}

#[derive(Debug, Clone, Default)]
struct SourceDiff {
    header: Vec<String>,
    hunks: Vec<SourceHunk>,
    binary: bool,
}

fn parse_range(part: &str, sign: char) -> Option<(u32, u32)> {
    let rest = part.strip_prefix(sign)?;
    let (start, count) = match rest.split_once(',') {
        Some((start, count)) => (start, count.parse().ok()?),
        None => (rest, 1),
    };
    Some((start.parse().ok()?, count))
}

fn parse_hunk_header(line: &str) -> Option<(u32, u32, u32, u32, String)> {
    let rest = line.strip_prefix("@@ ")?;
    let end = rest.find(" @@")?;
    let mut parts = rest[..end].split_whitespace();
    let (old_start, old_count) = parse_range(parts.next()?, '-')?;
    let (new_start, new_count) = parse_range(parts.next()?, '+')?;
    let section = rest[end + 3..].to_owned();
    Some((old_start, old_count, new_start, new_count, section))
}

fn parse_diff(text: &str) -> SourceDiff {
    let mut diff = SourceDiff::default();
    let mut current: Option<SourceHunk> = None;
    let lines: Vec<&str> = {
        let mut lines: Vec<&str> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect();
        if lines.last() == Some(&"") {
            lines.pop();
        }
        lines
    };
    for line in lines {
        if let Some((old_start, old_count, new_start, new_count, section)) = parse_hunk_header(line)
        {
            if let Some(hunk) = current.take() {
                diff.hunks.push(hunk);
            }
            current = Some(SourceHunk {
                old_start,
                old_count,
                new_start,
                new_count,
                section,
                lines: Vec::new(),
            });
            continue;
        }
        if let Some(hunk) = current.as_mut() {
            let parsed = if let Some(rest) = line.strip_prefix('+') {
                Some(SourceLine {
                    kind: Kind::Add,
                    text: rest.to_owned(),
                })
            } else if let Some(rest) = line.strip_prefix('-') {
                Some(SourceLine {
                    kind: Kind::Del,
                    text: rest.to_owned(),
                })
            } else if let Some(rest) = line.strip_prefix(' ') {
                Some(SourceLine {
                    kind: Kind::Context,
                    text: rest.to_owned(),
                })
            } else if line.starts_with('\\') {
                Some(SourceLine {
                    kind: Kind::Meta,
                    text: (*line).to_owned(),
                })
            } else if line.is_empty() {
                // Ligne de contexte vide : git écrit normalement «  », mais
                // certains outils retirent l'espace.
                Some(SourceLine {
                    kind: Kind::Context,
                    text: String::new(),
                })
            } else {
                None
            };
            if let Some(parsed) = parsed {
                hunk.lines.push(parsed);
                continue;
            }
        }
        if current.is_none() {
            if line.starts_with("Binary files ")
                || line == "GIT binary patch"
                || line.starts_with("literal ")
            {
                diff.binary = true;
            }
            diff.header.push(line.to_owned());
        }
    }
    if let Some(hunk) = current {
        diff.hunks.push(hunk);
    }
    diff
}

/// Construit la vue sélectionnable d'un diff texte.
pub(crate) fn to_file_patch(text: &str, path: &str, staged: bool) -> FilePatch {
    let diff = parse_diff(text);
    let mut id = 0u32;
    let mut hunks = Vec::with_capacity(diff.hunks.len());
    for (hunk_id, hunk) in diff.hunks.iter().enumerate() {
        let mut old = hunk.old_start;
        let mut new = hunk.new_start;
        let mut lines = Vec::with_capacity(hunk.lines.len());
        let header = format!(
            "@@ -{},{} +{},{} @@{}",
            hunk.old_start, hunk.old_count, hunk.new_start, hunk.new_count, hunk.section
        );
        for line in &hunk.lines {
            let line_id = id;
            id += 1;
            let (kind, old_line, new_line) = match line.kind {
                Kind::Context => {
                    let (o, n) = (Some(old), Some(new));
                    old += 1;
                    new += 1;
                    (DiffLineKind::Context, o, n)
                }
                Kind::Add => {
                    let n = Some(new);
                    new += 1;
                    (DiffLineKind::Add, None, n)
                }
                Kind::Del => {
                    let o = Some(old);
                    old += 1;
                    (DiffLineKind::Del, o, None)
                }
                Kind::Meta => (DiffLineKind::Meta, None, None),
            };
            lines.push(DiffLine {
                kind,
                text: line.text.clone(),
                old_line,
                new_line,
                id: line_id,
            });
        }
        hunks.push(DiffHunk {
            id: hunk_id as u32,
            header,
            old_start: hunk.old_start,
            old_count: hunk.old_count,
            new_start: hunk.new_start,
            new_count: hunk.new_count,
            lines,
        });
    }
    FilePatch {
        path: path.to_owned(),
        staged,
        binary: diff.binary && diff.hunks.is_empty(),
        hunks,
    }
}

/// Construit le patch partiel à appliquer à l'index.
///
/// `selected` contient les identifiants ([DiffLine::id]) des lignes choisies ;
/// les lignes de contexte sont ignorées. Renvoie `None` si rien n'est sélectionné.
pub(crate) fn partial_patch(text: &str, selected: &[u32]) -> Result<Option<String>, CoreError> {
    let diff = parse_diff(text);
    if diff.binary || (diff.hunks.is_empty() && !diff.header.is_empty()) {
        return Err(CoreError::new("git-partial-unsupported"));
    }
    let mut chosen = selected.to_vec();
    chosen.sort_unstable();
    chosen.dedup();
    let is_chosen = |id: u32| chosen.binary_search(&id).is_ok();
    let deleted_file = diff
        .header
        .iter()
        .any(|line| line.starts_with("deleted file mode "));
    let mut out = String::new();
    for line in &diff.header {
        // L'empreinte de l'index ne correspond plus au nouveau contenu partiel.
        if line.starts_with("index ") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    let mut delta: i64 = 0;
    let mut id = 0u32;
    let mut emitted_hunks = 0usize;
    for hunk in &diff.hunks {
        let mut rows: Vec<String> = Vec::new();
        let mut old_count = 0u32;
        let mut new_count = 0u32;
        let mut changed = false;
        let mut last_emitted = false;
        let mut skip_meta = false;
        for (index, line) in hunk.lines.iter().enumerate() {
            let line_id = id;
            id += 1;
            let next_is_meta = matches!(
                hunk.lines.get(index + 1).map(|next| next.kind),
                Some(Kind::Meta)
            );
            match line.kind {
                Kind::Context => {
                    rows.push(format!(" {}", line.text));
                    old_count += 1;
                    new_count += 1;
                    last_emitted = true;
                }
                Kind::Add => {
                    if is_chosen(line_id) {
                        rows.push(format!("+{}", line.text));
                        new_count += 1;
                        changed = true;
                        last_emitted = true;
                    } else {
                        last_emitted = false;
                        skip_meta = next_is_meta;
                    }
                }
                Kind::Del => {
                    if is_chosen(line_id) {
                        rows.push(format!("-{}", line.text));
                        old_count += 1;
                        changed = true;
                        last_emitted = true;
                    } else {
                        if deleted_file {
                            // Indexer une partie seulement d'une suppression
                            // laisserait un fichier en moitié supprimé : git ne
                            // sait pas le représenter sans en-tête spécial.
                            return Err(CoreError::new("git-partial-unsupported"));
                        }
                        if next_is_meta {
                            // Sans fin de ligne, la ligne ne peut pas devenir
                            // du contexte sans changer l'octet final.
                            return Err(CoreError::new("git-partial-unsupported"));
                        }
                        rows.push(format!(" {}", line.text));
                        old_count += 1;
                        new_count += 1;
                        last_emitted = true;
                    }
                }
                Kind::Meta => {
                    if skip_meta || !last_emitted {
                        skip_meta = false;
                        continue;
                    }
                    rows.push(line.text.clone());
                }
            }
        }
        if !changed {
            continue;
        }
        let new_start = if old_count == 0 {
            hunk.old_start as i64 + delta + 1
        } else {
            hunk.old_start as i64 + delta
        };
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@{}",
            hunk.old_start,
            old_count,
            new_start.max(0),
            new_count,
            hunk.section
        ));
        out.push('\n');
        for row in rows {
            out.push_str(&row);
            out.push('\n');
        }
        delta += i64::from(new_count) - i64::from(old_count);
        emitted_hunks += 1;
    }
    if emitted_hunks == 0 {
        return Ok(None);
    }
    Ok(Some(out))
}

/// Diff synthétique d'un fichier non suivi, pour pouvoir n'en indexer que
/// quelques lignes.
pub(crate) fn new_file_diff(path: &str, content: &str) -> String {
    let mut out = format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n"
    );
    if content.is_empty() {
        return out;
    }
    let mut lines: Vec<&str> = content.split('\n').collect();
    let final_newline = content.ends_with('\n');
    if final_newline {
        lines.pop();
    }
    out.push_str(&format!("@@ -0,0 +1,{} @@\n", lines.len()));
    for line in &lines {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    if !final_newline {
        out.push_str("\\ No newline at end of file\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/a.txt b/a.txt\nindex 1111111..2222222 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1,3 +1,4 @@\n one\n-two\n+TWO\n+two-b\n three\n@@ -9,3 +10,4 @@ section\n nine\n-ten\n+ten\n+eleven\n end\n";

    #[test]
    fn decoupe_les_blocs_et_numero_les_lignes() {
        let patch = to_file_patch(DIFF, "a.txt", false);
        assert!(!patch.binary);
        assert_eq!(patch.hunks.len(), 2);
        assert_eq!(patch.hunks[0].old_start, 1);
        assert_eq!(patch.hunks[0].new_count, 4);
        assert_eq!(patch.hunks[1].new_start, 10);
        assert!(patch.hunks[0].header.starts_with("@@ -1,3 +1,4 @@"));
        assert!(patch.hunks[1].header.ends_with(" section"));
        let add = patch.hunks[0]
            .lines
            .iter()
            .find(|line| line.kind == DiffLineKind::Add && line.text == "TWO")
            .unwrap();
        assert_eq!(add.new_line, Some(2));
        assert_eq!(add.old_line, None);
        let ctx = &patch.hunks[0].lines[0];
        assert_eq!(
            (ctx.kind, ctx.text.as_str(), ctx.old_line, ctx.new_line),
            (DiffLineKind::Context, "one", Some(1), Some(1))
        );
    }

    #[test]
    fn un_patch_partiel_ne_garde_que_les_lignes_choisies() {
        let patch = to_file_patch(DIFF, "a.txt", false);
        let add_two = patch.hunks[0]
            .lines
            .iter()
            .find(|line| line.text == "TWO")
            .unwrap()
            .id;
        let text = partial_patch(DIFF, &[add_two]).unwrap().unwrap();
        assert!(text.contains("@@ -1,3 +1,4 @@"));
        assert!(text.contains(" one\n"));
        assert!(!text.contains("index "));
        // La suppression non choisie reste du contexte, l'ajout non choisi disparaît.
        assert!(text.contains("\n two\n"));
        assert!(!text.contains("+two-b"));
        assert!(text.contains("+TWO"));
        assert!(!text.contains("-two\n"));
        // Le second bloc n'est pas choisi : il ne doit pas être émis.
        assert!(!text.contains("eleven"));
    }

    #[test]
    fn choisir_une_suppression_seule_garde_les_ajouts_en_contexte() {
        let patch = to_file_patch(DIFF, "a.txt", false);
        let del_two = patch.hunks[0]
            .lines
            .iter()
            .find(|line| line.kind == DiffLineKind::Del)
            .unwrap()
            .id;
        let text = partial_patch(DIFF, &[del_two]).unwrap().unwrap();
        assert!(text.contains("@@ -1,3 +1,2 @@"));
        assert!(text.contains("-two\n"));
        assert!(!text.contains("+TWO"));
    }

    #[test]
    fn rien_de_choisi_donne_none_et_un_choix_inconnu_aussi() {
        assert!(partial_patch(DIFF, &[]).unwrap().is_none());
        assert!(partial_patch(DIFF, &[9999]).unwrap().is_none());
    }

    #[test]
    fn ajout_de_fichier_et_suppressions() {
        let added = new_file_diff("new.txt", "a\nb\nc\n");
        let patch = to_file_patch(&added, "new.txt", false);
        assert_eq!(patch.hunks.len(), 1);
        assert_eq!(patch.hunks[0].old_start, 0);
        assert_eq!(patch.hunks[0].new_count, 3);
        let line_b = patch.hunks[0]
            .lines
            .iter()
            .find(|line| line.text == "b")
            .unwrap()
            .id;
        let partial = partial_patch(&added, &[line_b]).unwrap().unwrap();
        assert!(partial.contains("new file mode 100644"));
        assert!(partial.contains("@@ -0,0 +1,1 @@"));
        assert!(partial.contains("+b\n"));
        assert!(!partial.contains("+a\n"));
    }

    #[test]
    fn diff_binaire_et_suppression_totale() {
        let binary = "diff --git a/x.bin b/x.bin\nindex 1..2 100644\nBinary files a/x.bin and b/x.bin differ\n";
        let patch = to_file_patch(binary, "x.bin", false);
        assert!(patch.binary);
        assert_eq!(
            partial_patch(binary, &[0]).unwrap_err().code,
            "git-partial-unsupported"
        );
        let deleted = "diff --git a/d.txt b/d.txt\ndeleted file mode 100644\nindex 1..2\n--- a/d.txt\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-a\n-b\n";
        assert_eq!(
            partial_patch(deleted, &[0]).unwrap_err().code,
            "git-partial-unsupported"
        );
        let all = to_file_patch(deleted, "d.txt", false);
        let ids: Vec<u32> = all.hunks[0].lines.iter().map(|line| line.id).collect();
        assert!(partial_patch(deleted, &ids).unwrap().is_some());
    }
}
