//! Commits rejoués un par un : cherry-pick, revert et rebase.

use std::path::{Path, PathBuf};

use git2::{CherrypickOptions, Commit, DiffOptions, Oid, RevertOptions, Signature};

use super::work::with_conflicts;
use super::{Ctx, Done, error, fatal, subject, unknown};

/// Ligne de la todo list d'un rebase.
struct Step {
    action: String,
    commit: Oid,
}

impl Step {
    fn parse(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        let action = words.next().filter(|word| !word.starts_with('#'))?;
        Some(Step {
            action: action.to_owned(),
            commit: Oid::from_str(words.next()?).ok()?,
        })
    }
}

impl Ctx {
    pub(super) fn pick(&self, command: &str, args: &[&str]) -> Done {
        let revert = command == "revert";
        let file = if revert {
            "REVERT_HEAD"
        } else {
            "CHERRY_PICK_HEAD"
        };
        let pending = || -> Done<Commit<'_>> {
            let id = std::fs::read_to_string(self.state(file))
                .map_err(|_| error(format!("no {command} in progress")))?;
            Ok(self.repo.find_commit(Oid::from_str(id.trim())?)?)
        };
        match args {
            ["--skip" | "--abort"] => {
                pending()?;
                self.undo_to(&self.head_tree()?)?;
                self.forget_operation();
            }
            ["--continue"] => {
                let commit = pending()?;
                self.save_pick(&commit, revert)?;
            }
            [id] | ["--no-edit", id] => {
                let commit = self.commit_of(id)?;
                self.replay(&commit, revert, command)?;
                self.stop_on_conflicts(&replayed_message(&commit, revert), command)?;
                self.save_pick(&commit, revert)?;
            }
            _ => return Err(unknown(command, args)),
        }
        Ok(String::new())
    }

    /// Applique un commit (ou son inverse) aux fichiers et à l'index.
    fn replay(&self, commit: &Commit<'_>, revert: bool, what: &str) -> Done<()> {
        if !self.index_clean()? {
            return Err(error(format!(
                "your local changes would be overwritten by {what}."
            )));
        }
        let done = if revert {
            let mut options = RevertOptions::new();
            options.checkout_builder(with_conflicts());
            self.repo.revert(commit, Some(&mut options))
        } else {
            let mut options = CherrypickOptions::new();
            options.checkout_builder(with_conflicts());
            self.repo.cherrypick(commit, Some(&mut options))
        };
        done.map_err(|problem| {
            self.forget_operation();
            error(format!("could not apply the commit: {}", problem.message()))
        })
    }

    fn save_pick(&self, commit: &Commit<'_>, revert: bool) -> Done<()> {
        let head = self
            .head()?
            .ok_or_else(|| fatal("your current branch does not have any commits yet"))?;
        let tree = self.index_tree()?;
        if tree.id() == head.tree_id() {
            return Err(error(
                "The previous cherry-pick is now empty, possibly due to conflict resolution.",
            ));
        }
        let (author, label): (Signature<'_>, _) = if revert {
            (self.me()?, "revert")
        } else {
            (commit.author().to_owned(), "cherry-pick")
        };
        let message = replayed_message(commit, revert);
        self.save(&author, &message, &tree, &[&head], label)?;
        self.forget_operation();
        Ok(())
    }

    // -------------------------------------------------------------- rebase

    /// Dossier d'état, au même endroit et au même format que celui de git.
    fn rebase_dir(&self) -> PathBuf {
        self.state("rebase-merge")
    }

    pub(super) fn rebase(&self, args: &[&str]) -> Done {
        match args {
            ["--continue"] => {
                let done = read(&self.rebase_dir().join("done"))?;
                let step = done
                    .lines()
                    .rev()
                    .find_map(Step::parse)
                    .ok_or_else(|| fatal("No rebase in progress?"))?;
                if self.repo.index()?.has_conflicts() {
                    return Err(error("Committing is not possible: unmerged files."));
                }
                // Un commit déjà enregistré à la main laisse l'index égal à HEAD.
                self.settle(&step)?;
                self.play()?;
            }
            ["--abort"] => {
                let start = read(&self.rebase_dir().join("orig-head"))?;
                let start = self.repo.find_commit(Oid::from_str(start.trim())?)?;
                self.undo_to(&self.head_tree()?)?;
                self.go_to(&start, "rebase")?;
                self.forget_operation();
                self.leave(start.id(), "rebase (abort): returning to")?;
            }
            ["--interactive", "--no-autosquash", base] => {
                let base = self.commit_of(base)?;
                let todo = read(&self.state("uf-rebase").join("todo"))?;
                let steps = todo.lines().filter_map(Step::parse).collect();
                self.start(&base, steps)?;
            }
            [onto] if !onto.starts_with('-') => self.rebase_onto(&self.commit_of(onto)?)?,
            _ => return Err(unknown("rebase", args)),
        }
        Ok(String::new())
    }

    /// Rejoue sur `onto` les commits de HEAD qu'il n'a pas encore.
    pub(super) fn rebase_onto(&self, onto: &Commit<'_>) -> Done<()> {
        let head = self
            .head()?
            .ok_or_else(|| fatal("your current branch does not have any commits yet"))?;
        let between = |from: Oid, to: Oid| -> Done<Vec<Commit<'_>>> {
            let mut walk = self.repo.revwalk()?;
            walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::REVERSE)?;
            walk.push(to)?;
            walk.hide(from)?;
            walk.map(|id| Ok(self.repo.find_commit(id?)?)).collect()
        };
        let commits = between(onto.id(), head.id())?;
        let linear = commits.iter().all(|commit| commit.parent_count() < 2);
        let base = self.repo.merge_base(head.id(), onto.id()).ok();
        if base == Some(onto.id()) && linear {
            return Ok(());
        }
        // Un commit déjà repris de l'autre côté ne donnerait qu'un commit vide.
        let mut taken = Vec::new();
        for commit in between(head.id(), onto.id())? {
            taken.extend(self.patch_id(&commit)?);
        }
        let mut steps = Vec::new();
        for commit in commits.iter().filter(|commit| commit.parent_count() < 2) {
            if !self.patch_id(commit)?.is_some_and(|id| taken.contains(&id)) {
                steps.push(Step {
                    action: "pick".to_owned(),
                    commit: commit.id(),
                });
            }
        }
        self.start(onto, steps)
    }

    /// Empreinte du changement d'un commit ; aucune pour un merge.
    fn patch_id(&self, commit: &Commit<'_>) -> Done<Option<Oid>> {
        if commit.parent_count() > 1 {
            return Ok(None);
        }
        let before = match commit.parent(0) {
            Ok(parent) => parent.tree()?,
            Err(_) => self.empty_tree()?,
        };
        let diff = self.repo.diff_tree_to_tree(
            Some(&before),
            Some(&commit.tree()?),
            Some(&mut DiffOptions::new()),
        )?;
        Ok(Some(diff.patchid(None)?))
    }

    fn start(&self, onto: &Commit<'_>, steps: Vec<Step>) -> Done<()> {
        let dir = self.rebase_dir();
        if dir.exists() {
            return Err(fatal(
                "It seems that there is already a rebase in progress.",
            ));
        }
        if !self.files_clean()? {
            return Err(error("cannot rebase: You have unstaged changes."));
        }
        if !self.index_clean()? {
            return Err(error(
                "cannot rebase: Your index contains uncommitted changes.",
            ));
        }
        let head = self
            .head()?
            .ok_or_else(|| fatal("your current branch does not have any commits yet"))?;
        let name = match self.current_branch() {
            Ok(branch) => format!("refs/heads/{branch}"),
            Err(_) => "detached HEAD".to_owned(),
        };
        self.go_to(onto, "rebase")?;
        std::fs::create_dir_all(&dir)?;
        let todo: String = steps
            .iter()
            .map(|step| format!("{} {}\n", step.action, step.commit))
            .collect();
        for (file, text) in [
            ("head-name", format!("{name}\n")),
            ("orig-head", format!("{}\n", head.id())),
            ("onto", format!("{}\n", onto.id())),
            ("git-rebase-todo", todo),
            ("done", String::new()),
            ("end", format!("{}\n", steps.len())),
            ("msgnum", "0\n".to_owned()),
            ("interactive", String::new()),
        ] {
            std::fs::write(dir.join(file), text)?;
        }
        std::fs::write(self.state("ORIG_HEAD"), format!("{}\n", head.id()))?;
        let log = format!("rebase (start): checkout {}", onto.id());
        self.repo.reference("HEAD", onto.id(), true, &log)?;
        self.play()
    }

    /// Joue les étapes restantes ; un conflit s'arrête là, avec l'état écrit.
    fn play(&self) -> Done<()> {
        let dir = self.rebase_dir();
        loop {
            let todo = read(&dir.join("git-rebase-todo"))?;
            let mut lines = todo.lines().skip_while(|line| Step::parse(line).is_none());
            let Some(line) = lines.next() else {
                break;
            };
            let mut done = read(&dir.join("done"))?;
            done.push_str(line);
            done.push('\n');
            let rest: String = lines.map(|line| format!("{line}\n")).collect();
            std::fs::write(dir.join("msgnum"), format!("{}\n", done.lines().count()))?;
            std::fs::write(dir.join("done"), done)?;
            std::fs::write(dir.join("git-rebase-todo"), rest)?;
            if let Some(step) = Step::parse(line) {
                self.step(&step)?;
            }
        }
        let head = self.head()?.ok_or_else(|| fatal("HEAD is missing"))?.id();
        self.leave(head, "rebase (finish): returning to")
    }

    fn step(&self, step: &Step) -> Done<()> {
        if step.action == "drop" {
            return Ok(());
        }
        let commit = self.repo.find_commit(step.commit)?;
        let head = self.head()?.ok_or_else(|| fatal("HEAD is missing"))?;
        let follows = commit.parent_count() == 1 && commit.parent_id(0)? == head.id();
        if follows && matches!(step.action.as_str(), "pick" | "reword") {
            self.go_to(&commit, "rebase")?;
            let log = format!("rebase (pick): {}", subject(&message_of(&commit)));
            self.move_head(commit.id(), &log)?;
            if step.action == "reword" {
                self.amend(&self.next_message()?, "rebase (reword)")?;
            }
            return Ok(());
        }
        self.replay(&commit, false, "rebase")?;
        self.stop_on_conflicts(&message_of(&commit), "rebase")?;
        self.settle(step)
    }

    /// Enregistre l'étape une fois l'index prêt.
    fn settle(&self, step: &Step) -> Done<()> {
        let commit = self.repo.find_commit(step.commit)?;
        let head = self.head()?.ok_or_else(|| fatal("HEAD is missing"))?;
        let message = match step.action.as_str() {
            "reword" => self.next_message()?,
            _ => message_of(&commit),
        };
        let tree = self.index_tree()?;
        match step.action.as_str() {
            "squash" => self.amend(
                &format!("{}\n\n{message}", message_of(&head).trim_end()),
                "rebase (squash)",
            )?,
            "fixup" => self.amend(&message_of(&head), "rebase (fixup)")?,
            // Un commit devenu vide disparaît, comme avec `--empty=drop`.
            _ if tree.id() == head.tree_id() => {}
            action => {
                let label = format!("rebase ({action})");
                self.save(&commit.author(), &message, &tree, &[&head], &label)?;
            }
        }
        self.forget_operation();
        Ok(())
    }

    /// Remplace le commit de HEAD par un autre qui prend aussi l'index.
    fn amend(&self, message: &str, label: &str) -> Done<()> {
        let head = self.head()?.ok_or_else(|| fatal("HEAD is missing"))?;
        let parents: Vec<Commit<'_>> = head.parents().collect();
        let parents: Vec<&Commit<'_>> = parents.iter().collect();
        let message = git2::message_prettify(message, None)?;
        self.save(
            &head.author(),
            &message,
            &self.index_tree()?,
            &parents,
            label,
        )?;
        Ok(())
    }

    /// Prochain message de `reword` du plan (voir [`crate::rebase`]).
    fn next_message(&self) -> Done {
        let dir = self.state("uf-rebase");
        let number: u32 = read(&dir.join("next"))?.trim().parse().unwrap_or(0);
        let message = read(&dir.join(format!("msg-{number}")))?;
        std::fs::write(dir.join("next"), format!("{}\n", number + 1))?;
        Ok(git2::message_prettify(message, None)?)
    }

    /// Fin ou abandon : la branche de départ, placée sur `id`, redevient courante.
    fn leave(&self, id: Oid, log: &str) -> Done<()> {
        let dir = self.rebase_dir();
        let name = read(&dir.join("head-name"))?.trim().to_owned();
        if name.starts_with("refs/heads/") {
            let log = format!("{log} {name}");
            self.repo.reference(&name, id, true, &log)?;
            self.repo.reference_symbolic("HEAD", &name, true, &log)?;
        } else {
            self.repo
                .reference("HEAD", id, true, &format!("{log} {id}"))?;
        }
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}

fn read(path: &Path) -> Done {
    std::fs::read_to_string(path).map_err(|_| fatal("No rebase in progress?"))
}

fn message_of(commit: &Commit<'_>) -> String {
    String::from_utf8_lossy(commit.message_bytes()).into_owned()
}

fn replayed_message(commit: &Commit<'_>, revert: bool) -> String {
    let message = message_of(commit);
    if revert {
        format!(
            "Revert \"{}\"\n\nThis reverts commit {}.\n",
            subject(&message),
            commit.id()
        )
    } else {
        message
    }
}
