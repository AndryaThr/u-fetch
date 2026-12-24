use uf_plugin_sdk::codegen::{CodegenOptions, CodegenRequest, Guest, PluginError};

struct Plugin;

impl Guest for Plugin {
    fn id() -> String {
        "{{project-name}}".to_owned()
    }

    fn label() -> String {
        "{{project-name}}".to_owned()
    }

    /// Les secrets arrivent déjà masqués.
    fn generate(request: CodegenRequest, _options: CodegenOptions) -> Result<String, PluginError> {
        Ok(format!("{} {}\n", request.method, request.url))
    }
}

uf_plugin_sdk::export_codegen!(Plugin);
