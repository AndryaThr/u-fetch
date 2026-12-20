//! Coque desktop d'u-fetch : des commandes Tauri fines au-dessus d'`uf-core`.
//!
//! Toute la logique vit dans `uf-core` ; ici on ne fait qu'exposer l'API à l'UI.

#[cfg(feature = "spike")]
mod spike;

use specta_typescript::Typescript;
use tauri_specta::{Builder, collect_commands};

/// Renvoie le nom et la version de l'application.
#[tauri::command]
fn app_info() -> uf_core::AppInfo {
    uf_core::app_info()
}

/// L'UI est affichée et interactive. Avec `UF_BENCH=1`, l'événement est écrit
/// sur stdout pour le harnais de démarrage (`cargo xtask bench`, plan 05).
#[tauri::command]
fn ui_ready() {
    if std::env::var_os("UF_BENCH").is_some() {
        println!("UF_UI_READY");
    }
}

fn builder() -> Builder<tauri::Wry> {
    #[cfg(not(feature = "spike"))]
    let commands = collect_commands![app_info, ui_ready];
    #[cfg(feature = "spike")]
    let commands = collect_commands![
        app_info,
        ui_ready,
        spike::spike_generate_body,
        spike::spike_stream,
        spike::spike_rss,
        spike::spike_report::<tauri::Wry>
    ];
    Builder::<tauri::Wry>::new().commands(commands)
}

const HEADER: &str = "// Fichier généré depuis les types Rust : ne pas modifier.\n// Régénérer avec `cargo xtask gen`.\n";

/// Bindings TypeScript générés depuis Rust.
#[derive(Debug)]
pub struct Bindings {
    /// Commandes typées de l'IPC Tauri, pour `apps/desktop/src/bindings.ts`.
    pub desktop: String,
    /// Types seuls, sans dépendance à Tauri, pour `packages/ui/src/bindings.ts`.
    pub ui: String,
}

/// Génère les deux fichiers de bindings TypeScript.
pub fn bindings() -> Result<Bindings, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("uf-bindings-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("desktop.ts");
    builder().export(Typescript::default().header(HEADER), &path)?;
    let desktop = std::fs::read_to_string(&path)?;
    std::fs::remove_dir_all(&dir)?;

    let types = specta::Types::default()
        .register::<uf_core::AppInfo>()
        .register::<uf_core::CoreError>();
    let ui = Typescript::default()
        .header(HEADER)
        .export(&types, specta_serde::Format)?;
    Ok(Bindings { desktop, ui })
}

/// Lance l'application desktop.
pub fn run() {
    let builder = builder();
    let app = tauri::Builder::default();
    #[cfg(feature = "spike")]
    let app = app
        .manage(spike::Bodies::default())
        .register_asynchronous_uri_scheme_protocol("uf", spike::protocol)
        .on_page_load(|webview, payload| {
            if !payload.url().path().ends_with("spike.html") {
                let _ = webview.eval("location.replace('/spike.html')");
            }
        });
    app.invoke_handler(builder.invoke_handler())
        .run(tauri::generate_context!())
        .expect("erreur au lancement de l'application");
}
