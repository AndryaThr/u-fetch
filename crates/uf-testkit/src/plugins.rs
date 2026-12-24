//! Plugins d'exemple (`examples/plugins`), compilés une fois et empaquetés.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Dossier qui contient un paquet par exemple (`auth-demo/plugin.yaml` et
/// `plugin.wasm`…) ; `None`, avec un message, sans la cible WebAssembly.
///
/// # Panics
/// Si la compilation échoue, ou si la cible manque en CI.
pub fn example_plugins() -> Option<&'static Path> {
    static BUILT: OnceLock<Option<PathBuf>> = OnceLock::new();
    BUILT.get_or_init(build).as_deref()
}

fn build() -> Option<PathBuf> {
    let targets = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    if !targets.contains("wasm32-wasip2") {
        assert!(
            std::env::var_os("CI").is_none(),
            "la cible wasm32-wasip2 est attendue en CI"
        );
        eprintln!("test ignoré : rustup target add wasm32-wasip2");
        return None;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
    let status = Command::new("cargo")
        .args(["build", "--release", "--target", "wasm32-wasip2"])
        .current_dir(&root)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .status()
        .expect("cargo se lance");
    assert!(status.success(), "les plugins d'exemple se compilent");
    let packages = root.join("target/packages");
    for entry in std::fs::read_dir(&root)
        .expect("dossier des exemples")
        .flatten()
    {
        let manifest = entry.path().join("plugin.yaml");
        if !manifest.is_file() {
            continue;
        }
        let folder = entry.file_name().into_string().expect("nom de dossier");
        let name = folder.strip_suffix("-demo").unwrap_or(&folder);
        let wasm = format!("example_{}.wasm", name.replace('-', "_"));
        let package = packages.join(&folder);
        std::fs::create_dir_all(&package).expect("dossier du paquet");
        std::fs::copy(manifest, package.join("plugin.yaml")).expect("manifeste");
        std::fs::copy(
            root.join("target/wasm32-wasip2/release").join(wasm),
            package.join("plugin.wasm"),
        )
        .expect("composant");
    }
    Some(packages)
}
