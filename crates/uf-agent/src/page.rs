//! Les fichiers de l'interface web.

use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

/// Interface web construite par `yarn web:build`, embarquée dans le binaire.
#[derive(rust_embed::RustEmbed)]
#[folder = "../../apps/web/dist"]
#[allow_missing = true]
// Embarqué compressé : `<nom>.wasm.br`, écrit par `vite.config.ts`.
#[exclude = "*.wasm"]
struct Web;

const CSP: &str = "default-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; \
     script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'self'; \
     object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Page des contenus à scripts : isolée de l'application par son origine opaque.
const FRAME: &str = "frame.html";
const FRAME_CSP: &str = "sandbox allow-scripts";

/// Sans agent, le cœur tourne dans la page : elle joint directement les API qui
/// l'autorisent, et ses threads partagent leur mémoire (COOP et COEP).
const OPEN: &str = "'self' http: https: ws: wss:";

/// Page servie par un agent, qui travaille pour elle.
pub async fn web(uri: Uri) -> Response {
    let mut response = file(&uri);
    // Dit à la page que c'est un agent qui la sert (`apps/web/src/main.ts`).
    response
        .headers_mut()
        .insert("server-timing", HeaderValue::from_static("u-fetch-agent"));
    response
}

/// Page servie par un relais : elle fait tout elle-même, sauf joindre les API.
pub async fn alone(uri: Uri) -> Response {
    let mut response = file(&uri);
    let headers = response.headers_mut();
    if headers
        .get(header::CONTENT_SECURITY_POLICY)
        .is_some_and(|csp| csp == CSP)
    {
        let csp = CSP.replace("connect-src 'self'", &format!("connect-src {OPEN}"));
        if let Ok(csp) = HeaderValue::from_str(&csp) {
            headers.insert(header::CONTENT_SECURITY_POLICY, csp);
        }
    }
    headers.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        "cross-origin-embedder-policy",
        HeaderValue::from_static("require-corp"),
    );
    response
}

fn file(uri: &Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        path => path,
    };
    let compressed = path.ends_with(".wasm");
    let found = if compressed {
        Web::get(&format!("{path}.br"))
    } else {
        Web::get(path)
    };
    let Some(file) = found else {
        let status = StatusCode::NOT_FOUND;
        return if path == "index.html" {
            (
                status,
                "web interface missing: run `yarn web:build` first\n",
            )
                .into_response()
        } else {
            status.into_response()
        };
    };
    // Vite met l'empreinte du contenu dans le nom des fichiers d'`assets/`.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut response = (
        [
            (header::CONTENT_TYPE, content_type(path)),
            (header::CACHE_CONTROL, cache),
            (
                header::CONTENT_SECURITY_POLICY,
                if path == FRAME { FRAME_CSP } else { CSP },
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        file.data.into_owned(),
    )
        .into_response();
    if compressed {
        // Tous les navigateurs le lisent là où la page fonctionne : en HTTPS et sur
        // cet ordinateur.
        response
            .headers_mut()
            .insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
    }
    response
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}
