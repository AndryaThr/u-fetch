//! Plugins installés : `<config>/plugins/<id>/` porte `plugin.yaml`, `plugin.wasm`,
//! `installed.json` (ce que l'utilisateur a accordé et activé) et `data/`.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uf_model::CoreError;

use crate::manifest::{MANIFEST_FILE, Manifest, Permission, WASM_FILE, valid_id};

const STATE_FILE: &str = "installed.json";
const DATA_DIR: &str = "data";
/// Taille admise d'un composant.
const MAX_WASM: u64 = 64 << 20;
const MAX_MANIFEST: u64 = 64 << 10;

/// Plugin lu, pas encore installé.
#[derive(Debug, Clone)]
pub struct Package {
    pub manifest: Manifest,
    pub wasm: Vec<u8>,
    manifest_text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    granted: Vec<Permission>,
    enabled: bool,
    /// Ce que le plugin déclare fournir : identifiant, puis libellé.
    provides: Option<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct Installed {
    pub manifest: Manifest,
    pub granted: Vec<Permission>,
    /// Actif dans toutes les collections.
    pub enabled: bool,
    /// Fonction (nom, description) ou générateur (id, libellé) fourni.
    pub provides: Option<(String, String)>,
    dir: PathBuf,
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> CoreError + '_ {
    move |error| {
        CoreError::new("io")
            .arg("path", path.display().to_string())
            .arg("message", error.to_string())
    }
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new("plugin-manifest-invalid").arg("message", message.into())
}

fn read_limited(reader: impl std::io::Read, limit: u64, name: &str) -> Result<Vec<u8>, CoreError> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(io(Path::new(name)))?;
    if bytes.len() as u64 > limit {
        return Err(invalid(format!("{name} is too large")));
    }
    Ok(bytes)
}

impl Package {
    /// Lit un dossier, un fichier de ce dossier, ou une archive ZIP.
    pub fn read(source: &Path) -> Result<Self, CoreError> {
        let is_zip = source
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
        let (manifest, wasm) = if source.is_file() && is_zip {
            let file = std::fs::File::open(source).map_err(io(source))?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| invalid(e.to_string()))?;
            // Une archive peut contenir le dossier du plugin, ou ses fichiers.
            let mut part = |name: &str, limit| {
                let found = archive
                    .file_names()
                    .flatten()
                    .filter(|path| path.rsplit('/').next() == Some(name))
                    .min_by_key(|path| path.len())
                    .map(std::borrow::Cow::into_owned)
                    .ok_or_else(|| invalid(format!("{name} is missing from the archive")))?;
                let file = archive
                    .by_name(&found)
                    .map_err(|e| invalid(e.to_string()))?;
                read_limited(file, limit, name)
            };
            (
                part(MANIFEST_FILE, MAX_MANIFEST)?,
                part(WASM_FILE, MAX_WASM)?,
            )
        } else {
            let dir = if source.is_file() {
                source.parent().unwrap_or(source)
            } else {
                source
            };
            let part = |name: &str, limit| {
                let path = dir.join(name);
                read_limited(std::fs::File::open(&path).map_err(io(&path))?, limit, name)
            };
            (
                part(MANIFEST_FILE, MAX_MANIFEST)?,
                part(WASM_FILE, MAX_WASM)?,
            )
        };
        let manifest_text = String::from_utf8(manifest).map_err(|e| invalid(e.to_string()))?;
        Ok(Self {
            manifest: Manifest::parse(&manifest_text)?,
            wasm,
            manifest_text,
        })
    }
}

impl Installed {
    fn read(dir: PathBuf) -> Result<Self, CoreError> {
        let path = dir.join(MANIFEST_FILE);
        let manifest = Manifest::parse(&std::fs::read_to_string(&path).map_err(io(&path))?)?;
        // Sans état lisible, rien n'est accordé.
        let state: State = std::fs::read(dir.join(STATE_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Ok(Self {
            manifest,
            granted: state.granted,
            enabled: state.enabled,
            provides: state.provides,
            dir,
        })
    }

    pub fn wasm(&self) -> Result<Vec<u8>, CoreError> {
        let path = self.dir.join(WASM_FILE);
        std::fs::read(&path).map_err(io(&path))
    }

    /// Dossier des permissions `files` relatives.
    pub fn data(&self) -> PathBuf {
        self.dir.join(DATA_DIR)
    }

    fn save(&self) -> Result<(), CoreError> {
        let state = State {
            granted: self.granted.clone(),
            enabled: self.enabled,
            provides: self.provides.clone(),
        };
        let text = serde_json::to_vec_pretty(&state)
            .map_err(|e| CoreError::new("internal").arg("message", e.to_string()))?;
        write(&self.dir.join(STATE_FILE), &text)
    }
}

/// Écrit à côté puis renomme : un arrêt en cours de route laisse l'ancien fichier.
fn write(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    let part = path.with_extension("part");
    std::fs::write(&part, bytes).map_err(io(&part))?;
    std::fs::rename(&part, path).map_err(io(path))
}

/// Dossier des plugins.
#[derive(Debug, Clone)]
pub struct Store(PathBuf);

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self(dir.into())
    }

    /// Plugins présents, par identifiant ; un dossier illisible est ignoré.
    pub fn list(&self) -> Vec<Installed> {
        let mut found: Vec<Installed> = std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let installed = Installed::read(entry.path()).ok()?;
                (installed.manifest.id == name).then_some(installed)
            })
            .collect();
        found.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
        found
    }

    pub fn get(&self, id: &str) -> Result<Installed, CoreError> {
        let unknown = || CoreError::new("plugin-not-found").arg("plugin", id);
        if !valid_id(id) {
            return Err(unknown());
        }
        Installed::read(self.0.join(id)).map_err(|_| unknown())
    }

    /// Dossier de données qu'aura le plugin `id`.
    pub fn data(&self, id: &str) -> PathBuf {
        self.0.join(id).join(DATA_DIR)
    }

    /// Installe ou met à jour, avec exactement les permissions `granted` ;
    /// refusé s'il en manque. Une mise à jour garde les données et l'activation.
    pub fn install(
        &self,
        package: &Package,
        granted: &[Permission],
        provides: Option<(String, String)>,
    ) -> Result<Installed, CoreError> {
        package.manifest.check_granted(granted)?;
        let id = &package.manifest.id;
        let enabled = self.get(id).is_ok_and(|previous| previous.enabled);
        let dir = self.0.join(id);
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        let installed = Installed {
            manifest: package.manifest.clone(),
            granted: package.manifest.permissions.clone(),
            enabled,
            provides,
            dir: dir.clone(),
        };
        // Le manifeste en dernier : sans lui, le plugin n'est pas installé.
        write(&dir.join(WASM_FILE), &package.wasm)?;
        installed.save()?;
        write(&dir.join(MANIFEST_FILE), package.manifest_text.as_bytes())?;
        Ok(installed)
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), CoreError> {
        let mut installed = self.get(id)?;
        installed.enabled = enabled;
        installed.save()
    }

    /// Retire le plugin et ses données.
    pub fn uninstall(&self, id: &str) -> Result<(), CoreError> {
        let installed = self.get(id)?;
        std::fs::remove_dir_all(&installed.dir).map_err(io(&installed.dir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(dir: &Path, permissions: &str) -> PathBuf {
        let source = dir.join("source");
        std::fs::create_dir_all(&source).unwrap();
        let text = format!(
            "id: demo\nname: Démo\nversion: 1.0.0\nkind: auth\npermissions: [{permissions}]\n"
        );
        std::fs::write(source.join(MANIFEST_FILE), text).unwrap();
        std::fs::write(source.join(WASM_FILE), b"wasm").unwrap();
        source
    }

    #[test]
    fn installs_with_exactly_what_is_granted() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::new(root.path().join("plugins"));
        let network = Permission::parse("network:a.test").unwrap();
        let package = Package::read(&source(root.path(), "\"network:a.test\"")).unwrap();

        let refused = store.install(&package, &[], None).unwrap_err();
        assert_eq!(refused.code, "plugin-permission-denied");
        assert!(store.list().is_empty());

        store
            .install(&package, std::slice::from_ref(&network), None)
            .unwrap();
        store.set_enabled("demo", true).unwrap();
        let data = store.data("demo");
        std::fs::create_dir_all(&data).unwrap();

        // Une version qui demande plus doit être accordée de nouveau.
        let greedy =
            Package::read(&source(root.path(), "\"network:a.test\", \"env:HOME\"")).unwrap();
        assert!(
            store
                .install(&greedy, std::slice::from_ref(&network), None)
                .is_err()
        );
        let known = store.get("demo").unwrap();
        assert!(known.enabled);
        assert_eq!(known.granted, [network]);

        // Un manifeste modifié sur place n'obtient rien de plus.
        std::fs::write(
            root.path().join("plugins/demo").join(MANIFEST_FILE),
            "id: demo\nname: x\nversion: 1.0.0\nkind: auth\npermissions: [\"env:HOME\"]\n",
        )
        .unwrap();
        let changed = store.get("demo").unwrap();
        assert!(changed.manifest.check_granted(&changed.granted).is_err());

        store.uninstall("demo").unwrap();
        assert!(!data.exists());
        assert_eq!(store.get("demo").unwrap_err().code, "plugin-not-found");
        assert_eq!(
            store.uninstall("../source").unwrap_err().code,
            "plugin-not-found"
        );
    }

    #[test]
    fn reads_a_zip_archive() {
        use std::io::Write as _;
        let root = tempfile::tempdir().unwrap();
        let folder = source(root.path(), "");
        let path = root.path().join("demo.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for name in [MANIFEST_FILE, WASM_FILE] {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(format!("demo/{name}"), options).unwrap();
            zip.write_all(&std::fs::read(folder.join(name)).unwrap())
                .unwrap();
        }
        zip.finish().unwrap();
        let package = Package::read(&path).unwrap();
        assert_eq!(
            (package.manifest.id.as_str(), package.wasm.as_slice()),
            ("demo", &b"wasm"[..])
        );
    }
}
