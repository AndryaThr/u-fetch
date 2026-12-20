//! Coque desktop d'u-fetch : des commandes Tauri fines au-dessus d'`uf-core`.
//!
//! Toute la logique vit dans `uf-core` ; ici on ne fait qu'exposer l'API à l'UI.

#[cfg(feature = "spike")]
mod spike;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use specta_typescript::Typescript;
use tauri::ipc::Channel;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_specta::{Builder, collect_commands};
use uf_core::settings::{
    Effective, JsonValue, Layer, SettingsFiles, SettingsStore, Watcher, from_json,
};
use uf_core::{CoreError, search::Match};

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

/// Familles de polices installées, lues hors du thread UI.
#[tauri::command]
async fn system_fonts() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(uf_core::fonts::system_fonts)
        .await
        .unwrap_or_default()
}

/// Classe les entrées de la palette `Ctrl+K` selon la requête.
#[tauri::command]
fn palette_search(query: String, items: Vec<String>) -> Vec<Match> {
    uf_core::search::fuzzy(&query, &items)
}

/// Ouvre une nouvelle fenêtre de l'application (étiquette `w-<n>`, couverte
/// par la capability `default`).
#[tauri::command]
fn open_window(app: tauri::AppHandle) -> Result<(), CoreError> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let label = format!("w-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    WebviewWindowBuilder::new(&app, label, WebviewUrl::App("index.html".into()))
        .title("u-fetch")
        .inner_size(1200.0, 800.0)
        .min_inner_size(640.0, 400.0)
        .build()
        .map(drop)
        .map_err(|e| CoreError::new("window-open-failed").arg("reason", e.to_string()))
}

/// Paramètres et abonnés aux changements du fichier utilisateur.
struct Settings {
    store: SettingsStore,
    subscribers: Mutex<Vec<Channel<Effective>>>,
    watcher: Mutex<Option<Watcher>>,
}

/// Paramètres effectifs, avec provenance et avertissements.
#[tauri::command]
fn settings_get(settings: State<'_, Settings>) -> Effective {
    settings.store.resolve().effective()
}

/// JSON Schema des paramètres (`schemas/settings.schema.json`).
#[tauri::command]
fn settings_schema() -> String {
    uf_core::settings::SCHEMA.to_owned()
}

/// Écrit une valeur dans une couche (`user` ou `collection`).
#[tauri::command]
fn settings_set(
    settings: State<'_, Settings>,
    scope: Layer,
    path: String,
    value: JsonValue,
) -> Result<Effective, CoreError> {
    Ok(settings
        .store
        .set(scope, &path, from_json(&value.0))?
        .effective())
}

/// Revient à la valeur héritée (`path` absent : toute la couche).
#[tauri::command]
fn settings_reset(
    settings: State<'_, Settings>,
    scope: Layer,
    path: Option<String>,
) -> Result<Effective, CoreError> {
    Ok(settings.store.reset(scope, path.as_deref())?.effective())
}

/// Remplace les paramètres utilisateur par un fichier YAML.
#[tauri::command]
fn settings_import(settings: State<'_, Settings>, yaml: String) -> Result<Effective, CoreError> {
    Ok(settings.store.import(&yaml)?.effective())
}

/// Texte YAML canonique d'une couche.
#[tauri::command]
fn settings_export(settings: State<'_, Settings>, scope: Layer) -> Result<String, CoreError> {
    settings.store.export(scope)
}

/// Reçoit les paramètres effectifs à chaque modification du fichier utilisateur
/// (éditeur externe, autre fenêtre).
#[tauri::command]
fn settings_watch(
    app: tauri::AppHandle,
    settings: State<'_, Settings>,
    on_change: Channel<Effective>,
) -> Result<(), CoreError> {
    settings.subscribers.lock().expect("verrou").push(on_change);
    let mut watcher = settings.watcher.lock().expect("verrou");
    if watcher.is_none() {
        let path = settings.store.user_file().to_path_buf();
        let handle = app.clone();
        let w = uf_core::settings::watch(&path, move || {
            let settings = handle.state::<Settings>();
            let effective = settings.store.resolve().effective();
            settings
                .subscribers
                .lock()
                .expect("verrou")
                .retain(|channel| channel.send(effective.clone()).is_ok());
        })
        .map_err(|e| CoreError::new("settings-watch-failed").arg("reason", e.to_string()))?;
        *watcher = Some(w);
    }
    Ok(())
}

fn builder() -> Builder<tauri::Wry> {
    // Commandes de l'app, suivies de celles passées en argument.
    macro_rules! app_commands {
        ($($extra:tt)*) => {
            collect_commands![
                app_info,
                ui_ready,
                system_fonts,
                palette_search,
                open_window,
                settings_get,
                settings_schema,
                settings_set,
                settings_reset,
                settings_import,
                settings_export,
                settings_watch,
                $($extra)*
            ]
        };
    }
    #[cfg(not(feature = "spike"))]
    let commands = app_commands![];
    #[cfg(feature = "spike")]
    let commands = app_commands![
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
        .register::<uf_core::CoreError>()
        .register::<Match>()
        .register::<Effective>()
        .register::<Layer>();
    let ui = Typescript::default()
        .header(HEADER)
        .export(&types, specta_serde::Format)?;
    Ok(Bindings { desktop, ui })
}

/// Lance l'application desktop.
pub fn run() {
    let builder = builder();
    let app = tauri::Builder::default().manage(Settings {
        store: SettingsStore::new(SettingsFiles::system()),
        subscribers: Mutex::new(Vec::new()),
        watcher: Mutex::new(None),
    });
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
