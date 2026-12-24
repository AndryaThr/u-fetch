//! Plugin d'exemple `template-fn` : `{{fn:upper texte}}`.

use uf_plugin_sdk::template_fn::{Guest, PluginError};

struct ExampleTemplate;

impl Guest for ExampleTemplate {
    fn name() -> String {
        "upper".to_owned()
    }

    fn description() -> String {
        "Met le texte en majuscules (exemple).".to_owned()
    }

    fn evaluate(args: Vec<String>) -> Result<String, PluginError> {
        match args.as_slice() {
            [text] => Ok(text.to_uppercase()),
            _ => Err(PluginError::InvalidInput(
                "upper attend exactement un argument".to_owned(),
            )),
        }
    }
}

uf_plugin_sdk::export_template_fn!(ExampleTemplate);
