//! Fichiers de sortie des automatisations (plan 33) : où ils peuvent être écrits,
//! et écriture dans un `.part` mis en place à la fin.

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use uf_model::CoreError;
use uf_model::automation::OutputMode;
use uf_runner::output::{Opening, OutputFile};
use uf_store::collection::GITIGNORE;
use uf_store::storage::Storage;

/// Suffixe d'un fichier en cours d'écriture, repris après une interruption.
const PART: &str = ".part";

/// Dossiers que rien d'une automatisation ne doit modifier.
const PROTECTED: [&str; 2] = [".git", ".ufetch"];

fn io_error(path: &Path, error: &std::io::Error) -> CoreError {
    CoreError::new("automation-output-write")
        .arg("file", path.display().to_string())
        .arg("message", error.to_string())
}

/// Emplacement d'un fichier de sortie. Hors de la collection, il faut que
/// celle-ci soit approuvée, comme pour exécuter ses scripts ; dans `.git` et
/// `.ufetch`, c'est toujours refusé.
pub fn place(root: &Path, file: &str, trusted: bool) -> Result<PathBuf, CoreError> {
    let refused = |code: &str| Err(CoreError::new(code).arg("file", file));
    let wanted = Path::new(file);
    let mut path = if wanted.is_absolute() {
        PathBuf::new()
    } else {
        root.to_owned()
    };
    for component in wanted.components() {
        match component {
            Component::ParentDir => {
                path.pop();
            }
            Component::CurDir => {}
            // `nom:flux` désigne un flux NTFS, et `C:nom` un dossier inconnu.
            Component::Normal(name) if name.to_string_lossy().contains(':') => {
                return refused("automation-output-file");
            }
            Component::Prefix(_) if !wanted.is_absolute() => {
                return refused("automation-output-file");
            }
            other => path.push(other),
        }
    }
    if path.file_name().is_none() || path == root {
        return refused("automation-output-file");
    }
    match location(root, &path)? {
        Location::Inside => Ok(path),
        Location::Outside if trusted => Ok(path),
        Location::Outside => refused("automation-output-outside"),
        Location::Protected => refused("automation-output-protected"),
    }
}

/// Où mène un chemin, liens symboliques suivis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Location {
    Inside,
    Outside,
    /// `.git` ou `.ufetch` : jetons d'accès, historique, cookies.
    Protected,
}

/// Situe `path` par rapport à la collection. Un lien symbolique peut mener
/// ailleurs : c'est le vrai dossier qui compte.
pub(crate) fn location(root: &Path, path: &Path) -> Result<Location, CoreError> {
    let real = real_path(path)?;
    let Ok(inside) = real.strip_prefix(real_path(root)?).map(Path::to_owned) else {
        return Ok(Location::Outside);
    };
    let protected = inside.components().next().is_some_and(|first| {
        let first = first.as_os_str().to_string_lossy();
        // Windows ignore les points et espaces de fin.
        let first = first.trim_end_matches(['.', ' ']);
        PROTECTED
            .iter()
            .any(|name| first.eq_ignore_ascii_case(name))
    });
    Ok(if protected {
        Location::Protected
    } else {
        Location::Inside
    })
}

/// Chemin réel d'un fichier qui peut ne pas exister encore.
fn real_path(path: &Path) -> Result<PathBuf, CoreError> {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        // `symlink_metadata` voit aussi un lien dont la cible manque.
        if std::fs::symlink_metadata(existing).is_ok() {
            let mut real = match existing.canonicalize() {
                Ok(real) => real,
                // Navigateur (WASI) : pas de liens symboliques à suivre.
                Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {
                    return Ok(path.to_owned());
                }
                Err(error) => return Err(io_error(existing, &error)),
            };
            real.extend(missing.iter().rev());
            return Ok(real);
        }
        let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
            return Ok(path.to_owned());
        };
        missing.push(name);
        existing = parent;
    }
}

/// `produits.csv` → `produits-20261222-153000.csv`.
fn stamped(path: &Path, stamp: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = match path.extension() {
        Some(extension) => format!("{stem}-{stamp}.{}", extension.to_string_lossy()),
        None => format!("{stem}-{stamp}"),
    };
    path.with_file_name(name)
}

/// Date et heure UTC d'une exécution, utilisable dans un nom de fichier.
pub(crate) fn stamp() -> String {
    let now = uf_vars::dynamic::generate("$isoTimestamp", &mut uf_vars::dynamic::Rng::new(0));
    now.unwrap_or_default()
        .replace(['-', ':', 'Z'], "")
        .replace('T', "-")
}

struct Written {
    file: BufWriter<File>,
    /// Où écrire.
    part: PathBuf,
    /// Où le mettre à la fin ; `None` en ajout, qui écrit directement.
    target: Option<PathBuf>,
    start: u64,
    length: u64,
}

/// Ouvre un fichier de sortie ; rend son nom, horodaté au besoin.
pub(crate) fn create(
    root: &Path,
    opening: &Opening<'_>,
    trusted: bool,
    stamp: &str,
) -> Result<(String, Box<dyn OutputFile>), CoreError> {
    let target = place(root, opening.file, trusted)?;
    let mut name = opening.file.to_owned();
    let target = if opening.mode == OutputMode::Timestamped && opening.resume.is_none() {
        let target = stamped(&target, stamp);
        let folder = name.rfind(['/', '\\']).map_or(0, |at| at + 1);
        name.truncate(folder);
        name.push_str(&target.file_name().unwrap_or_default().to_string_lossy());
        target
    } else {
        target
    };
    if target.is_dir() {
        return Err(CoreError::new("automation-output-file").arg("file", name));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io_error(parent, &error))?;
    }
    let append = opening.mode == OutputMode::Append;
    let part = if append {
        target.clone()
    } else {
        let mut part = target.clone().into_os_string();
        part.push(PART);
        PathBuf::from(part)
    };
    let failed = |error: std::io::Error| io_error(&part, &error);
    // Le `.part` d'une collection reçue pourrait être un lien vers un autre fichier.
    if !append && part.is_symlink() {
        std::fs::remove_file(&part).map_err(failed)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&part)
        .map_err(failed)?;
    let present = file.metadata().map_err(failed)?.len();
    let start = match opening.resume {
        Some(partial) if present < partial.bytes => {
            return Err(CoreError::new("automation-resume-lost").arg("file", name));
        }
        Some(partial) => partial.bytes,
        None if append => present,
        None => 0,
    };
    file.set_len(start).map_err(failed)?;
    file.seek(SeekFrom::Start(start)).map_err(failed)?;
    let written = Written {
        file: BufWriter::new(file),
        part,
        target: (!append).then_some(target),
        start,
        length: start,
    };
    Ok((name, Box::new(written)))
}

impl Written {
    fn failed(&self, error: &std::io::Error) -> CoreError {
        io_error(self.target.as_ref().unwrap_or(&self.part), error)
    }
}

impl OutputFile for Written {
    fn write(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        self.file.write_all(bytes).map_err(|e| self.failed(&e))?;
        self.length += bytes.len() as u64;
        Ok(())
    }

    fn sync(&mut self) -> Result<u64, CoreError> {
        self.file.flush().map_err(|e| self.failed(&e))?;
        Ok(self.length)
    }

    fn truncate(&mut self, length: u64) -> Result<(), CoreError> {
        // `seek` vide d'abord le tampon.
        self.file
            .seek(SeekFrom::Start(length))
            .and_then(|_| self.file.get_ref().set_len(length))
            .map_err(|e| self.failed(&e))?;
        self.length = length;
        Ok(())
    }

    fn commit(mut self: Box<Self>) -> Result<(), CoreError> {
        self.sync()?;
        let synced = self.file.get_ref().sync_all();
        synced.map_err(|e| self.failed(&e))?;
        let Written {
            file, part, target, ..
        } = *self;
        drop(file);
        match target {
            Some(target) => {
                std::fs::rename(&part, &target).map_err(|error| io_error(&target, &error))
            }
            None => Ok(()),
        }
    }

    fn abandon(mut self: Box<Self>, keep: bool) {
        // L'exécution a déjà échoué : au pire, un `.part` reste en place.
        if keep {
            let _ = self.sync();
            return;
        }
        let start = self.start;
        let _ = self.truncate(start);
        let Written {
            file, part, target, ..
        } = *self;
        drop(file);
        if target.is_some() {
            let _ = std::fs::remove_file(part);
        }
    }
}

/// Vrai si un fichier de sortie de la collection finirait dans un commit.
pub fn is_tracked(storage: &dyn Storage, file: &str) -> bool {
    let Some(folder) = top_folder(file) else {
        return false;
    };
    let ignored = storage.read(".gitignore").unwrap_or_default();
    let ignored = String::from_utf8_lossy(&ignored);
    !ignored.lines().any(|line| {
        let line = line.trim().trim_start_matches('/');
        line == folder || line == format!("{folder}/")
    })
}

/// Ajoute à `.gitignore` le dossier (ou le fichier) d'une sortie.
pub fn ignore(storage: &dyn Storage, file: &str) -> Result<(), CoreError> {
    let Some(folder) = top_folder(file).filter(|_| is_tracked(storage, file)) else {
        return Ok(());
    };
    let current = storage
        .read(".gitignore")
        .unwrap_or_else(|_| GITIGNORE.as_bytes().to_vec());
    let mut text = String::from_utf8_lossy(&current).into_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let slash = if file.trim_start_matches("./").contains('/') {
        "/"
    } else {
        ""
    };
    text.push_str(&format!("/{folder}{slash}\n"));
    storage
        .write(".gitignore", text.as_bytes())
        .map_err(|error| io_error(Path::new(".gitignore"), &error))
}

/// Premier dossier d'un chemin relatif, ou le fichier s'il est à la racine ;
/// `None` hors de la collection, ou si une variable en décide.
fn top_folder(file: &str) -> Option<&str> {
    let first = file.trim_start_matches("./").split('/').next()?;
    let outside = Path::new(file).is_absolute() || file.starts_with(['/', '\\']);
    let plain = !first.is_empty() && first != ".." && !first.contains(['{', '\\', '\n']);
    (plain && !outside).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_store::storage::FsStorage;

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("uf-output-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    #[test]
    fn files_stay_in_the_collection_unless_it_is_trusted() {
        let root = folder("place");
        let code = |file: &str, trusted| place(&root, file, trusted).map_err(|error| error.code);
        assert_eq!(
            code("exports/a.csv", false),
            Ok(root.join("exports").join("a.csv"))
        );
        assert_eq!(code("x/../a.csv", false), Ok(root.join("a.csv")));
        for bad in [
            ".git/hooks/pre-commit",
            "x/../.GIT/config",
            ".ufetch/local.db",
        ] {
            assert_eq!(
                code(bad, true),
                Err("automation-output-protected".into()),
                "{bad}"
            );
        }
        let elsewhere = std::env::temp_dir().join("uf-ailleurs.csv");
        for outside in ["../a.csv", elsewhere.to_str().unwrap()] {
            assert_eq!(
                code(outside, false),
                Err("automation-output-outside".into()),
                "{outside}"
            );
            assert!(code(outside, true).is_ok(), "{outside}");
        }
        for bad in [".", "x/..", "a:b.csv", ".git::$INDEX_ALLOCATION/config"] {
            assert!(code(bad, true).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_do_not_lead_outside() {
        let root = folder("link");
        std::os::unix::fs::symlink("/tmp", root.join("exports")).unwrap();
        std::os::unix::fs::symlink(".git", root.join("safe")).unwrap();
        let code = |file: &str| place(&root, file, false).unwrap_err().code;
        assert_eq!(code("exports/a.csv"), "automation-output-outside");
        assert_eq!(code("safe/config"), "automation-output-protected");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_file_appears_only_once_complete() {
        let root = folder("atomic");
        let open = |mode, resume: Option<&uf_runner::output::Partial>| {
            let opening = Opening {
                file: "exports/a.txt",
                mode,
                resume,
            };
            create(&root, &opening, false, "20261222-153000")
        };
        let read = |name: &str| std::fs::read_to_string(root.join("exports").join(name)).ok();
        let (_, mut file) = open(OutputMode::Overwrite, None).unwrap();
        file.write(b"un\ndeux\n").unwrap();
        assert_eq!(file.sync().unwrap(), 8);
        assert_eq!(read("a.txt"), None);
        file.write(b"perdu").unwrap();
        file.abandon(true);
        assert_eq!(read("a.txt.part").as_deref(), Some("un\ndeux\nperdu"));

        let mut partial = uf_runner::output::Partial {
            file: "exports/a.txt".into(),
            bytes: 8,
            items: 2,
            columns: Vec::new(),
        };
        let (_, mut file) = open(OutputMode::Overwrite, Some(&partial)).unwrap();
        file.write(b"trois\n").unwrap();
        file.commit().unwrap();
        assert_eq!(read("a.txt").as_deref(), Some("un\ndeux\ntrois\n"));
        assert_eq!(read("a.txt.part"), None);
        partial.bytes = 1;
        let lost = open(OutputMode::Overwrite, Some(&partial));
        assert_eq!(lost.err().unwrap().code, "automation-resume-lost");

        let (_, mut file) = open(OutputMode::Append, None).unwrap();
        file.write(b"quatre\n").unwrap();
        file.sync().unwrap();
        file.abandon(false);
        assert_eq!(read("a.txt").as_deref(), Some("un\ndeux\ntrois\n"));

        let (name, file) = open(OutputMode::Timestamped, None).unwrap();
        file.commit().unwrap();
        assert_eq!(name, "exports/a-20261222-153000.txt");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unignored_folders_are_added_to_gitignore() {
        let root = folder("ignore");
        let storage = FsStorage::new(&root);
        storage.write(".gitignore", b"exports/").unwrap();
        assert!(!is_tracked(&storage, "exports/a.csv"));
        assert!(!is_tracked(&storage, "../a.csv"));
        assert!(!is_tracked(&storage, "{{x}}/a.csv"));
        assert!(is_tracked(&storage, "sorties/a.csv"));
        ignore(&storage, "sorties/a.csv").unwrap();
        ignore(&storage, "sorties/b.csv").unwrap();
        ignore(&storage, "c.csv").unwrap();
        assert_eq!(
            storage.read(".gitignore").unwrap(),
            b"exports/\n/sorties/\n/c.csv\n"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
