//! Assistant IA local (plan 63) : commandes fines au-dessus de `uf_core::assistant`.
//!
//! Le serveur MCP de l'application (plan 52) sert de boîte à outils : mêmes
//! permissions, même lecture, même masquage. Les écritures ne sont jamais
//! appliquées par la boucle : elles reviennent en propositions et `assistant_apply`
//! n'est appelée qu'après confirmation dans l'interface.

use serde::Serialize;
use tauri::Manager as _;
use uf_core::CoreError;
use uf_core::assistant::{self as core_assistant, AssistantOutcome, Request};
use uf_core::i18n::Lang;
use uf_mcp::{Options as McpOptions, Server};
use uf_model::protocol::LlmRequest;
use uf_model::settings::AppSettings;

/// État de l'assistant pour la page de réglages et le panneau.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssistantStatus {
    pub enabled: bool,
    /// Tous les champs obligatoires sont là (modèle, et clé si un secret est nommé).
    pub configured: bool,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub has_key: bool,
}

fn settings_snapshot(app: &tauri::AppHandle, tree: &uf_core::tree::Tree) -> AppSettings {
    app.state::<crate::Settings>()
        .store
        .resolve_for(tree.root(), Vec::new())
        .settings
}

/// Clé d'API : un nom de variable secrète, ou un gabarit `{{nom}}`.
fn api_key(settings: &AppSettings, loaded: &uf_core::variables::LoadedVariables) -> Option<String> {
    let wanted = settings.assistant.as_ref()?.key_secret.as_deref()?.trim();
    if wanted.is_empty() {
        return None;
    }
    if let Some(value) = loaded.resolver.resolve(wanted) {
        return Some(value.value);
    }
    let rendered = loaded.resolver.render(wanted).ok()?.text;
    (rendered.trim() != wanted && !rendered.trim().is_empty()).then(|| rendered.trim().to_owned())
}

#[tauri::command]
pub(crate) async fn assistant_status(
    app: tauri::AppHandle,
    collection_id: String,
) -> Result<AssistantStatus, CoreError> {
    crate::blocking(move || {
        let (tree, _) = crate::open_tree(&app, &collection_id, None)?;
        let settings = settings_snapshot(&app, &tree);
        let loaded =
            crate::load_variables(&app, &tree, &collection_id, "collection/assistant.llm.yaml")?;
        let section = settings.assistant.as_ref();
        let model = section
            .and_then(|assistant| assistant.model.clone())
            .filter(|model| !model.trim().is_empty());
        let key = api_key(&settings, &loaded);
        Ok(AssistantStatus {
            enabled: section.is_some_and(|assistant| assistant.enabled),
            configured: model.is_some(),
            provider: section.map(|assistant| assistant.provider.as_str().to_owned()),
            model,
            has_key: key.is_some(),
        })
    })
    .await
}

/// Envoie un tour de conversation à l'assistant. Synchrone : un tour peut faire
/// plusieurs appels au modèle et durer ; la commande s'exécute hors du fil UI.
#[tauri::command]
pub(crate) async fn assistant_send(
    app: tauri::AppHandle,
    collection_id: String,
    prompt: String,
    context: Option<String>,
) -> Result<AssistantOutcome, CoreError> {
    crate::blocking(move || {
        let (tree, _) = crate::open_tree(&app, &collection_id, None)?;
        let settings = settings_snapshot(&app, &tree);
        let loaded =
            crate::load_variables(&app, &tree, &collection_id, "collection/assistant.llm.yaml")?;
        let key = api_key(&settings, &loaded);
        let mut secrets = uf_core::variables::secret_values(&loaded);
        if let Some(key) = &key {
            secrets.push(key.clone());
        }
        let options = core_assistant::options(&settings, key, secrets)?;
        let workspace = crate::agents::exposed(&app)
            .into_iter()
            .find(|workspace| workspace.id == collection_id)
            .ok_or_else(|| {
                CoreError::new("collection-unknown").arg("id", collection_id.as_str())
            })?;
        let server = Server::new(
            vec![workspace],
            McpOptions {
                lang: Some(Lang::from_settings(&settings)),
                ..McpOptions::default()
            },
        );
        let pipeline = crate::pipeline(&app, &tree, &collection_id);
        let model = |request: &LlmRequest| core_assistant::complete(&pipeline, request);
        core_assistant::run(
            &options,
            &server,
            &model,
            &Request {
                prompt,
                context,
                collection: Some(collection_id.clone()),
            },
        )
    })
    .await
}

/// Applique une proposition **après confirmation** de l'utilisateur.
#[tauri::command]
pub(crate) async fn assistant_apply(
    app: tauri::AppHandle,
    collection_id: String,
    path: String,
    content: String,
) -> Result<(), CoreError> {
    crate::tree_edit(app, collection_id, move |tree| {
        core_assistant::apply(tree, &path, &content)
    })
    .await
}
