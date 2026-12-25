//! Lecture : révisions, historique, références, objets.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use git2::{BranchType, Commit, Delta, Oid, Reference, Sort, TreeWalkMode, TreeWalkResult};

use super::{Ctx, Done, Fail, error, fatal, real, silent, text, unknown};

/// Commits d'une page ou d'une plage, avant tri.
#[derive(Default)]
struct Walk<'a> {
    revisions: Vec<&'a str>,
    hidden: Vec<&'a str>,
    skip: usize,
    limit: Option<usize>,
    format: &'a str,
    names: bool,
    no_walk: bool,
    graph: bool,
    branches: bool,
    not_remotes: bool,
    path: Option<&'a str>,
}

impl<'a> Walk<'a> {
    fn parse(command: &str, args: &[&'a str]) -> Done<Self> {
        let mut walk = Walk {
            format: "%h %s",
            ..Walk::default()
        };
        let mut negative = false;
        let mut rest = args.iter().copied();
        let number = |value: Option<&str>| -> Done<usize> {
            value
                .and_then(|value| value.parse().ok())
                .ok_or_else(|| fatal("not a number"))
        };
        while let Some(arg) = rest.next() {
            match arg {
                "--topo-order" => walk.graph = true,
                "--oneline" | "--follow" | "-M" | "--date=unix" => {}
                "--name-status" => walk.names = true,
                "--no-walk=unsorted" => walk.no_walk = true,
                "--branches" => walk.branches = true,
                "--not" => negative = true,
                "--remotes" if negative => walk.not_remotes = true,
                "--skip" => walk.skip = number(rest.next())?,
                "-n" => walk.limit = Some(number(rest.next())?),
                "-1" => walk.limit = Some(1),
                "--" => walk.path = rest.next(),
                _ => {
                    if let Some(format) = arg.strip_prefix("--format=") {
                        walk.format = format;
                    } else if arg.starts_with('-') {
                        return Err(unknown(command, args));
                    } else if negative {
                        walk.hidden.push(arg);
                    } else {
                        walk.revisions.push(arg);
                    }
                }
            }
        }
        Ok(walk)
    }
}

impl Ctx {
    pub(super) fn rev_parse(&self, args: &[&str]) -> Done {
        match args {
            ["--show-toplevel"] => Ok(text(self.top()?)),
            ["--show-prefix"] => {
                let (dir, top) = (real(&self.dir), real(self.top()?));
                let inside = dir.strip_prefix(&top).unwrap_or(Path::new(""));
                Ok(inside
                    .components()
                    .map(|part| format!("{}/", part.as_os_str().to_string_lossy()))
                    .collect())
            }
            ["--git-dir" | "--absolute-git-dir"] => Ok(text(self.repo.path())),
            ["--abbrev-ref", "--symbolic-full-name", "@{u}"] => {
                let name = self.upstream(&self.current_branch()?)?;
                Ok(short_name(&name).to_owned())
            }
            ["--verify", "-q" | "--quiet", spec] => {
                Ok(self.find(spec).map_err(|_| silent())?.id().to_string())
            }
            ["--verify", spec] => self
                .find(spec)
                .map(|object| object.id().to_string())
                .map_err(|_| fatal("Needed a single revision")),
            [spec] if !spec.starts_with('-') => Ok(self.find(spec)?.id().to_string()),
            _ => Err(unknown("rev-parse", args)),
        }
    }

    /// Référence suivie par une branche locale (`refs/remotes/origin/main`).
    pub(super) fn upstream(&self, branch: &str) -> Done {
        let name = self
            .repo
            .branch_upstream_name(&format!("refs/heads/{branch}"))
            .map_err(|_| fatal(format!("no upstream configured for branch '{branch}'")))?;
        Ok(String::from_utf8_lossy(&name).into_owned())
    }

    /// Commits de `walk`, enfants avant parents, sauf ordre demandé.
    fn commits(&self, walk: &Walk<'_>) -> Done<Vec<Oid>> {
        if walk.no_walk {
            return walk
                .revisions
                .iter()
                .map(|spec| Ok(self.commit_of(spec)?.id()))
                .collect();
        }
        let mut revwalk = self.repo.revwalk()?;
        revwalk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
        if walk.branches {
            revwalk.push_glob("refs/heads")?;
        }
        if walk.not_remotes {
            revwalk.hide_glob("refs/remotes")?;
        }
        if walk.revisions.is_empty() && !walk.branches {
            let head = self
                .head()?
                .ok_or_else(|| fatal("your current branch does not have any commits yet"))?;
            revwalk.push(head.id())?;
        }
        for spec in &walk.revisions {
            if let Some((from, to)) = spec.split_once("...") {
                let (from, to) = (self.commit_of(from)?.id(), self.commit_of(to)?.id());
                revwalk.push(from)?;
                revwalk.push(to)?;
                for base in self.repo.merge_bases(from, to)?.iter() {
                    revwalk.hide(*base)?;
                }
            } else if let Some((from, to)) = spec.split_once("..") {
                revwalk.push(self.commit_of(to)?.id())?;
                revwalk.hide(self.commit_of(from)?.id())?;
            } else {
                revwalk.push(self.commit_of(spec)?.id())?;
            }
        }
        for spec in &walk.hidden {
            revwalk.hide(self.commit_of(spec)?.id())?;
        }
        let limit = walk.limit.unwrap_or(usize::MAX);
        if walk.graph {
            let all = revwalk.collect::<Result<Vec<_>, _>>()?;
            let ordered = self.graph_order(&all)?;
            return Ok(ordered.into_iter().skip(walk.skip).take(limit).collect());
        }
        revwalk
            .skip(walk.skip)
            .take(limit)
            .map(|id| id.map_err(Fail::from))
            .collect()
    }

    /// Ordre de `git log --topo-order` : une branche se déroule en entier avant la
    /// suivante, le dernier parent d'une fusion d'abord. Celui de libgit2 les mélange.
    fn graph_order(&self, ids: &[Oid]) -> Done<Vec<Oid>> {
        let mut children: HashMap<Oid, usize> = ids.iter().map(|id| (*id, 0)).collect();
        for id in ids {
            for parent in self.repo.find_commit(*id)?.parent_ids() {
                if let Some(count) = children.get_mut(&parent) {
                    *count += 1;
                }
            }
        }
        let tips = ids.iter().rev().filter(|id| children[*id] == 0);
        let mut ready: Vec<Oid> = tips.copied().collect();
        let mut out = Vec::with_capacity(ids.len());
        while let Some(id) = ready.pop() {
            for parent in self.repo.find_commit(id)?.parent_ids() {
                if let Some(count) = children.get_mut(&parent) {
                    *count -= 1;
                    if *count == 0 {
                        ready.push(parent);
                    }
                }
            }
            out.push(id);
        }
        Ok(out)
    }

    pub(super) fn log(&self, args: &[&str]) -> Done {
        let walk = Walk::parse("log", args)?;
        let names = if walk.format.contains("%D") {
            self.decorations()?
        } else {
            HashMap::new()
        };
        if let (Some(path), true) = (walk.path, walk.names) {
            return self.log_file(&walk, path, &names);
        }
        let mut out = String::new();
        for id in self.commits(&walk)? {
            let commit = self.repo.find_commit(id)?;
            out.push_str(&self.row(walk.format, &commit, &names)?);
            out.push('\n');
        }
        Ok(out)
    }

    /// Commits qui changent un fichier, suivi à travers ses renommages.
    fn log_file(&self, walk: &Walk<'_>, path: &str, names: &HashMap<Oid, Vec<String>>) -> Done {
        let all = Walk {
            limit: None,
            revisions: walk.revisions.clone(),
            ..Walk::default()
        };
        let mut path = path.to_owned();
        let mut out = String::new();
        let mut left = walk.limit.unwrap_or(usize::MAX);
        for id in self.commits(&all)? {
            if left == 0 {
                break;
            }
            let commit = self.repo.find_commit(id)?;
            // Comme git : un commit de fusion ne montre pas de changement propre.
            if commit.parent_count() > 1 {
                continue;
            }
            let tree = commit.tree()?;
            let before = match commit.parent(0) {
                Ok(parent) => parent.tree()?,
                Err(_) => self.empty_tree()?,
            };
            let entry = |tree: &git2::Tree<'_>| {
                tree.get_path(Path::new(&path))
                    .ok()
                    .map(|entry| (entry.id(), entry.filemode()))
            };
            let (old, new) = (entry(&before), entry(&tree));
            if old == new {
                continue;
            }
            let change = match (old, new) {
                (Some(_), Some(_)) => format!("M\t{path}"),
                (Some(_), None) => format!("D\t{path}"),
                _ => {
                    let mut diff = self
                        .repo
                        .diff_tree_to_tree(Some(&before), Some(&tree), None)?;
                    diff.find_similar(None)?;
                    let source = diff
                        .deltas()
                        .filter(|delta| delta.status() == Delta::Renamed)
                        .find(|delta| delta.new_file().path() == Some(Path::new(&path)))
                        .and_then(|delta| Some(git_path(delta.old_file().path()?)));
                    match source {
                        Some(source) => {
                            let line = format!("R100\t{source}\t{path}");
                            path = source;
                            line
                        }
                        None => format!("A\t{path}"),
                    }
                }
            };
            let row = self.row(walk.format, &commit, names)?;
            let _ = write!(out, "{row}\n\n{change}\n");
            left -= 1;
        }
        Ok(out)
    }

    /// `git log --format` : les champs utilisés par la crate.
    fn row(&self, format: &str, commit: &Commit<'_>, names: &HashMap<Oid, Vec<String>>) -> Done {
        let author = commit.author();
        expand(format, |field| {
            Ok(Some(match field {
                "H" => commit.id().to_string(),
                "h" => self.short(commit.id())?,
                "P" => commit
                    .parent_ids()
                    .map(|id| id.to_string())
                    .collect::<Vec<_>>()
                    .join(" "),
                "an" => String::from_utf8_lossy(author.name_bytes()).into_owned(),
                "at" => author.when().seconds().to_string(),
                "s" => commit
                    .summary_bytes()
                    .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                    .unwrap_or_default(),
                "B" => String::from_utf8_lossy(commit.message_bytes()).into_owned(),
                "D" => names
                    .get(&commit.id())
                    .map(|names| names.join(", "))
                    .unwrap_or_default(),
                _ => return Ok(None),
            }))
        })
    }

    /// Noms (`%D`) de chaque commit : HEAD, tags, branches distantes, branches.
    fn decorations(&self) -> Done<HashMap<Oid, Vec<String>>> {
        let mut out: HashMap<Oid, Vec<String>> = HashMap::new();
        let current = self.current_branch().ok();
        if let Some(head) = self.head()? {
            let name = match &current {
                Some(branch) => format!("HEAD -> {branch}"),
                None => "HEAD".to_owned(),
            };
            out.entry(head.id()).or_default().push(name);
        }
        for kind in ["refs/tags/", "refs/remotes/", "refs/heads/"] {
            let mut names = self.names(kind)?;
            names.reverse();
            for name in names {
                let Ok(commit) = self.repo.find_reference(&name)?.peel_to_commit() else {
                    continue;
                };
                let short = short_name(&name);
                if kind == "refs/heads/" && current.as_deref() == Some(short) {
                    continue;
                }
                let tag = if kind == "refs/tags/" { "tag: " } else { "" };
                out.entry(commit.id())
                    .or_default()
                    .push(format!("{tag}{short}"));
            }
        }
        Ok(out)
    }

    /// Références sous `prefix`, triées.
    fn names(&self, prefix: &str) -> Done<Vec<String>> {
        let glob = format!("{}/*", prefix.trim_end_matches('/'));
        let mut out = Vec::new();
        for reference in self.repo.references_glob(&glob)? {
            if let Ok(name) = reference?.name() {
                out.push(name.to_owned());
            }
        }
        out.sort_unstable();
        Ok(out)
    }

    pub(super) fn reflog(&self, args: &[&str]) -> Done {
        let walk = Walk::parse("reflog", args)?;
        self.reflog_of("HEAD", walk.format, walk.limit.unwrap_or(usize::MAX))
    }

    pub(super) fn reflog_of(&self, name: &str, format: &str, limit: usize) -> Done {
        let log = self.repo.reflog(name)?;
        let mut out = String::new();
        for (index, entry) in log.iter().enumerate().take(limit) {
            let id = entry.id_new();
            let shown = name.strip_prefix("refs/").unwrap_or(name);
            let row = expand(format, |field| {
                Ok(Some(match field {
                    "H" => id.to_string(),
                    "h" => self.short(id)?,
                    "gs" => entry
                        .message()
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                        .to_owned(),
                    "gd" => format!("{shown}@{{{index}}}"),
                    "gD" => format!("{shown}@{{{}}}", entry.committer().when().seconds()),
                    "at" => self
                        .repo
                        .find_commit(id)?
                        .author()
                        .when()
                        .seconds()
                        .to_string(),
                    _ => return Ok(None),
                }))
            })?;
            out.push_str(&row);
            out.push('\n');
        }
        Ok(out)
    }

    pub(super) fn rev_list(&self, args: &[&str]) -> Done {
        if let ["--left-right", "--count", range] = args {
            let (left, right) = range
                .split_once("...")
                .ok_or_else(|| unknown("rev-list", args))?;
            let (ahead, behind) = self
                .repo
                .graph_ahead_behind(self.commit_of(left)?.id(), self.commit_of(right)?.id())?;
            return Ok(format!("{ahead}\t{behind}\n"));
        }
        let (count, args) = match args {
            ["--count", rest @ ..] => (true, rest),
            ["--reverse", rest @ ..] => (false, rest),
            _ => return Err(unknown("rev-list", args)),
        };
        let mut ids = self.commits(&Walk::parse("rev-list", args)?)?;
        if count {
            return Ok(format!("{}\n", ids.len()));
        }
        ids.reverse();
        Ok(ids.iter().map(|id| format!("{id}\n")).collect())
    }

    pub(super) fn for_each_ref(&self, args: &[&str]) -> Done {
        let [format, prefix] = args else {
            return Err(unknown("for-each-ref", args));
        };
        let format = format
            .strip_prefix("--format=")
            .ok_or_else(|| unknown("for-each-ref", args))?;
        let mut out = String::new();
        for name in self.names(prefix)? {
            out.push_str(&self.ref_row(format, &self.repo.find_reference(&name)?)?);
            out.push('\n');
        }
        Ok(out)
    }

    /// `%(…)` d'une référence.
    fn ref_row(&self, format: &str, reference: &Reference<'_>) -> Done {
        let name = String::from_utf8_lossy(reference.name_bytes()).into_owned();
        let id = reference
            .resolve()?
            .target()
            .ok_or_else(|| fatal(format!("bad ref {name}")))?;
        let object = self.repo.find_object(id, None)?;
        let local = name.strip_prefix("refs/heads/");
        let upstream = local.and_then(|branch| self.upstream(branch).ok());
        let mut out = String::new();
        let mut rest = format;
        while let Some(start) = rest.find("%(") {
            out.push_str(&rest[..start]);
            let end = rest[start..].find(')').ok_or_else(|| fatal("bad format"))? + start;
            let value = match &rest[start + 2..end] {
                "HEAD" => {
                    let current = self.current_branch().ok();
                    if local.is_some() && current.as_deref() == local {
                        "*".to_owned()
                    } else {
                        " ".to_owned()
                    }
                }
                "refname:short" | "refname:lstrip=2" => short_name(&name).to_owned(),
                "objecttype" => object
                    .kind()
                    .map(|kind| kind.str())
                    .unwrap_or("")
                    .to_owned(),
                "objectname" => id.to_string(),
                "*objectname" => match object.as_tag() {
                    Some(tag) => tag.target_id().to_string(),
                    None => String::new(),
                },
                "contents:subject" => {
                    let message = match (object.as_tag(), object.as_commit()) {
                        (Some(tag), _) => tag.message_bytes().unwrap_or_default(),
                        (_, Some(commit)) => commit.message_bytes(),
                        _ => &[],
                    };
                    super::subject(&String::from_utf8_lossy(message)).to_owned()
                }
                "upstream:short" => upstream
                    .as_deref()
                    .map(short_name)
                    .unwrap_or_default()
                    .to_owned(),
                "upstream:track,nobracket" => match &upstream {
                    Some(upstream) => self.track(id, upstream)?,
                    None => String::new(),
                },
                field => return Err(fatal(format!("unknown field name: {field}"))),
            };
            out.push_str(&value);
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn track(&self, id: Oid, upstream: &str) -> Done {
        let Ok(other) = self.repo.refname_to_id(upstream) else {
            return Ok("gone".to_owned());
        };
        let (ahead, behind) = self.repo.graph_ahead_behind(id, other)?;
        let mut parts = Vec::new();
        if ahead > 0 {
            parts.push(format!("ahead {ahead}"));
        }
        if behind > 0 {
            parts.push(format!("behind {behind}"));
        }
        Ok(parts.join(", "))
    }

    pub(super) fn branch(&self, args: &[&str]) -> Done {
        let local = |name: &str| {
            self.repo
                .find_branch(name, BranchType::Local)
                .map_err(|_| error(format!("branch '{name}' not found")))
        };
        match args {
            [format] if format.starts_with("--format=") => {
                let mut out = String::new();
                if self.repo.head_detached()?
                    && let Some(head) = self.head()?
                {
                    let row = format["--format=".len()..]
                        .replace("%(HEAD)", "*")
                        .replace(
                            "%(refname:short)",
                            &format!("(HEAD detached at {})", self.short(head.id())?),
                        )
                        .replace("%(upstream:short)", "")
                        .replace("%(upstream:track,nobracket)", "");
                    out = row + "\n";
                }
                out.push_str(&self.for_each_ref(&[format, "refs/heads"])?);
                return Ok(out);
            }
            [flag @ ("-d" | "-D"), name] => {
                let mut branch = local(name)?;
                if branch.is_head() {
                    return Err(error(format!(
                        "cannot delete branch '{name}' used by worktree"
                    )));
                }
                if *flag == "-d" && !self.merged(name)? {
                    return Err(error(format!("the branch '{name}' is not fully merged")));
                }
                branch.delete()?;
            }
            ["-m", old, new] => {
                local(old)?.rename(new, false)?;
            }
            ["--unset-upstream", name] => {
                self.upstream(name)?;
                local(name)?.set_upstream(None)?;
            }
            [upstream, rest @ ..] if upstream.starts_with("--set-upstream-to") => {
                let (upstream, rest) = match (upstream.split_once('='), rest) {
                    (Some((_, upstream)), rest) => (upstream, rest),
                    (None, [upstream, rest @ ..]) => (*upstream, rest),
                    _ => return Err(unknown("branch", args)),
                };
                let name = match rest {
                    [name] => (*name).to_owned(),
                    _ => self.current_branch()?,
                };
                local(&name)?.set_upstream(Some(upstream)).map_err(|_| {
                    fatal(format!(
                        "the requested upstream branch '{upstream}' does not exist"
                    ))
                })?;
            }
            _ => return Err(unknown("branch", args)),
        }
        Ok(String::new())
    }

    /// Supprimer la branche ne perd aucun commit : tous sont dans son suivi, ou dans HEAD.
    fn merged(&self, name: &str) -> Done<bool> {
        let tip = self.commit_of(&format!("refs/heads/{name}"))?.id();
        let other = match self.upstream(name).ok().map(|name| self.commit_of(&name)) {
            Some(Ok(commit)) => Some(commit.id()),
            _ => self.head()?.map(|commit| commit.id()),
        };
        Ok(match other {
            Some(other) => other == tip || self.repo.graph_descendant_of(other, tip)?,
            None => false,
        })
    }

    pub(super) fn tag(&self, args: &[&str]) -> Done {
        let target = |rest: &[&str]| match rest {
            [target] => self.find(target),
            _ => self.find("HEAD"),
        };
        let taken = |problem: git2::Error, name: &str| {
            if problem.code() == git2::ErrorCode::Exists {
                fatal(format!("tag '{name}' already exists"))
            } else {
                Fail::from(problem)
            }
        };
        match args {
            ["-d", name] => self
                .repo
                .tag_delete(name)
                .map_err(|_| error(format!("tag '{name}' not found.")))?,
            ["-a", name, "-m", message, rest @ ..] => {
                let message = git2::message_prettify(*message, None)?;
                self.repo
                    .tag(name, &target(rest)?, &self.me()?, &message, false)
                    .map_err(|problem| taken(problem, name))?;
            }
            [name, rest @ ..] if !name.starts_with('-') && rest.len() < 2 => {
                self.repo
                    .tag_lightweight(name, &target(rest)?, false)
                    .map_err(|problem| taken(problem, name))?;
            }
            _ => return Err(unknown("tag", args)),
        }
        Ok(String::new())
    }

    /// `cat-file --batch` : `<commit>:<chemin>`, `:<chemin>` (index) ou un identifiant.
    pub(super) fn cat_file(&self, input: &[u8]) -> Done<Vec<u8>> {
        let index = self.repo.index()?;
        let mut out = Vec::new();
        let input = String::from_utf8_lossy(input);
        for name in input.lines() {
            let id = match name.split_once(':') {
                Some(("", path)) => index.get_path(Path::new(path), 0).map(|entry| entry.id),
                Some((commit, path)) => self
                    .tree_of(commit)
                    .ok()
                    .and_then(|tree| tree.get_path(Path::new(path)).ok())
                    .map(|entry| entry.id()),
                None => self.find(name).ok().map(|object| object.id()),
            };
            let odb = self.repo.odb()?;
            match id.and_then(|id| odb.read(id).ok()) {
                Some(object) => {
                    let header = format!("{} {} {}\n", object.id(), object.kind(), object.len());
                    out.extend_from_slice(header.as_bytes());
                    out.extend_from_slice(object.data());
                    out.push(b'\n');
                }
                None => out.extend_from_slice(format!("{name} missing\n").as_bytes()),
            }
        }
        Ok(out)
    }

    /// `grep -l -F -e <texte> <commit> -- *.<extension>`.
    pub(super) fn grep(&self, args: &[&str]) -> Done {
        let ["-l", "-F", "-e", needle, commit, "--", pattern] = args else {
            return Err(unknown("grep", args));
        };
        let suffix = pattern.trim_start_matches('*');
        let finder = regex::bytes::Regex::new(&regex::escape(needle))
            .map_err(|problem| fatal(problem.to_string()))?;
        let mut out = String::new();
        self.tree_of(commit)?
            .walk(TreeWalkMode::PreOrder, |root, entry| {
                let name = String::from_utf8_lossy(entry.name_bytes());
                if name.ends_with(suffix)
                    && let Ok(blob) = self.repo.find_blob(entry.id())
                    && finder.is_match(blob.content())
                {
                    let _ = writeln!(out, "{commit}:{root}{name}");
                }
                TreeWalkResult::Ok
            })?;
        if out.is_empty() {
            Err(silent())
        } else {
            Ok(out)
        }
    }
}

/// Nom sans `refs/heads/`, `refs/remotes/` ni `refs/tags/`.
pub(super) fn short_name(name: &str) -> &str {
    name.splitn(3, '/').nth(2).unwrap_or(name)
}

/// Chemin tel que git l'écrit, `/` compris.
pub(super) fn git_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Remplace les `%champ` ; un champ a une ou deux lettres.
fn expand(format: &str, value: impl Fn(&str) -> Done<Option<String>>) -> Done {
    let mut out = String::new();
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let mut found = None;
        for size in [2, 1] {
            if let Some(field) = rest.get(..size)
                && let Some(value) = value(field)?
            {
                found = Some((value, size));
                break;
            }
        }
        let (value, size) = found.ok_or_else(|| fatal("unknown placeholder"))?;
        out.push_str(&value);
        rest = &rest[size..];
    }
    out.push_str(rest);
    Ok(out)
}
