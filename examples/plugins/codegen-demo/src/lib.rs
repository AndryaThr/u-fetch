//! Plugin d'exemple `codegen` : extrait lisible d'une requête HTTP.

use uf_plugin_sdk::codegen::{CodegenOptions, CodegenRequest, Guest, PluginError};

struct ExampleCodegen;

impl Guest for ExampleCodegen {
    fn id() -> String {
        "example-http".to_owned()
    }

    fn label() -> String {
        "Exemple HTTP (plugin)".to_owned()
    }

    fn generate(request: CodegenRequest, options: CodegenOptions) -> Result<String, PluginError> {
        let method = request.method.trim();
        if method.is_empty() {
            return Err(PluginError::InvalidInput("méthode vide".to_owned()));
        }
        let indent = " ".repeat(options.indent.max(1) as usize);
        let mut out = String::from("# Généré par example-codegen (plugin u-fetch)\n");
        out.push_str(&format!("{method} {}\n", request.url));
        for header in &request.headers {
            out.push_str(&format!("{indent}{}: {}\n", header.name, header.value));
        }
        if options.keep_variables {
            out.push_str("# variables laissées telles quelles\n");
        }
        if !options.secret_names.is_empty() {
            out.push_str(&format!(
                "# secrets masqués : {}\n",
                options.secret_names.join(", ")
            ));
        }
        match &request.body {
            Some(body) if !body.is_empty() => {
                out.push_str(&format!("# body ({})\n{body}\n", request.body_kind));
            }
            _ => {}
        }
        Ok(out)
    }
}

uf_plugin_sdk::export_codegen!(ExampleCodegen);
