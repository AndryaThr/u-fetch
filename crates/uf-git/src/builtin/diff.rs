//! État de la copie de travail, diffs et patchs.

use std::path::Path;

use git2::{
    ApplyLocation, Delta, Diff, DiffDelta, DiffFindOptions, DiffFormat, DiffOptions, Patch, Status,
    StatusOptions,
};

use super::history::git_path;
use super::{Ctx, Done, fatal, silent, unknown};

impl Ctx {
    /// `status --porcelain` : fichiers suivis par chemin, puis fichiers non suivis.
    pub(super) fn status(&self, args: &[&str]) -> Done {
        let end = if args.contains(&"-z") { '\0' } else { '\n' };
        let mut options = StatusOptions::new();
        options
            .include_untracked(true)
            .recurse_untracked_dirs(args.contains(&"--untracked-files=all"))
            .renames_head_to_index(true)
            .update_index(true);
        let mut tracked: Vec<(String, String)> = self
            .unmerged()?
            .into_iter()
            .map(|(path, stages)| {
                let letters = match stages {
                    [true, true, true] => "UU",
                    [true, true, false] => "UD",
                    [true, false, true] => "DU",
                    [false, true, true] => "AA",
                    [false, true, false] => "AU",
                    [false, false, true] => "UA",
                    [_, false, false] => "DD",
                };
                (path.clone(), format!("{letters} {path}{end}"))
            })
            .collect();
        let mut others = String::new();
        for entry in self.repo.statuses(Some(&mut options))?.iter() {
            let status = entry.status();
            if status.is_conflicted() {
                continue;
            }
            let path = String::from_utf8_lossy(entry.path_bytes()).into_owned();
            if status == Status::WT_NEW {
                others.push_str(&format!("?? {path}{end}"));
                continue;
            }
            let staged = letter(
                status,
                [
                    (Status::INDEX_NEW, 'A'),
                    (Status::INDEX_DELETED, 'D'),
                    (Status::INDEX_RENAMED, 'R'),
                    (Status::INDEX_TYPECHANGE, 'T'),
                    (Status::INDEX_MODIFIED, 'M'),
                ],
            );
            let working = letter(
                status,
                [
                    (Status::WT_NEW, '?'),
                    (Status::WT_DELETED, 'D'),
                    (Status::WT_RENAMED, 'R'),
                    (Status::WT_TYPECHANGE, 'T'),
                    (Status::WT_MODIFIED, 'M'),
                ],
            );
            if staged == ' ' && working == ' ' {
                continue;
            }
            let (mut path, mut old) = (path, String::new());
            if let Some(delta) = entry.head_to_index()
                && delta.status() == Delta::Renamed
                && let (Some(from), Some(to)) = (delta.old_file().path(), delta.new_file().path())
            {
                old = format!("{}{end}", git_path(from));
                path = git_path(to);
            }
            tracked.push((path.clone(), format!("{staged}{working} {path}{end}{old}")));
        }
        tracked.sort();
        let mut out: String = tracked.into_iter().map(|(_, line)| line).collect();
        out.push_str(&others);
        Ok(out)
    }

    /// Fichiers en conflit : présence de la base, de notre version et de l'autre.
    pub(super) fn unmerged(&self) -> Done<Vec<(String, [bool; 3])>> {
        let mut out = Vec::new();
        for conflict in self.repo.index()?.conflicts()? {
            let conflict = conflict?;
            let stages = [&conflict.ancestor, &conflict.our, &conflict.their];
            let Some(entry) = stages.iter().find_map(|stage| stage.as_ref()) else {
                continue;
            };
            out.push((
                String::from_utf8_lossy(&entry.path).into_owned(),
                stages.map(Option::is_some),
            ));
        }
        Ok(out)
    }

    pub(super) fn ls_files(&self, args: &[&str]) -> Done {
        let (unmerged, end) = match args {
            ["--unmerged", "-z"] => (true, '\0'),
            ["--stage"] => (false, '\n'),
            _ => return Err(unknown("ls-files", args)),
        };
        let mut out = String::new();
        for entry in self.repo.index()?.iter() {
            let stage = (entry.flags >> 12) & 3;
            if unmerged && stage == 0 {
                continue;
            }
            out.push_str(&format!(
                "{:06o} {} {stage}\t{}{end}",
                entry.mode,
                entry.id,
                String::from_utf8_lossy(&entry.path)
            ));
        }
        Ok(out)
    }

    pub(super) fn diff(&self, args: &[&str]) -> Done<Vec<u8>> {
        let mut options = DiffOptions::new();
        options
            .context_lines(3)
            .disable_pathspec_match(true)
            .include_typechange(true);
        let mut revisions = Vec::new();
        let (mut cached, mut form) = (false, "");
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            match *arg {
                "-M" | "--no-color" | "--no-ext-diff" | "--no-textconv" | "-U3" | "-z"
                | "--diff-filter=ACMR" => {}
                "--cached" => cached = true,
                "--name-status" | "--name-only" | "--numstat" | "--quiet" => form = arg,
                "--" => {
                    for path in rest.by_ref() {
                        options.pathspec(*path);
                    }
                }
                revision if !revision.starts_with('-') => revisions.push(revision),
                _ => return Err(unknown("diff", args)),
            }
        }
        let mut diff = match (revisions.as_slice(), cached) {
            ([], true) => {
                self.repo
                    .diff_tree_to_index(Some(&self.head_tree()?), None, Some(&mut options))?
            }
            ([], false) => self.repo.diff_index_to_workdir(None, Some(&mut options))?,
            ([base], _) => self
                .repo
                .diff_tree_to_workdir_with_index(Some(&self.tree_of(base)?), Some(&mut options))?,
            ([base, target], _) => self.repo.diff_tree_to_tree(
                Some(&self.tree_of(base)?),
                Some(&self.tree_of(target)?),
                Some(&mut options),
            )?,
            _ => return Err(unknown("diff", args)),
        };
        diff.find_similar(Some(DiffFindOptions::new().renames(true)))?;
        if form == "--quiet" {
            return if diff.deltas().len() == 0 {
                Ok(Vec::new())
            } else {
                Err(silent())
            };
        }
        if form.is_empty() {
            return patch(&diff);
        }
        let mut out = String::new();
        for (index, delta) in diff.deltas().enumerate() {
            let old = delta.old_file().path().map(git_path).unwrap_or_default();
            let new = delta.new_file().path().map(git_path).unwrap_or_default();
            let renamed = delta.status() == Delta::Renamed;
            match form {
                "--name-only" if delta.status() == Delta::Deleted => {}
                "--name-only" => out.push_str(&format!("{new}\0")),
                "--name-status" if renamed => out.push_str(&format!("R100\0{old}\0{new}\0")),
                "--name-status" => out.push_str(&format!("{}\0{new}\0", status_letter(&delta))),
                _ => {
                    let patch = Patch::from_diff(&diff, index)?;
                    // Les drapeaux ne sont sûrs qu'une fois le contenu lu.
                    let binary = diff
                        .get_delta(index)
                        .is_some_and(|delta| delta.flags().is_binary());
                    let counts = match patch {
                        Some(patch) if !binary => {
                            let (_, added, deleted) = patch.line_stats()?;
                            format!("{added}\t{deleted}")
                        }
                        _ => "-\t-".to_owned(),
                    };
                    out.push_str(&if renamed {
                        format!("{counts}\t\0{old}\0{new}\0")
                    } else {
                        format!("{counts}\t{new}\0")
                    });
                }
            }
        }
        Ok(out.into_bytes())
    }

    /// `apply --cached` : le patch d'un fichier, sur l'index seulement.
    pub(super) fn apply(&self, input: &[u8]) -> Done {
        let diff = Diff::from_buffer(input)?;
        self.repo
            .apply(&diff, ApplyLocation::Index, None)
            .map_err(|problem| super::error(problem.message()))?;
        Ok(String::new())
    }

    /// L'index ne contient que ce que dit HEAD.
    pub(super) fn index_clean(&self) -> Done<bool> {
        let diff = self
            .repo
            .diff_tree_to_index(Some(&self.head_tree()?), None, None)?;
        Ok(diff.deltas().len() == 0)
    }

    /// Les fichiers suivis sont tels que dans l'index.
    pub(super) fn files_clean(&self) -> Done<bool> {
        Ok(self.repo.diff_index_to_workdir(None, None)?.deltas().len() == 0)
    }
}

fn letter<const N: usize>(status: Status, letters: [(Status, char); N]) -> char {
    letters
        .iter()
        .find(|(flag, _)| status.contains(*flag))
        .map_or(' ', |(_, letter)| *letter)
}

fn status_letter(delta: &DiffDelta<'_>) -> char {
    match delta.status() {
        Delta::Added | Delta::Untracked => 'A',
        Delta::Deleted => 'D',
        Delta::Typechange => 'T',
        Delta::Conflicted => 'U',
        _ => 'M',
    }
}

/// Texte du diff, tel que `git diff` l'écrit.
pub(super) fn patch(diff: &Diff<'_>) -> Done<Vec<u8>> {
    let mut out = Vec::new();
    diff.print(DiffFormat::Patch, |_, _, line| {
        if matches!(line.origin(), '+' | '-' | ' ') {
            out.push(line.origin() as u8);
        }
        out.extend_from_slice(line.content());
        true
    })
    .map_err(|problem| fatal(problem.message()))?;
    Ok(out)
}

/// Chemin donné à git, relatif au dépôt.
pub(super) fn inside(path: &str) -> &Path {
    Path::new(path.trim_end_matches('/'))
}
