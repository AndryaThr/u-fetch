use uf_plugin_sdk::exporter::{ExportResult, Guest, ImportedRequest, PluginError};

struct Plugin;

impl Guest for Plugin {
    fn export_content(
        name: String,
        requests: Vec<ImportedRequest>,
    ) -> Result<ExportResult, PluginError> {
        let lines: Vec<String> = requests
            .iter()
            .map(|request| format!("{} {}", request.method, request.url))
            .collect();
        Ok(ExportResult {
            filename: "export.txt".to_owned(),
            text: format!("# {name}\n{}\n", lines.join("\n")),
            files: Vec::new(),
            warnings: Vec::new(),
        })
    }
}

uf_plugin_sdk::export_exporter!(Plugin);
