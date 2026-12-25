//! Traductions côté Rust (CLI, messages d'erreur), depuis les fichiers Fluent
//! `locales/<langue>/*.ftl`, partagés avec l'UI (plan 06).

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use uf_model::{CoreError, ErrorArg};
use unic_langid::LanguageIdentifier;

/// Langues livrées. L'anglais sert de repli.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Fr,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Fr, Lang::Es];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Fr => "fr",
            Lang::Es => "es",
        }
    }

    /// Première langue livrée parmi celles demandées (`fr-FR`, `es_ES.UTF-8`…), sinon `en`.
    pub fn negotiate<'a>(requested: impl IntoIterator<Item = &'a str>) -> Lang {
        requested
            .into_iter()
            .find_map(|tag| {
                let primary = tag.split(['-', '_', '.']).next()?.to_ascii_lowercase();
                Lang::ALL.into_iter().find(|l| l.code() == primary)
            })
            .unwrap_or(Lang::En)
    }

    /// Langue du système si elle est livrée, sinon `en`.
    pub fn system() -> Lang {
        // Dans un navigateur, l'hôte donne la langue de la page.
        #[cfg(target_os = "wasi")]
        let locales: Vec<String> = std::env::var("LANG").into_iter().collect();
        #[cfg(not(target_os = "wasi"))]
        let locales: Vec<String> = sys_locale::get_locales().collect();
        Lang::negotiate(locales.iter().map(String::as_str))
    }

    /// Langue choisie dans les paramètres ; `system` ou absente : celle du système.
    pub fn from_settings(settings: &uf_model::settings::AppSettings) -> Lang {
        settings
            .general
            .as_ref()
            .and_then(|general| general.language)
            .and_then(|language| {
                Lang::ALL
                    .into_iter()
                    .find(|lang| lang.code() == language.as_str())
            })
            .unwrap_or_else(Lang::system)
    }

    /// Fichiers Fluent lus par le cœur (l'UI lit aussi `app.ftl`).
    fn sources(self) -> &'static [&'static str] {
        macro_rules! ftl {
            ($lang:literal) => {
                &[
                    include_str!(concat!("../../../locales/", $lang, "/errors.ftl")),
                    include_str!(concat!("../../../locales/", $lang, "/languages.ftl")),
                    include_str!(concat!("../../../locales/", $lang, "/report.ftl")),
                    include_str!(concat!("../../../locales/", $lang, "/cli.ftl")),
                    include_str!(concat!("../../../locales/", $lang, "/convert.ftl")),
                    include_str!(concat!("../../../locales/", $lang, "/scan.ftl")),
                    include_str!(concat!("../../../locales/", $lang, "/mcp-server.ftl")),
                    include_str!(concat!("../../../locales/", $lang, "/load.ftl")),
                ]
            };
        }
        match self {
            Lang::En => ftl!("en"),
            Lang::Fr => ftl!("fr"),
            Lang::Es => ftl!("es"),
        }
    }
}

/// Traductions d'une langue, avec repli sur l'anglais message par message.
pub struct Localizer {
    bundles: Vec<FluentBundle<FluentResource>>,
}

impl std::fmt::Debug for Localizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localizer").finish_non_exhaustive()
    }
}

fn bundle(lang: Lang) -> FluentBundle<FluentResource> {
    let id: LanguageIdentifier = lang.code().parse().expect("code de langue valide");
    let mut bundle = FluentBundle::new(vec![id]);
    // Sortie terminal : pas de marques d'isolation bidi autour des arguments.
    bundle.set_use_isolating(false);
    for source in lang.sources() {
        let resource = FluentResource::try_new((*source).to_owned())
            .expect("fichier Fluent valide (vérifié par cargo xtask check)");
        bundle
            .add_resource(resource)
            .expect("aucune clé en double (vérifié par cargo xtask check)");
    }
    bundle
}

impl Localizer {
    pub fn new(lang: Lang) -> Self {
        let mut bundles = vec![bundle(lang)];
        if lang != Lang::En {
            bundles.push(bundle(Lang::En));
        }
        Self { bundles }
    }

    /// Texte du message `id`, ou `None` s'il n'existe dans aucune langue.
    pub fn message(&self, id: &str, args: Option<&FluentArgs>) -> Option<String> {
        self.bundles.iter().find_map(|bundle| {
            let pattern = bundle.get_message(id)?.value()?;
            let mut errors = Vec::new();
            let text = bundle.format_pattern(pattern, args, &mut errors);
            Some(text.into_owned())
        })
    }

    /// Texte d'une erreur du cœur ; un code inconnu donne `error-unknown`.
    pub fn error(&self, error: &CoreError) -> String {
        let mut args = FluentArgs::new();
        for (name, value) in &error.args {
            let value = match value {
                ErrorArg::Text(v) => FluentValue::from(v.as_str()),
                ErrorArg::Number(v) => FluentValue::from(*v),
            };
            args.set(name.as_str(), value);
        }
        args.set("code", FluentValue::from(error.code.as_str()));
        self.message(&error.message_id(), Some(&args))
            .or_else(|| self.message("error-unknown", Some(&args)))
            .unwrap_or_else(|| error.to_string())
    }
}

impl uf_runner::report::Words for Localizer {
    fn text(&self, id: &str, args: &[(&str, u32)]) -> String {
        let args: FluentArgs = args.iter().copied().collect();
        self.message(id, Some(&args))
            .unwrap_or_else(|| id.to_owned())
    }

    fn error(&self, error: &CoreError) -> String {
        Localizer::error(self, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiates_supported_languages() {
        assert_eq!(Lang::negotiate(["fr-FR"]), Lang::Fr);
        assert_eq!(Lang::negotiate(["es_ES.UTF-8"]), Lang::Es);
        assert_eq!(Lang::negotiate(["de-DE", "es"]), Lang::Es);
        assert_eq!(Lang::negotiate(["de-DE"]), Lang::En);
        assert_eq!(Lang::negotiate([]), Lang::En);
    }

    #[test]
    fn translates_core_errors_in_every_language() {
        let err = CoreError::new("no-such-code");
        let texts: Vec<String> = Lang::ALL
            .into_iter()
            .map(|l| Localizer::new(l).error(&err))
            .collect();
        assert_eq!(texts[0], "Unexpected error (no-such-code).");
        assert_eq!(texts[1], "Erreur inattendue (no-such-code).");
        assert_eq!(texts[2], "Error inesperado (no-such-code).");
    }

    #[test]
    fn translates_error_arguments() {
        let err = CoreError::new("format-too-new")
            .arg("found", 2u32)
            .arg("supported", 1u32);
        let text = Localizer::new(Lang::Fr).error(&err);
        assert!(
            text.starts_with("Ce fichier utilise le format 2 ;"),
            "{text}"
        );
    }
}
