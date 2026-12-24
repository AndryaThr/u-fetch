//! Plugin d'exemple `exporter` : écrit le format texte « UFETCH-DEMO 1 ».

use uf_plugin_sdk::exporter::{ExportResult, Guest, ImportedRequest, PluginError};

struct ExampleExporter;

impl Guest for ExampleExporter {
    fn export_content(
        name: String,
        requests: Vec<ImportedRequest>,
    ) -> Result<ExportResult, PluginError> {
        let mut text = String::from("UFETCH-DEMO 1\n");
        text.push_str(&format!("name: {name}\n"));
        for request in &requests {
            let method = request.method.trim();
            if method.is_empty() || request.url.trim().is_empty() {
                return Err(PluginError::InvalidInput(format!(
                    "requête « {} » sans méthode ou URL",
                    request.name
                )));
            }
            let mut path = request.folder.clone();
            path.push(request.name.clone());
            text.push_str(&format!(
                "{method} {} | {}\n",
                request.url,
                path.join(" / ")
            ));
        }
        Ok(ExportResult {
            filename: "demo.ufp".to_owned(),
            text,
            files: Vec::new(),
            warnings: Vec::new(),
        })
    }
}

uf_plugin_sdk::export_exporter!(ExampleExporter);
