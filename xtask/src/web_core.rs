//! `cargo xtask web-core` : le cœur pour navigateur (plan 66), compilé en WASM.
//!
//! Le C du cœur (SQLite, QuickJS, libgit2, zlib) demande wasi-sdk : son clang et sa
//! bibliothèque C. `WASI_SDK_PATH` le désigne, sinon il est attendu dans
//! `target/wasi/sdk`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Result, command, require_tool, root};

const TARGET: &str = "wasm32-wasip1-threads";
/// Même version pour tous : le clang de Rust et celui du SDK doivent s'entendre.
const SDK: u32 = 35;

fn sdk() -> Result<PathBuf> {
    let path = std::env::var_os("WASI_SDK_PATH")
        .map_or_else(|| root().join("target/wasi/sdk"), PathBuf::from);
    let found = fs::read_to_string(path.join("VERSION")).map_err(|_| {
        format!(
            "wasi-sdk {SDK} introuvable dans {} : à télécharger sur \
             https://github.com/WebAssembly/wasi-sdk/releases, à décompresser là, ou \
             ailleurs avec WASI_SDK_PATH",
            path.display()
        )
    })?;
    if !found.trim_start().starts_with(&format!("{SDK}.")) {
        return Err(format!("wasi-sdk {SDK} attendu, trouvé : {}", found.trim()));
    }
    Ok(path)
}

/// Chemin que clang, `cc` et bindgen lisent de la même façon partout.
fn slashes(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// `cargo <args>` pour le navigateur, avec le C de wasi-sdk.
fn cargo(args: &[&str]) -> std::result::Result<Command, String> {
    let sdk = sdk()?;
    let exe = if cfg!(windows) { ".exe" } else { "" };
    let sysroot = format!("--sysroot={}", slashes(&sdk.join("share/wasi-sysroot")));
    let shim = slashes(&root().join("crates/uf-core-wasm/wasi"));
    let resources = fs::read_dir(sdk.join("lib/clang"))
        .map_err(|e| format!("lib/clang de wasi-sdk : {e}"))?
        .flatten()
        .next()
        .ok_or("lib/clang de wasi-sdk est vide")?
        .path();
    let cflags = format!(
        "{sysroot} -pthread -DSQLITE_THREADSAFE=1 \
         -D_WASI_EMULATED_SIGNAL -DNO_MMAP -Wno-incompatible-pointer-types \
         -isystem {shim} -include {shim}/shim.h"
    );
    let bindgen = format!(
        "{sysroot} -resource-dir={} -fvisibility=default",
        slashes(&resources)
    );
    let mut paths = vec![sdk.join("bin")];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let paths = std::env::join_paths(paths).map_err(|e| e.to_string())?;
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let mut cargo = command("cargo", &args);
    cargo
        .args(["--target", TARGET])
        .env("WASI_SDK_PATH", &sdk)
        .env("WASI_SDK", &sdk)
        .env("LIBCLANG_PATH", sdk.join("bin"))
        .env("PATH", paths)
        .env(
            "CC_wasm32_wasip1_threads",
            sdk.join(format!("bin/clang{exe}")),
        )
        .env(
            "AR_wasm32_wasip1_threads",
            sdk.join(format!("bin/llvm-ar{exe}")),
        )
        .env("CFLAGS_wasm32_wasip1_threads", cflags)
        .env("BINDGEN_EXTRA_CLANG_ARGS", bindgen);
    Ok(cargo)
}

pub fn web_core() -> Result {
    let status = cargo(&["build", "--profile", "web", "-p", "uf-core-wasm"])?
        .status()
        .map_err(|e| format!("cargo build : {e}"))?;
    if !status.success() {
        return Err("le cœur pour navigateur ne compile pas".to_owned());
    }
    let built = root().join(format!("target/{TARGET}/web/uf_core_wasm.wasm"));
    let wanted = root().join("apps/web/src/core/uf_core_wasm.wasm");
    let size = fs::copy(&built, &wanted).map_err(|e| format!("{} : {e}", built.display()))?;
    println!("{} : {} Ko", wanted.display(), size / 1024);
    Ok(())
}

/// Suites des scripts (`pm-compat`, bac à sable) et du moteur des automatisations,
/// telles que le navigateur les exécute.
pub fn test_scripts() -> Result {
    let hint = "wasmtime 36 (les versions récentes n'ont plus les fils WASI) : https://github.com/bytecodealliance/wasmtime/releases";
    require_tool("wasmtime", &["--version"], hint)?;
    // Les tests lisent leurs cas sous ce chemin, tel qu'il est écrit dans le code.
    let tests = root().join("tests");
    let seen = root()
        .join("crates")
        .join("uf-script")
        .display()
        .to_string()
        + "/../../tests";
    let runner = format!(
        "wasmtime run -W threads=y -S threads=y --dir {}::{seen}",
        slashes(&tests)
    );
    let status = cargo(&["test", "-p", "uf-script", "-p", "uf-runner"])?
        .env("CARGO_TARGET_WASM32_WASIP1_THREADS_RUNNER", runner)
        .status()
        .map_err(|e| format!("cargo test : {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("les scripts ne donnent pas les mêmes résultats en WASM".to_owned())
    }
}
