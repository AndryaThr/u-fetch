//! Diff, merge et historique par champ au-dessus de `uf-git` (plan 36).
//!
//! Les chemins sont relatifs à la racine du dépôt, sauf ceux d'un élément de
//! collection ([`item_history`], [`item_compare`], [`item_restore`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uf_git::{FileDiff, FileVersion, Unmerged};
use uf_model::CoreError;
use uf_model::node::{Map, Node};
use uf_store::file::{self, Kind};
use uf_store::semantic::{self, Change, Conflict};
use uf_store::storage::{FsStorage, Storage};
use uf_store::yaml;

use crate::collections::io_error;

/// Nom du driver dans `.gitattributes` et dans la configuration de git.
const DRIVER: &str = "ufetch";
const DRIVER_KEY: &str = "merge.ufetch.driver";
/// Fichiers fusionnés par le driver, relatifs à la collection.
const PATTERNS: [&str; 4] = [
    "/ufetch.yaml",
    "/collection/**/*.yaml",
    "/environments/*.yaml",
    "/automations/*.auto.yaml",
];

fn text(bytes: Option<Vec<u8>>) -> Option<String> {
    bytes.and_then(|bytes| String::from_utf8(bytes).ok())
}

fn read(root: &Path, path: &str) -> Result<Vec<u8>, CoreError> {
    FsStorage::new(root)
        .read(path)
        .map_err(|e| io_error(&root.join(path), e))
}

fn write(root: &Path, path: &str, bytes: &[u8]) -> Result<(), CoreError> {
    FsStorage::new(root)
        .write(path, bytes)
        .map_err(|e| io_error(&root.join(path), e))
}

// ---------------------------------------------------------------- diff

/// Fichier modifié, avec ses changements par champ.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ItemDiff {
    pub file: FileDiff,
    /// `None` : ajouté, supprimé, illisible, ou pas un fichier de collection. Vide :
    /// seuls l'ordre ou la mise en forme changent.
    pub changes: Option<Vec<Change>>,
}

/// Changements d'un commit par rapport à son premier parent.
pub fn commit_diff(root: &Path, id: &str) -> Result<Vec<ItemDiff>, CoreError> {
    let (base, commit) = uf_git::commit_range(root, id)?;
    items(root, &base, Some(&commit))
}

/// Changements entre deux branches ou commits ; sans `to`, jusqu'à la copie de travail.
pub fn compare(root: &Path, from: &str, to: Option<&str>) -> Result<Vec<ItemDiff>, CoreError> {
    let from = uf_git::resolve(root, from)?;
    let to = to.map(|to| uf_git::resolve(root, to)).transpose()?;
    items(root, &from, to.as_deref())
}

fn items(root: &Path, from: &str, to: Option<&str>) -> Result<Vec<ItemDiff>, CoreError> {
    let files = uf_git::diff(root, from, to)?;
    let kinds: Vec<Option<Kind>> = files
        .iter()
        .map(|file| Kind::within(&file.path).filter(|_| matches!(file.status.as_str(), "M" | "R")))
        .collect();
    let mut names = Vec::new();
    for (file, _) in files.iter().zip(&kinds).filter(|(_, kind)| kind.is_some()) {
        let old = file.old_path.as_ref().unwrap_or(&file.path);
        names.push(format!("{from}:{old}"));
        if let Some(to) = to {
            names.push(format!("{to}:{}", file.path));
        }
    }
    let mut blobs = uf_git::blobs(root, &names)?.into_iter();
    let top = uf_git::top(root);
    Ok(files
        .into_iter()
        .zip(kinds)
        .map(|(file, kind)| {
            let changes = kind.and_then(|kind| {
                let before = blobs.next().flatten();
                let after = match to {
                    Some(_) => blobs.next().flatten(),
                    None => std::fs::read(top.join(&file.path)).ok(),
                };
                semantic::diff_texts(kind, &text(before)?, &text(after)?)
            });
            ItemDiff { file, changes }
        })
        .collect())
}

// ---------------------------------------------------------------- merge

/// Driver de merge git : `ufetch merge-driver %O %A %B %P`. Écrit le résultat dans
/// `ours` et renvoie vrai s'il reste des conflits.
pub fn merge_driver(
    base: &Path,
    ours: &Path,
    theirs: &Path,
    path: &str,
) -> Result<bool, CoreError> {
    let read = |file: &Path| std::fs::read(file).map_err(|e| io_error(file, e));
    let sides = [read(base)?, read(ours)?, read(theirs)?].map(|bytes| text(Some(bytes)));
    let [Some(base), Some(mine), Some(theirs)] = sides else {
        // Binaire : la version courante reste, à l'utilisateur de choisir.
        return Ok(true);
    };
    let (merged, conflicts) = semantic::merge_file(path, &base, &mine, &theirs);
    std::fs::write(ours, merged).map_err(|e| io_error(ours, e))?;
    Ok(conflicts)
}

/// Les trois versions d'un fichier en conflit, vues par l'utilisateur.
struct Sides {
    base: Option<Vec<u8>>,
    mine: Option<Vec<u8>>,
    theirs: Option<Vec<u8>>,
}

impl Sides {
    /// Pendant un rebase, git appelle « ours » la branche d'arrivée : ce sont les
    /// commits de l'utilisateur qui sont rejoués, donc « theirs ».
    fn load(root: &Path, file: &Unmerged) -> Result<Sides, CoreError> {
        let names: Vec<String> = file.stages.iter().flatten().cloned().collect();
        let mut blobs = uf_git::blobs(root, &names)?.into_iter();
        let mut stage = |at: usize| {
            file.stages[at]
                .as_ref()
                .and_then(|_| blobs.next().flatten())
        };
        let (base, ours, theirs) = (stage(0), stage(1), stage(2));
        let (mine, theirs) = if uf_git::operation(root).as_deref() == Some("rebase") {
            (theirs, ours)
        } else {
            (ours, theirs)
        };
        Ok(Sides { base, mine, theirs })
    }

    /// Textes à fusionner ; `None` : supprimé d'un côté, ou binaire.
    fn texts(&self) -> Option<[String; 3]> {
        let text = |bytes: &Option<Vec<u8>>| text(bytes.clone());
        let base = match &self.base {
            Some(_) => text(&self.base)?,
            None => String::new(),
        };
        Some([base, text(&self.mine)?, text(&self.theirs)?])
    }
}

/// Lance une commande git qui peut finir en conflit (merge, pull, stash pop). Les
/// fichiers qui se fusionnent champ par champ sont réglés, et l'opération se poursuit
/// s'il ne reste rien. Les autres attendent [`resolve`] : ce n'est pas une erreur.
pub fn operate(
    root: &Path,
    command: impl FnOnce() -> Result<(), CoreError>,
) -> Result<(), CoreError> {
    // Des conflits déjà là sont peut-être en cours d'édition : ne pas y toucher.
    if uf_git::operation(root).is_some() || !uf_git::unmerged(root)?.is_empty() {
        return command();
    }
    let result = command();
    settle(root, result)
}

/// `git stash pop`, avec le même traitement des conflits.
pub fn stash_pop(root: &Path) -> Result<(), CoreError> {
    stash_pop_index(root, 0)
}

/// `git stash pop` sur une entrée précise de la pile.
pub fn stash_pop_index(root: &Path, index: u32) -> Result<(), CoreError> {
    let mut conflicted = false;
    operate(root, || {
        let result = if index == 0 {
            uf_git::stash_pop(root)
        } else {
            uf_git::stash_pop_at(root, index)
        };
        conflicted = result.is_err() && !uf_git::unmerged(root)?.is_empty();
        result
    })?;
    // Après un conflit, git garde le stash : il ne sert plus si tout est réglé.
    if conflicted && uf_git::unmerged(root)?.is_empty() {
        uf_git::stash_drop_at(root, index)?;
    }
    Ok(())
}

/// `git stash apply` sur une entrée précise, avec le traitement sémantique des conflits.
pub fn stash_apply_index(root: &Path, index: u32) -> Result<(), CoreError> {
    operate(root, || uf_git::stash_apply_at(root, index))
}

fn settle(root: &Path, mut result: Result<(), CoreError>) -> Result<(), CoreError> {
    let top = uf_git::top(root);
    loop {
        let files = uf_git::unmerged(root)?;
        if files.is_empty() {
            return result;
        }
        let mut settled = Vec::new();
        for file in &files {
            let Some([base, mine, theirs]) = Sides::load(root, file)?.texts() else {
                continue;
            };
            if Kind::within(&file.path).is_none() {
                continue;
            }
            let (merged, conflicts) = semantic::merge_file(&file.path, &base, &mine, &theirs);
            write(&top, &file.path, merged.as_bytes())?;
            if !conflicts {
                settled.push(file.path.clone());
            }
        }
        if !settled.is_empty() {
            uf_git::stage(root, &settled)?;
        }
        if settled.len() < files.len() {
            return Ok(());
        }
        match uf_git::operation(root) {
            // Un rebase peut s'arrêter de nouveau au commit suivant.
            Some(operation) => result = uf_git::proceed(root, &operation),
            None => return uf_git::unstage(root, &settled),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Side {
    Mine,
    Theirs,
}

/// Champ modifié des deux côtés. `None` : absent de cette version.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConflictField {
    /// Clé du champ dans [`Resolution::Fields`].
    pub path: String,
    pub field: String,
    pub name: Option<String>,
    pub rest: String,
    pub base: Option<String>,
    pub mine: Option<String>,
    pub theirs: Option<String>,
    /// Texte proposé à l'édition.
    pub draft: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConflictFile {
    pub path: String,
    /// Côté qui a supprimé le fichier.
    pub deleted_by: Option<Side>,
    /// `None` : pas de merge champ par champ possible.
    pub fields: Option<Vec<ConflictField>>,
    /// Contenu actuel, marqueurs compris ; `None` : supprimé ou binaire.
    pub text: Option<String>,
}

/// Fichiers en conflit, avec leurs champs en conflit.
pub fn conflicts(root: &Path) -> Result<Vec<ConflictFile>, CoreError> {
    let top = uf_git::top(root);
    uf_git::unmerged(root)?
        .into_iter()
        .map(|file| {
            let sides = Sides::load(root, &file)?;
            let deleted_by = match (&sides.mine, &sides.theirs) {
                (None, Some(_)) => Some(Side::Mine),
                (Some(_), None) => Some(Side::Theirs),
                _ => None,
            };
            let fields = Kind::within(&file.path)
                .zip(sides.texts())
                .and_then(|(kind, [base, mine, theirs])| {
                    semantic::merge_texts(kind, &base, &mine, &theirs, &mut |c| c.ours.clone()).ok()
                })
                .map(|merged| merged.conflicts.iter().map(field).collect());
            let text = text(std::fs::read(top.join(&file.path)).ok());
            Ok(ConflictFile {
                path: file.path,
                deleted_by,
                fields,
                text,
            })
        })
        .collect()
}

fn field(conflict: &Conflict) -> ConflictField {
    let shown = |node: &Option<Node>| node.as_ref().map(semantic::shown);
    let place = conflict.place.clone();
    ConflictField {
        path: place.path,
        field: place.field,
        name: place.name,
        rest: place.rest,
        base: shown(&conflict.base),
        mine: shown(&conflict.ours),
        theirs: shown(&conflict.theirs),
        draft: conflict.draft(),
    }
}

/// Valeur retenue pour un champ.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "use", rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Choice {
    Mine,
    Theirs,
    Edit { text: String },
}

/// Résolution d'un fichier en conflit.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Resolution {
    /// Une valeur par champ en conflit ; le reste est fusionné. Sans aucun champ :
    /// merge sémantique relancé depuis les trois versions.
    Fields { choices: BTreeMap<String, Choice> },
    /// Tout le fichier d'un côté, suppression comprise.
    File { side: Side },
    /// Contenu complet, saisi à la main.
    Text { text: String },
}

/// Résout un fichier et l'indexe.
pub fn resolve(root: &Path, path: &str, resolution: &Resolution) -> Result<(), CoreError> {
    let unknown = || CoreError::new("merge-not-conflicted").arg("path", path);
    let file = uf_git::unmerged(root)?
        .into_iter()
        .find(|file| file.path == path)
        .ok_or_else(unknown)?;
    let kind = Kind::within(path);
    let bytes = match resolution {
        Resolution::File { side } => {
            let sides = Sides::load(root, &file)?;
            let bytes = match side {
                Side::Mine => sides.mine,
                Side::Theirs => sides.theirs,
            };
            match bytes {
                Some(bytes) => bytes,
                None => return uf_git::remove(root, path),
            }
        }
        Resolution::Text { text } => {
            if marked(text) {
                return Err(CoreError::new("merge-markers").arg("path", path));
            }
            if let Some(kind) = kind {
                file::read(kind, text)?;
            }
            text.clone().into_bytes()
        }
        Resolution::Fields { choices } => {
            let (Some(kind), Some([base, mine, theirs])) =
                (kind, Sides::load(root, &file)?.texts())
            else {
                return Err(unknown());
            };
            let mut error = None;
            let merged = semantic::merge_texts(kind, &base, &mine, &theirs, &mut |conflict| {
                match choices.get(&conflict.place.path) {
                    Some(Choice::Mine) => return conflict.ours.clone(),
                    Some(Choice::Theirs) => return conflict.theirs.clone(),
                    Some(Choice::Edit { text }) if marked(text) => {
                        error = Some(CoreError::new("merge-markers").arg("path", path));
                    }
                    Some(Choice::Edit { text }) => match semantic::edited(conflict, text) {
                        Ok(node) => return Some(node),
                        Err(e) => error = Some(e),
                    },
                    None => {
                        error = Some(
                            CoreError::new("merge-unresolved")
                                .arg("path", format!("{path} : {}", conflict.place.path)),
                        );
                    }
                }
                conflict.ours.clone()
            })?;
            if let Some(error) = error {
                return Err(error);
            }
            // Une valeur saisie peut ne pas convenir au champ (un booléen, un nombre).
            file::read(kind, &merged.text)?;
            merged.text.into_bytes()
        }
    };
    write(&uf_git::top(root), path, &bytes)?;
    uf_git::stage(root, &[path.to_owned()])
}

/// Vrai s'il reste les marqueurs d'un conflit, même en retrait dans un champ.
fn marked(text: &str) -> bool {
    let has = |marker: &str| {
        text.lines()
            .any(|line| line.trim_start().starts_with(marker))
    };
    has("<<<<<<< ") && has(">>>>>>> ")
}

/// Poursuit l'opération en cours, une fois tous les fichiers résolus.
pub fn proceed(root: &Path) -> Result<(), CoreError> {
    if let Some(file) = uf_git::unmerged(root)?.first() {
        return Err(CoreError::new("merge-unresolved").arg("path", file.path.as_str()));
    }
    match uf_git::operation(root) {
        Some(operation) => settle(root, uf_git::proceed(root, &operation)),
        None => Ok(()),
    }
}

// ---------------------------------------------------------------- historique

/// Identifiant d'un élément, lu sans exiger un fichier valide.
fn id_of(text: &str) -> Option<String> {
    match yaml::parse(text).ok()?.root {
        Node::Map(map) => match map.get("id")? {
            Node::Scalar(id) => Some(id.text.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Élément de la copie de travail : son chemin dans le dépôt et son contenu.
fn item(root: &Path, path: &str) -> Result<(String, String), CoreError> {
    if path.split(['/', '\\']).any(|part| part == "..") {
        return Err(CoreError::new("file-unsupported").arg("path", path));
    }
    let bytes = read(root, path)?;
    let text =
        String::from_utf8(bytes).map_err(|_| CoreError::new("file-not-utf8").arg("path", path))?;
    Ok((format!("{}{path}", uf_git::prefix(root)?), text))
}

/// Chemin et contenu, dans `commit`, de l'élément `id` : `path` d'abord, sinon où
/// qu'il soit.
fn locate(
    root: &Path,
    commit: &str,
    path: &str,
    id: Option<&str>,
) -> Result<Option<(String, String)>, CoreError> {
    let read = |path: &str| -> Result<Option<(String, String)>, CoreError> {
        let blob = uf_git::blobs(root, &[format!("{commit}:{path}")])?.pop();
        Ok(text(blob.flatten())
            .filter(|text| id.is_none() || id_of(text).as_deref() == id)
            .map(|text| (path.to_owned(), text)))
    };
    if let Some(found) = read(path)? {
        return Ok(Some(found));
    }
    let Some(id) = id else {
        return Ok(None);
    };
    for path in uf_git::files_with(root, commit, &format!("id: {id}"))? {
        if let Some(found) = read(&path)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// Commits qui ont changé un élément, suivi par son `id` à travers les renommages et
/// les déplacements, même quand git n'y voit qu'un fichier supprimé et un autre ajouté.
pub fn item_history(root: &Path, path: &str, limit: u32) -> Result<Vec<FileVersion>, CoreError> {
    let (mut path, current) = item(root, path)?;
    let id = id_of(&current);
    let limit = limit.clamp(1, 1000) as usize;
    let mut out: Vec<FileVersion> = Vec::new();
    let mut from = uf_git::resolve(root, "HEAD").ok();
    while let Some(commit) = from.take() {
        let Some((found, _)) = locate(root, &commit, &path, id.as_deref())? else {
            break;
        };
        path = found;
        let log = uf_git::file_log(root, &commit, &path, (limit - out.len()) as u32)?;
        let names: Vec<String> = log
            .iter()
            .map(|version| format!("{}:{}", version.commit.id, version.path))
            .collect();
        let blobs = uf_git::blobs(root, &names)?;
        let start = out.len();
        for (version, blob) in log.into_iter().zip(blobs) {
            match text(blob) {
                Some(text) if id.is_none() || id_of(&text) == id => {
                    path.clone_from(&version.path);
                    out.push(version);
                }
                // Le même chemin portait un autre élément.
                Some(_) => break,
                None => {}
            }
        }
        if out.len() == start || out.len() >= limit {
            break;
        }
        // `git log <chemin>` réécrit les parents : le vrai se lit à part.
        from = out
            .last()
            .and_then(|version| uf_git::resolve(root, &format!("{}^1", version.commit.id)).ok());
    }
    Ok(out)
}

/// Un élément dans deux versions.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ItemComparison {
    /// `None` : l'élément n'existe pas dans cette version.
    pub before: Option<String>,
    pub after: Option<String>,
    /// `None` : absent ou illisible d'un côté.
    pub changes: Option<Vec<Change>>,
}

/// Compare un élément entre deux branches ou commits ; sans `to`, avec la copie de
/// travail.
pub fn item_compare(
    root: &Path,
    path: &str,
    from: &str,
    to: Option<&str>,
) -> Result<ItemComparison, CoreError> {
    let kind = Kind::of(path);
    let (path, current) = item(root, path)?;
    let id = id_of(&current);
    let version = |name: &str| -> Result<Option<String>, CoreError> {
        let commit = uf_git::resolve(root, name)?;
        Ok(locate(root, &commit, &path, id.as_deref())?.map(|(_, text)| text))
    };
    let before = version(from)?;
    let after = match to {
        Some(to) => version(to)?,
        None => Some(current),
    };
    let changes = match (kind, &before, &after) {
        (Some(kind), Some(before), Some(after)) => semantic::diff_texts(kind, before, after),
        _ => None,
    };
    Ok(ItemComparison {
        before,
        after,
        changes,
    })
}

/// Remet dans la copie de travail la version d'un élément, à son emplacement actuel.
pub fn item_restore(root: &Path, path: &str, commit: &str) -> Result<(), CoreError> {
    let kind =
        Kind::of(path).ok_or_else(|| CoreError::new("file-unsupported").arg("path", path))?;
    let (full, current) = item(root, path)?;
    let commit = uf_git::resolve(root, commit)?;
    let (_, text) = locate(root, &commit, &full, id_of(&current).as_deref())?
        .ok_or_else(|| CoreError::new("version-not-found").arg("path", path))?;
    file::read(kind, &text)?;
    write(root, path, text.as_bytes())
}

// ---------------------------------------------------------------- blame

/// Version d'un champ dans un commit qui l'a modifié.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FieldVersion {
    pub commit: String,
    pub author: String,
    /// Date d'auteur, en secondes Unix.
    pub date: f64,
    /// Sujet du commit.
    pub message: String,
    /// Valeur du champ après ce commit (vide s'il n'existe plus).
    pub value: String,
}

enum Step {
    Key(String),
    Item(String),
}

/// Découpe `headers[Authorization].value` en clés et éléments nommés.
fn path_steps(path: &str) -> Option<Vec<Step>> {
    let mut out = Vec::new();
    let mut rest = path;
    if rest.is_empty() {
        return Some(out);
    }
    loop {
        let end = rest.find(['.', '[']).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        out.push(Step::Key(rest[..end].to_owned()));
        rest = &rest[end..];
        while let Some(after) = rest.strip_prefix('[') {
            let close = after.find(']')?;
            out.push(Step::Item(after[..close].to_owned()));
            rest = &after[close + 1..];
        }
        if rest.is_empty() {
            break;
        }
        rest = rest.strip_prefix('.')?;
        if rest.is_empty() {
            return None;
        }
    }
    Some(out)
}

fn scalar_text(node: Option<&Node>) -> Option<&str> {
    match node {
        Some(Node::Scalar(scalar)) => Some(scalar.text.as_str()),
        _ => None,
    }
}

/// Élément de liste désigné par sa clé naturelle (`id` ou `name`), suffixe `#2` compris.
fn find_named<'a>(items: &'a [Node], name: &str) -> Option<&'a Node> {
    let key = |node: &'a Node| -> Option<&'a str> {
        let Node::Map(map) = node else { return None };
        ["id", "name"]
            .iter()
            .find_map(|field| scalar_text(map.get(field)))
    };
    if let Some(found) = items.iter().find(|item| key(item) == Some(name)) {
        return Some(found);
    }
    let (base, nth) = name.rsplit_once('#')?;
    let nth: usize = nth.parse().ok()?;
    (nth >= 2)
        .then(|| {
            items
                .iter()
                .filter(|item| key(item) == Some(base))
                .nth(nth - 1)
        })
        .flatten()
}

/// Nœud désigné par un chemin de diff sémantique ; `None` s'il n'existe plus.
fn field_at<'a>(node: &'a Node, path: &str) -> Option<&'a Node> {
    let mut at = node;
    for step in path_steps(path)? {
        at = match step {
            Step::Key(key) => match at {
                Node::Map(map) => map.get(&key)?,
                _ => return None,
            },
            Step::Item(name) => match at {
                Node::Seq(items) => find_named(items, &name)?,
                _ => return None,
            },
        };
    }
    Some(at)
}

/// Le changement touche le champ : lui-même, un de ses descendants ou son parent.
fn affects(change: &str, field: &str) -> bool {
    if field.is_empty() || change == field {
        return true;
    }
    let under = |parent: &str, child: &str| {
        child.len() > parent.len()
            && child.starts_with(parent)
            && matches!(child.as_bytes()[parent.len()], b'.' | b'[')
    };
    under(field, change) || under(change, field)
}

fn node_of(kind: Option<Kind>, text: &str) -> Option<Node> {
    match kind {
        Some(kind) => file::read(kind, text).ok().map(|file| file.item.to_node()),
        None => yaml::parse(text).ok().map(|doc| doc.root),
    }
}

/// Historique d'un champ : commits qui l'ont modifié, le plus récent en tête.
///
/// L'élément est retrouvé par son `id`, même renommé ou déplacé ; chaque version
/// est comparée à son parent par le diff sémantique du plan 36.
pub fn field_blame(root: &Path, item_id: &str, path: &str) -> Result<Vec<FieldVersion>, CoreError> {
    let prefix = uf_git::prefix(root)?;
    let needle = format!("id: {item_id}");
    let Some(item_path) = uf_git::files_with(root, "HEAD", &needle)?
        .into_iter()
        .find_map(|path| path.strip_prefix(&prefix).map(str::to_owned))
    else {
        return Err(CoreError::new("version-not-found").arg("path", item_id));
    };
    let history = item_history(root, &item_path, 1000)?;
    let mut out: Vec<FieldVersion> = Vec::new();
    for version in history {
        let Some((_, after)) = locate(root, &version.commit.id, &version.path, Some(item_id))?
        else {
            continue;
        };
        let before = match version.commit.parents.first() {
            Some(parent) => {
                locate(root, parent, &version.path, Some(item_id))?.map(|(_, text)| text)
            }
            None => None,
        };
        let kind = Kind::within(&version.path);
        // Une création part d'un élément vide : chaque champ qui apparaît est un ajout.
        let node = |text: &str| node_of(kind, text);
        let before_node = match &before {
            Some(text) => node(text),
            None => Some(Node::Map(Map::new())),
        };
        let after_node = node(&after);
        let (Some(before_node), Some(after_node)) = (before_node, after_node) else {
            continue;
        };
        let changes = semantic::diff(&before_node, &after_node);
        if !changes.iter().any(|change| affects(&change.path, path)) {
            continue;
        }
        let value = field_at(&after_node, path)
            .map(semantic::shown)
            .unwrap_or_default();
        out.push(FieldVersion {
            commit: version.commit.id,
            author: version.commit.author,
            date: version.commit.date,
            message: version.commit.message,
            value,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------- driver

/// Vrai si `git merge` en ligne de commande passe par u-fetch dans ce dépôt.
pub fn driver_installed(root: &Path) -> bool {
    let attributes = std::fs::read_to_string(root.join(".gitattributes")).unwrap_or_default();
    uf_git::config_get(root, DRIVER_KEY).is_some() && missing_patterns(&attributes).is_empty()
}

fn missing_patterns(attributes: &str) -> Vec<String> {
    PATTERNS
        .iter()
        .map(|pattern| format!("{pattern} merge={DRIVER}"))
        .filter(|line| !attributes.lines().any(|known| known.trim() == line))
        .collect()
}

/// Déclare le driver : `.gitattributes` de la collection (à committer) et configuration
/// locale du dépôt.
pub fn install_driver(root: &Path) -> Result<(), CoreError> {
    // Un driver introuvable laisserait des conflits sans marqueurs : mieux vaut refuser.
    let program = program().ok_or_else(|| CoreError::new("merge-driver-not-found"))?;
    install_driver_with(root, &program)
}

pub fn install_driver_with(root: &Path, program: &Path) -> Result<(), CoreError> {
    let mut attributes = if root.join(".gitattributes").exists() {
        String::from_utf8(read(root, ".gitattributes")?)
            .map_err(|_| CoreError::new("file-not-utf8").arg("path", ".gitattributes"))?
    } else {
        String::new()
    };
    let missing = missing_patterns(&attributes);
    if !missing.is_empty() {
        if !attributes.is_empty() && !attributes.ends_with('\n') {
            attributes.push('\n');
        }
        for line in missing {
            attributes.push_str(&line);
            attributes.push('\n');
        }
        write(root, ".gitattributes", attributes.as_bytes())?;
    }
    // Git lance le driver par `sh`, y compris sous Windows.
    let program = program.to_string_lossy();
    let program = if cfg!(windows) {
        program.replace('\\', "/")
    } else {
        program.into_owned()
    };
    let command = format!(
        "'{}' merge-driver %O %A %B %P",
        program.replace('\'', "'\\''").replace('%', "%%")
    );
    uf_git::config_set(root, "merge.ufetch.name", "u-fetch")?;
    uf_git::config_set(root, DRIVER_KEY, &command)
}

/// `ufetch` livré à côté de l'application, sinon celui du `PATH`.
fn program() -> Option<PathBuf> {
    let name = format!("ufetch{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_owned));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside
        .into_iter()
        .chain(std::env::split_paths(&path))
        .map(|dir| dir.join(&name))
        .find(|file| file.is_absolute() && file.is_file())
}
