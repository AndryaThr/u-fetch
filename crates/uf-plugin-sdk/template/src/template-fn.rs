use uf_plugin_sdk::template_fn::{Guest, PluginError};

struct Plugin;

impl Guest for Plugin {
    /// Appelée par `{% raw %}{{fn:reverse texte}}{% endraw %}`.
    fn name() -> String {
        "reverse".to_owned()
    }

    fn description() -> String {
        "Retourne le texte à l'envers.".to_owned()
    }

    fn evaluate(args: Vec<String>) -> Result<String, PluginError> {
        Ok(args.join(" ").chars().rev().collect())
    }
}

uf_plugin_sdk::export_template_fn!(Plugin);
