//! Prompts prêts à l'emploi, dans la langue de l'utilisateur.

use fluent_bundle::FluentArgs;
use rmcp::model::{GetPromptResult, JsonObject, Prompt, PromptArgument, PromptMessage, Role};
use uf_core::CoreError;
use uf_core::i18n::Localizer;

/// Nom, clé Fluent, argument attendu et clé de sa description.
const PROMPTS: [(&str, &str, &str, &str); 4] = [
    (
        "tester_endpoint",
        "mcp-prompt-tester-endpoint",
        "id",
        "mcp-prompt-arg-id",
    ),
    (
        "diagnostiquer_echec",
        "mcp-prompt-diagnostiquer-echec",
        "id",
        "mcp-prompt-arg-failure",
    ),
    (
        "creer_automatisation",
        "mcp-prompt-creer-automatisation",
        "goal",
        "mcp-prompt-arg-goal",
    ),
    (
        "expliquer_reponse",
        "mcp-prompt-expliquer-reponse",
        "id",
        "mcp-prompt-arg-history",
    ),
];

fn text(words: &Localizer, key: &str, args: Option<&FluentArgs>) -> String {
    words.message(key, args).unwrap_or_else(|| key.to_owned())
}

pub(crate) fn list(words: &Localizer) -> Vec<Prompt> {
    PROMPTS
        .iter()
        .map(|(name, key, argument, description)| {
            let argument = PromptArgument::new(*argument)
                .with_description(text(words, description, None))
                .with_required(true);
            Prompt::new(*name, Some(text(words, key, None)), Some(vec![argument]))
        })
        .collect()
}

pub(crate) fn get(
    words: &Localizer,
    name: &str,
    arguments: Option<&JsonObject>,
) -> Result<GetPromptResult, CoreError> {
    let (_, key, argument, _) = PROMPTS
        .iter()
        .find(|(known, ..)| *known == name)
        .ok_or_else(|| CoreError::new("mcp-tool-unknown").arg("name", name))?;
    let given = arguments
        .and_then(|arguments| arguments.get(*argument))
        .and_then(|value| value.as_str())
        .ok_or_else(|| CoreError::new("mcp-arguments").arg("message", *argument))?;
    let mut args = FluentArgs::new();
    args.set(*argument, given);
    let message = text(words, &format!("{key}-text"), Some(&args));
    Ok(
        GetPromptResult::new(vec![PromptMessage::new_text(Role::User, message)])
            .with_description(text(words, key, None)),
    )
}
