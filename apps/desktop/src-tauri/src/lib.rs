//! Coque desktop d'u-fetch : fenêtres, dialogues et IPC Tauri autour d'`uf-app`.

#[cfg(feature = "spike")]
mod spike;

use std::path::{Path, PathBuf};
use std::str::FromStr as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tauri::ipc::{InvokeBody, InvokeResponseBody, JavaScriptChannelId};
use tauri::webview::{PageLoadEvent, PageLoadPayload};
use tauri::{Manager as _, Runtime, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt as _, FilePath};
use uf_app::command::{Args, Command, Sink, WriteFile};
use uf_app::{App, Host};
use uf_core::CoreError;

/// Dialogues et fenêtres du système.
struct Desktop(tauri::AppHandle);

fn local(path: Option<FilePath>) -> Option<PathBuf> {
    path?.into_path().ok()
}

impl Host for Desktop {
    fn pick_file(&self, label: &str, extensions: &[&str]) -> Option<PathBuf> {
        let dialog = self.0.dialog().file();
        let dialog = if extensions.is_empty() {
            dialog
        } else {
            dialog.add_filter(label, extensions)
        };
        local(dialog.blocking_pick_file())
    }

    fn pick_folder(&self) -> Option<PathBuf> {
        local(self.0.dialog().file().blocking_pick_folder())
    }

    fn save_file(&self, name: &str, write: WriteFile<'_>) -> Result<Option<String>, CoreError> {
        let picked = self.0.dialog().file().set_file_name(name);
        let Some(path) = local(picked.blocking_save_file()) else {
            return Ok(None);
        };
        write(&path)?;
        Ok(Some(path.display().to_string()))
    }

    /// Étiquette `w-<n>`, couverte par la capability `default`.
    fn open_window(&self, page: &str) -> Result<(), CoreError> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let label = format!("w-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        WebviewWindowBuilder::new(&self.0, label, WebviewUrl::App(Path::new(page).into()))
            .title("u-fetch")
            .inner_size(1200.0, 800.0)
            .min_inner_size(640.0, 400.0)
            .visible(!HIDDEN_WHILE_LOADING)
            // Sous Windows, celui de Tauri prend la place du glisser-déposer de la page.
            .disable_drag_drop_handler()
            .build()
            .map(drop)
            .map_err(|e| CoreError::new("window-open-failed").arg("reason", e.to_string()))
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        open::that_detached(url).map_err(|e| e.to_string())
    }
}

/// Appelle la commande que demande la page ; faux si elle n'existe pas.
#[cfg_attr(feature = "spike", allow(dead_code))]
fn invoke<R: Runtime>(commands: &[Command], invoke: tauri::ipc::Invoke<R>) -> bool {
    let message = &invoke.message;
    let Some(command) = commands.iter().find(|c| c.name == message.command()) else {
        return false;
    };
    let values = match message.payload() {
        InvokeBody::Json(serde_json::Value::Object(values)) => values.clone(),
        _ => serde_json::Map::new(),
    };
    let webview = message.webview();
    let app = webview.state::<App>().inner().clone();
    let open = Box::new(move |value: &serde_json::Value| {
        let channel = JavaScriptChannelId::from_str(value.as_str()?)
            .ok()?
            .channel_on::<_, InvokeResponseBody>(webview.clone());
        let sink: Sink = Arc::new(move |text| channel.send(InvokeResponseBody::Json(text)).is_ok());
        Some(sink)
    });
    let reply = (command.run)(app, Args::new(values, open));
    let resolver = invoke.resolver;
    tauri::async_runtime::spawn(async move {
        match reply.await {
            Ok(text) => resolver.resolve(InvokeResponseBody::Json(text)),
            Err(error) => resolver.reject(error),
        }
    });
    true
}

/// `frame.html`, dans une origine opaque : ni IPC, ni données de l'application.
#[cfg(any(test, not(feature = "spike")))]
fn frame() -> tauri::http::Response<Vec<u8>> {
    let page = include_bytes!("../../../../packages/ui/src/request/frame.html");
    let mut response = tauri::http::Response::new(page.to_vec());
    let headers = response.headers_mut();
    let value = tauri::http::HeaderValue::from_static;
    headers.insert("Content-Type", value("text/html; charset=utf-8"));
    headers.insert("Content-Security-Policy", value("sandbox allow-scripts"));
    response
}

/// Origine qui peut lire une réponse : celle de l'application. Une page isolée
/// (`frame.html`) a l'origine `null` : elle ne lit pas les réponses des autres
/// requêtes, même si la collection ajoute `uf.localhost` à ses origines.
#[cfg_attr(feature = "spike", allow(dead_code))]
fn readable_by(request: &tauri::http::Request<Vec<u8>>) -> tauri::http::HeaderValue {
    let origin = request.headers().get("Origin");
    origin
        .filter(|origin| *origin != "null")
        .cloned()
        .unwrap_or_else(|| tauri::http::HeaderValue::from_static("tauri://localhost"))
}

/// Protocole `uf://…/body/{exec_id}` et `uf://…/lines/{exec_id}` : lit les réponses
/// sans passer par l'IPC. `X-Body-Size` donne la taille totale d'un body. `uf://…/frame`
/// est la page isolée des contenus à scripts.
#[cfg(not(feature = "spike"))]
fn body_protocol(
    ctx: tauri::UriSchemeContext<'_, tauri::Wry>,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    use tauri::http::{Response, StatusCode};
    if request.uri().path() == "/frame" {
        responder.respond(frame());
        return;
    }
    let app = ctx.app_handle().state::<App>().inner().clone();
    let origin = readable_by(&request);
    std::thread::spawn(move || {
        let uri = request.uri();
        let mut response = Response::builder()
            .header("Access-Control-Allow-Origin", origin)
            .header("Access-Control-Expose-Headers", "X-Body-Size");
        let response = match uf_app::read_body(&app, uri.path(), uri.query().unwrap_or("")) {
            Ok(Some(chunk)) => {
                response = response.header("Content-Type", chunk.content_type);
                if let Some(size) = chunk.size {
                    response = response.header("X-Body-Size", size.to_string());
                }
                response.body(chunk.bytes)
            }
            Ok(None) => response.status(StatusCode::NOT_FOUND).body(Vec::new()),
            Err(_) => response
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Vec::new()),
        };
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

/// Une fenêtre affichée avant sa page est dessinée par WebKitGTK pendant que son
/// processus web attend le nôtre : tous deux restent bloqués 500 ms. Windows n'a pas
/// ce défaut, et y démarre plus vite avec une fenêtre visible.
const HIDDEN_WHILE_LOADING: bool = cfg!(target_os = "linux");

fn reveal(webview: &tauri::Webview, payload: &PageLoadPayload<'_>) {
    if HIDDEN_WHILE_LOADING && payload.event() == PageLoadEvent::Finished {
        let _ = webview.window().show();
    }
}

/// Lance l'application desktop.
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .on_page_load(reveal);
    #[cfg(not(feature = "spike"))]
    let app = {
        let commands = uf_app::commands();
        app.register_asynchronous_uri_scheme_protocol("uf", body_protocol)
            .invoke_handler(move |message| invoke(&commands, message))
    };
    #[cfg(feature = "spike")]
    let app = app
        .manage(spike::Bodies::default())
        .register_asynchronous_uri_scheme_protocol("uf", spike::protocol)
        .on_page_load(|webview, payload| {
            reveal(webview, payload);
            if !payload.url().path().ends_with("spike.html") {
                let _ = webview.eval("location.replace('/spike.html')");
            }
        })
        .invoke_handler(tauri::generate_handler![
            spike::spike_generate_body,
            spike::spike_stream,
            spike::spike_rss,
            spike::spike_report,
        ]);
    let mut context = tauri::generate_context!();
    for window in &mut context.config_mut().app.windows {
        window.visible = !HIDDEN_WHILE_LOADING;
    }
    let app = app
        .build(context)
        .expect("erreur au lancement de l'application");
    // Avant `run`, qui ouvre la fenêtre : la page trouve toujours l'application.
    app.manage(uf_app::start(Arc::new(Desktop(app.handle().clone()))));
    app.run(|app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            uf_app::stop(&app.state::<App>());
        }
    });
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tauri::test::{
        INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
    };
    use tauri::webview::InvokeRequest;
    use uf_app::command::{AppBuilder, Channel, command};

    use super::*;

    struct NoHost;

    impl Host for NoHost {
        fn pick_file(&self, _: &str, _: &[&str]) -> Option<PathBuf> {
            None
        }
        fn pick_folder(&self) -> Option<PathBuf> {
            None
        }
        fn save_file(&self, _: &str, _: WriteFile<'_>) -> Result<Option<String>, CoreError> {
            Ok(None)
        }
        fn open_window(&self, _: &str) -> Result<(), CoreError> {
            Ok(())
        }
        fn open_url(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[command]
    fn double(value: u32, on_step: Channel<u32>) -> Result<u32, CoreError> {
        let _ = on_step.send(value);
        if value == 0 {
            return Err(CoreError::new("zero"));
        }
        Ok(value * 2)
    }

    fn call(name: &str, args: Value) -> Result<Value, Value> {
        let commands = [double::command()];
        let app = mock_builder()
            .manage(AppBuilder::default().build(Arc::new(NoHost)))
            .invoke_handler(move |message| invoke::<MockRuntime>(&commands, message))
            .build(mock_context(noop_assets()))
            .expect("app");
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .expect("webview");
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        get_ipc_response(
            &webview,
            InvokeRequest {
                cmd: name.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: url.parse().expect("url"),
                body: InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        )
        .map(|body| body.deserialize().expect("json"))
    }

    #[test]
    fn pages_with_scripts_are_isolated() {
        let response = frame();
        assert_eq!(
            response.headers()["Content-Security-Policy"],
            "sandbox allow-scripts"
        );
        assert!(String::from_utf8_lossy(response.body()).contains("uf-frame"));
        let from = |origin| {
            let request = tauri::http::Request::builder().header("Origin", origin);
            readable_by(&request.body(Vec::new()).expect("request"))
        };
        assert_eq!(from("http://tauri.localhost"), "http://tauri.localhost");
        assert_eq!(from("null"), "tauri://localhost");
    }

    #[test]
    fn the_page_calls_commands_by_name() {
        let args = |value| json!({ "value": value, "onStep": "__CHANNEL__:7" });
        assert_eq!(call("double", args(21)), Ok(json!(42)));
        assert_eq!(call("double", args(0)).expect_err("erreur")["code"], "zero");
        assert!(call("absent", json!({})).is_err());
        let refused = call("double", json!({ "value": 1, "onStep": "x" })).expect_err("erreur");
        assert_eq!(refused["code"], "command-argument-invalid");
    }
}
