//! Copie de travail, index, commits, bascules, merges et stash.

use std::path::Path;

use git2::build::CheckoutBuilder;
use git2::{
    AnnotatedCommit, BranchType, Commit, ErrorCode, IndexAddOption, ObjectType, Oid, ResetType,
    Signature, StashApplyOptions, StashFlags, Tree,
};

use super::diff::{inside, patch};
use super::{Ctx, Done, Fail, error, fatal, subject, unknown};

/// Fichiers que git écrit pendant un merge, un cherry-pick ou un revert.
const OPERATION_FILES: [&str; 5] = [
    "MERGE_HEAD",
    "MERGE_MODE",
    "MERGE_MSG",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
];

/// Bascule qui refuse d'écraser une modification locale.
pub(super) fn careful<'a>() -> CheckoutBuilder<'a> {
    let mut checkout = CheckoutBuilder::new();
    checkout.safe().recreate_missing(true);
    checkout
}

/// Écrit les conflits dans les fichiers, avec les marqueurs de git.
pub(super) fn with_conflicts<'a>() -> CheckoutBuilder<'a> {
    let mut checkout = careful();
    checkout.allow_conflicts(true).conflict_style_merge(true);
    checkout
}

fn overwritten(problem: git2::Error, by: &str) -> Fail {
    if problem.code() == ErrorCode::Conflict {
        error(format!(
            "Your local changes would be overwritten by {by}. \
             Please commit your changes or stash them before you {by}."
        ))
    } else {
        problem.into()
    }
}

impl Ctx {
    pub(super) fn add(&self, args: &[&str]) -> Done {
        let mut index = self.repo.index()?;
        match args {
            ["--all"] => index.add_all(["*"], IndexAddOption::DEFAULT, None)?,
            ["--", paths @ ..] => {
                for path in paths {
                    self.add_path(&mut index, path)?;
                }
            }
            _ => return Err(unknown("add", args)),
        }
        index.write()?;
        Ok(String::new())
    }

    fn add_path(&self, index: &mut git2::Index, path: &str) -> Done<()> {
        let relative = inside(path);
        let file = self.top()?.join(relative);
        let known =
            |index: &git2::Index| (0..4).any(|stage| index.get_path(relative, stage).is_some());
        if file.is_dir() {
            index.add_all([relative], IndexAddOption::DISABLE_PATHSPEC_MATCH, None)?;
        } else if std::fs::symlink_metadata(&file).is_ok() {
            if !known(index) && self.repo.is_path_ignored(relative)? {
                return Err(error(format!(
                    "The following paths are ignored by one of your .gitignore files: {path}"
                )));
            }
            index.add_path(relative)?;
        } else if known(index) {
            remove_entry(index, relative)?;
        } else {
            return Err(fatal(format!("pathspec '{path}' did not match any files")));
        }
        Ok(())
    }

    pub(super) fn remove(&self, args: &[&str]) -> Done {
        let ["--quiet", "--force", "--", path] = args else {
            return Err(unknown("rm", args));
        };
        let relative = inside(path);
        let mut index = self.repo.index()?;
        if !(0..4).any(|stage| index.get_path(relative, stage).is_some()) {
            return Err(fatal(format!("pathspec '{path}' did not match any files")));
        }
        remove_entry(&mut index, relative)?;
        index.write()?;
        self.delete_file(relative)?;
        Ok(String::new())
    }

    /// Supprime un fichier et les dossiers qu'il laisse vides.
    fn delete_file(&self, relative: &Path) -> Done<()> {
        let top = self.top()?;
        match std::fs::remove_file(top.join(relative)) {
            Err(problem) if problem.kind() != std::io::ErrorKind::NotFound => {
                return Err(problem.into());
            }
            _ => {}
        }
        for folder in relative.ancestors().skip(1) {
            // `remove_dir` refuse un dossier qui contient encore quelque chose.
            if folder.as_os_str().is_empty() || std::fs::remove_dir(top.join(folder)).is_err() {
                break;
            }
        }
        Ok(())
    }

    pub(super) fn restore(&self, args: &[&str]) -> Done {
        let ["--worktree", "--", paths @ ..] = args else {
            return Err(unknown("restore", args));
        };
        let index = self.repo.index()?;
        let mut checkout = CheckoutBuilder::new();
        checkout.force().disable_pathspec_match(true);
        for path in paths {
            let folder = format!("{}/", path.trim_end_matches('/'));
            let known = index.get_path(inside(path), 0).is_some()
                || index
                    .iter()
                    .any(|entry| entry.path.starts_with(folder.as_bytes()));
            if !known {
                return Err(error(format!(
                    "pathspec '{path}' did not match any file(s) known to git"
                )));
            }
            checkout.path(inside(path));
        }
        self.repo.checkout_index(None, Some(&mut checkout))?;
        Ok(String::new())
    }

    pub(super) fn reset(&self, args: &[&str]) -> Done {
        let kind = match args {
            ["--quiet", "HEAD", "--", paths @ ..] => {
                let head = self.head()?.map(Commit::into_object);
                self.repo
                    .reset_default(head.as_ref(), paths.iter().map(|path| inside(path)))?;
                return Ok(String::new());
            }
            ["--keep", target] => {
                let target = self.commit_of(target)?;
                self.go_to(&target, "reset")?;
                self.move_head(target.id(), &format!("reset: moving to {}", target.id()))?;
                self.repo
                    .reset(target.as_object(), ResetType::Mixed, None)?;
                return Ok(String::new());
            }
            ["--quiet", "--soft", _] => ResetType::Soft,
            ["--quiet", "--mixed", _] => ResetType::Mixed,
            ["--quiet", "--hard", _] => ResetType::Hard,
            _ => return Err(unknown("reset", args)),
        };
        self.repo
            .reset(self.commit_of(args[2])?.as_object(), kind, None)?;
        Ok(String::new())
    }

    /// Met les fichiers à l'état d'un commit, sans toucher à HEAD.
    pub(super) fn go_to(&self, commit: &Commit<'_>, action: &str) -> Done<()> {
        self.repo
            .checkout_tree(commit.as_object(), Some(&mut careful()))
            .map_err(|problem| overwritten(problem, action))
    }

    /// Ramène à `tree` les fichiers que l'index ou un conflit ont changés, et eux seuls :
    /// les autres modifications locales restent.
    pub(super) fn undo_to(&self, tree: &Tree<'_>) -> Done<()> {
        let index = self.repo.index()?;
        let mut paths: Vec<Vec<u8>> = Vec::new();
        for entry in index.iter() {
            let path = Path::new(std::str::from_utf8(&entry.path).unwrap_or_default());
            let same = (entry.flags >> 12) & 3 == 0
                && tree
                    .get_path(path)
                    .is_ok_and(|old| old.id() == entry.id && old.filemode() as u32 == entry.mode);
            if !same {
                paths.push(entry.path);
            }
        }
        let gone = self.repo.diff_tree_to_index(Some(tree), None, None)?;
        for delta in gone.deltas() {
            if let Some(path) = delta.old_file().path_bytes() {
                paths.push(path.to_vec());
            }
        }
        paths.sort_unstable();
        paths.dedup();
        let mut checkout = CheckoutBuilder::new();
        checkout
            .force()
            .disable_pathspec_match(true)
            .update_index(false);
        let mut any = false;
        for path in &paths {
            let relative = Path::new(std::str::from_utf8(path).unwrap_or_default());
            if tree.get_path(relative).is_ok() {
                checkout.path(relative);
                any = true;
            } else {
                self.delete_file(relative)?;
            }
        }
        if any {
            self.repo
                .checkout_tree(tree.as_object(), Some(&mut checkout))?;
        }
        let mut index = self.repo.index()?;
        index.read_tree(tree)?;
        index.write()?;
        Ok(())
    }

    /// Fin d'un merge, d'un cherry-pick ou d'un revert.
    pub(super) fn forget_operation(&self) {
        for name in OPERATION_FILES {
            let _ = std::fs::remove_file(self.state(name));
        }
    }

    /// Arbre de l'index ; refuse un index encore en conflit.
    pub(super) fn index_tree(&self) -> Done<Tree<'_>> {
        let mut index = self.repo.index()?;
        // Un autre appel a pu l'écrire depuis l'ouverture du dépôt.
        index.read(false)?;
        if index.has_conflicts() {
            return Err(error(
                "Committing is not possible because you have unmerged files.",
            ));
        }
        let id = index.write_tree()?;
        Ok(self.repo.find_tree(id)?)
    }

    /// Crée un commit et y place la branche ; `label` commence la ligne de reflog.
    pub(super) fn save(
        &self,
        author: &Signature<'_>,
        message: &str,
        tree: &Tree<'_>,
        parents: &[&Commit<'_>],
        label: &str,
    ) -> Done<Oid> {
        let id = self
            .repo
            .commit(None, author, &self.me()?, message, tree, parents)?;
        self.move_head(id, &format!("{label}: {}", subject(message)))?;
        Ok(id)
    }

    pub(super) fn commit(&mut self, args: &[&str]) -> Done {
        let (mut message, mut amend, mut signoff, mut strip) = (None, false, false, false);
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            match *arg {
                "--quiet" | "--no-verify" => {}
                "-m" => message = rest.next().copied(),
                "--amend" => amend = true,
                "--signoff" => signoff = true,
                "--cleanup=strip" => strip = true,
                _ => return Err(unknown("commit", args)),
            }
        }
        let mut merged = Vec::new();
        self.repo
            .mergehead_foreach(|id| {
                merged.push(*id);
                true
            })
            .or_else(|problem| match problem.code() {
                ErrorCode::NotFound => Ok(()),
                _ => Err(problem),
            })?;
        let message = match message {
            Some(message) => message.to_owned(),
            None => std::fs::read_to_string(self.state("MERGE_MSG"))?,
        };
        let mut message = git2::message_prettify(message, strip.then_some(b'#'))?;
        if message.is_empty() {
            return Err(error("Aborting commit due to empty commit message."));
        }
        let me = self.me()?;
        if signoff {
            let line = format!(
                "Signed-off-by: {} <{}>",
                String::from_utf8_lossy(me.name_bytes()),
                String::from_utf8_lossy(me.email_bytes())
            );
            let last = message.lines().last().unwrap_or_default().to_owned();
            if last != line {
                // Les signatures se suivent ; un corps de message en est séparé.
                if message.lines().count() < 2 || !last.contains("-by: ") {
                    message.push('\n');
                }
                message.push_str(&line);
                message.push('\n');
            }
        }
        let tree = self.index_tree()?;
        let head = self.head()?;
        if amend {
            let head = head.ok_or_else(|| fatal("You have nothing to amend."))?;
            let parents: Vec<Commit<'_>> = head.parents().collect();
            let parents: Vec<&Commit<'_>> = parents.iter().collect();
            let author = head.author();
            self.save(&author, &message, &tree, &parents, "commit (amend)")?;
            return Ok(String::new());
        }
        let same = match &head {
            Some(head) => head.tree_id() == tree.id(),
            None => tree.is_empty(),
        };
        if same && merged.is_empty() {
            return Err(Fail {
                code: 1,
                text: if self.files_clean()? {
                    "nothing to commit, working tree clean".to_owned()
                } else {
                    "no changes added to commit".to_owned()
                },
            });
        }
        let author = match self.repo.refname_to_id("CHERRY_PICK_HEAD") {
            Ok(id) => self.repo.find_commit(id)?.author().to_owned(),
            Err(_) => me,
        };
        let label = match (&head, merged.is_empty()) {
            (None, _) => "commit (initial)",
            (_, false) => "commit (merge)",
            _ => "commit",
        };
        let mut parents: Vec<Commit<'_>> = head.into_iter().collect();
        for id in &merged {
            parents.push(self.repo.find_commit(*id)?);
        }
        let parents: Vec<&Commit<'_>> = parents.iter().collect();
        self.save(&author, &message, &tree, &parents, label)?;
        self.forget_operation();
        Ok(String::new())
    }

    pub(super) fn switch(&self, args: &[&str]) -> Done {
        if self.repo.index()?.has_conflicts() {
            return Err(error("you need to resolve your current index first"));
        }
        for (file, name) in [
            ("MERGE_HEAD", "merging"),
            ("CHERRY_PICK_HEAD", "cherry-picking"),
            ("REVERT_HEAD", "reverting"),
            ("rebase-merge", "rebasing"),
        ] {
            if self.state(file).exists() {
                return Err(fatal(format!("cannot switch branch while {name}")));
            }
        }
        match args {
            ["--detach", target] => {
                let commit = self.commit_of(target)?;
                self.go_to(&commit, "checkout")?;
                self.repo.set_head_detached(commit.id())?;
            }
            ["-c", name, start @ ..] => {
                let refname = format!("refs/heads/{name}");
                if !git2::Reference::is_valid_name(&refname) {
                    return Err(fatal(format!("'{name}' is not a valid branch name")));
                }
                if self.repo.find_reference(&refname).is_ok() {
                    return Err(fatal(format!("a branch named '{name}' already exists")));
                }
                let commit = match start {
                    [start] => {
                        let commit = self.commit_of(start)?;
                        self.go_to(&commit, "checkout")?;
                        Some(commit)
                    }
                    _ => self.head()?,
                };
                match commit {
                    Some(commit) => {
                        self.repo.branch(name, &commit, false)?;
                        self.repo.set_head(&refname)?;
                    }
                    // Dépôt sans commit : seul le nom de la future branche change.
                    None => {
                        self.repo
                            .reference_symbolic("HEAD", &refname, true, "checkout")?;
                    }
                }
            }
            [name] => {
                if self.repo.find_branch(name, BranchType::Local).is_err() {
                    self.track_remote(name)?;
                }
                let refname = format!("refs/heads/{name}");
                self.go_to(&self.commit_of(&refname)?, "checkout")?;
                self.repo.set_head(&refname)?;
            }
            _ => return Err(unknown("switch", args)),
        }
        Ok(String::new())
    }

    /// Branche locale créée d'après la seule branche distante de ce nom.
    fn track_remote(&self, name: &str) -> Done<()> {
        let mut found = Vec::new();
        for remote in self.repo.remotes()?.iter().flatten().flatten() {
            let full = format!("{remote}/{name}");
            if let Ok(branch) = self.repo.find_branch(&full, BranchType::Remote) {
                found.push((full, branch.get().peel_to_commit()?));
            }
        }
        let [(upstream, commit)] = found.as_slice() else {
            return Err(fatal(format!("invalid reference: {name}")));
        };
        let mut branch = self.repo.branch(name, commit, false)?;
        branch.set_upstream(Some(upstream))?;
        Ok(())
    }

    pub(super) fn merge(&self, args: &[&str]) -> Done {
        let (no_ff, name) = match args {
            ["--abort"] => {
                if !self.state("MERGE_HEAD").exists() {
                    return Err(fatal("There is no merge to abort (MERGE_HEAD missing)."));
                }
                self.undo_to(&self.head_tree()?)?;
                self.forget_operation();
                return Ok(String::new());
            }
            ["--no-ff", name] => (true, *name),
            [name] => (false, *name),
            _ => return Err(unknown("merge", args)),
        };
        let what = if self.repo.find_branch(name, BranchType::Local).is_ok() {
            format!("branch '{name}'")
        } else if self.repo.find_branch(name, BranchType::Remote).is_ok() {
            format!("remote-tracking branch '{name}'")
        } else {
            format!("commit '{name}'")
        };
        let other = self
            .commit_of(name)
            .map_err(|_| error(format!("merge: {name} - not something we can merge")))?;
        self.merge_commit(&other, no_ff, &what, &format!("merge {name}"))
    }

    /// Fusionne `other` dans la branche courante ; `label` commence la ligne de reflog.
    pub(super) fn merge_commit(
        &self,
        other: &Commit<'_>,
        no_ff: bool,
        what: &str,
        label: &str,
    ) -> Done {
        if self.state("MERGE_HEAD").exists() {
            return Err(fatal(
                "You have not concluded your merge (MERGE_HEAD exists).",
            ));
        }
        let Some(head) = self.head()? else {
            self.go_to(other, "merge")?;
            self.move_head(other.id(), &format!("{label}: Fast-forward"))?;
            return Ok(String::new());
        };
        if head.id() == other.id() || self.repo.graph_descendant_of(head.id(), other.id())? {
            return Ok("Already up to date.\n".to_owned());
        }
        if !no_ff && self.repo.graph_descendant_of(other.id(), head.id())? {
            self.go_to(other, "merge")?;
            self.move_head(other.id(), &format!("{label}: Fast-forward"))?;
            return Ok("Fast-forward\n".to_owned());
        }
        if !self.index_clean()? {
            return Err(error(
                "Your local changes would be overwritten by merge. \
                 Please commit your changes or stash them before you merge.",
            ));
        }
        self.repo
            .merge_base(head.id(), other.id())
            .map_err(|_| fatal("refusing to merge unrelated histories"))?;
        let annotated: AnnotatedCommit<'_> = self.repo.find_annotated_commit(other.id())?;
        let done = self
            .repo
            .merge(&[&annotated], None, Some(&mut with_conflicts()));
        if let Err(problem) = done {
            self.forget_operation();
            return Err(overwritten(problem, "merge"));
        }
        let into = match self.current_branch() {
            Ok(branch) if branch != "main" && branch != "master" => format!(" into {branch}"),
            _ => String::new(),
        };
        let message = format!("Merge {what}{into}\n");
        self.stop_on_conflicts(&message, "merge")?;
        let tree = self.index_tree()?;
        self.save(
            &self.me()?,
            &message,
            &tree,
            &[&head, other],
            &format!("{label}: Merge made by the 'ort' strategy"),
        )?;
        self.forget_operation();
        Ok(String::new())
    }

    /// Des conflits : le message attend dans `MERGE_MSG`, et la commande échoue.
    pub(super) fn stop_on_conflicts(&self, message: &str, what: &str) -> Done<()> {
        let files = self.unmerged()?;
        if files.is_empty() {
            return Ok(());
        }
        let mut text = message.trim_end().to_owned();
        text.push_str("\n\n# Conflicts:\n");
        for (path, _) in &files {
            text.push_str(&format!("#\t{path}\n"));
        }
        std::fs::write(self.state("MERGE_MSG"), text)?;
        let names: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
        Err(error(format!(
            "could not {what} without conflicts; fix them and then commit the result: {}",
            names.join(", ")
        )))
    }

    pub(super) fn stash(&mut self, args: &[&str]) -> Done<Vec<u8>> {
        let position = |rest: &[&str]| -> Done<usize> {
            match rest {
                [] => Ok(0),
                [name] => name
                    .trim_start_matches("stash@{")
                    .trim_end_matches('}')
                    .parse()
                    .map_err(|_| fatal(format!("'{name}' is not a stash reference"))),
                _ => Err(unknown("stash", rest)),
            }
        };
        match args {
            ["push", "-q", rest @ ..] => self.stash_push(rest)?,
            ["list", format] => {
                let format = format
                    .strip_prefix("--format=")
                    .ok_or_else(|| unknown("stash", args))?;
                if self.repo.find_reference("refs/stash").is_ok() {
                    return Ok(self
                        .reflog_of("refs/stash", format, usize::MAX)?
                        .into_bytes());
                }
            }
            ["show", "-p", name] => {
                let commit = self.stash_commit(position(&[name])?)?;
                let diff = self.repo.diff_tree_to_tree(
                    Some(&commit.parent(0)?.tree()?),
                    Some(&commit.tree()?),
                    None,
                )?;
                return patch(&diff);
            }
            [action @ ("apply" | "pop"), "-q", rest @ ..] => {
                let index = position(rest)?;
                self.stash_commit(index)?;
                let mut options = StashApplyOptions::new();
                options.checkout_options(with_conflicts());
                self.repo
                    .stash_apply(index, Some(&mut options))
                    .map_err(|problem| overwritten(problem, "merge"))?;
                if !self.unmerged()?.is_empty() {
                    // Comme git : l'entrée reste dans la pile tant qu'il y a un conflit.
                    return Err(error("conflicts while applying; the stash entry is kept"));
                }
                if *action == "pop" {
                    self.repo.stash_drop(index)?;
                }
            }
            ["drop", "-q", rest @ ..] => {
                let index = position(rest)?;
                self.stash_commit(index)?;
                self.repo.stash_drop(index)?;
            }
            _ => return Err(unknown("stash", args)),
        }
        Ok(Vec::new())
    }

    fn stash_push(&mut self, args: &[&str]) -> Done<()> {
        let (untracked, message) = match args {
            [] => (false, None),
            ["-m", message] => (false, Some(*message)),
            ["--include-untracked"] => (true, None),
            ["--include-untracked", "-m", message] => (true, Some(*message)),
            _ => return Err(unknown("stash", args)),
        };
        if self.head()?.is_none() {
            return Err(error("You do not have the initial commit yet"));
        }
        // git met de côté même sans identité configurée.
        let me = self
            .me()
            .or_else(|_| Signature::now("git", "git@stash").map_err(Fail::from))?;
        let flags = untracked.then_some(StashFlags::INCLUDE_UNTRACKED);
        match self.repo.stash_save2(&me, message, flags) {
            // Rien à mettre de côté : pas une erreur pour git.
            Err(problem) if problem.code() == ErrorCode::NotFound => Ok(()),
            other => Ok(other.map(drop)?),
        }
    }

    fn stash_commit(&self, index: usize) -> Done<Commit<'_>> {
        let missing = || error(format!("stash@{{{index}}} is not a valid reference"));
        let log = self.repo.reflog("refs/stash")?;
        let id = log.get(index).ok_or_else(missing)?.id_new();
        Ok(self
            .repo
            .find_object(id, Some(ObjectType::Commit))?
            .peel_to_commit()?)
    }
}

/// Oublie un fichier de l'index, conflit compris.
fn remove_entry(index: &mut git2::Index, path: &Path) -> Done<()> {
    let _ = index.conflict_remove(path);
    if index.get_path(path, 0).is_some() {
        index.remove(path, 0)?;
    }
    Ok(())
}
