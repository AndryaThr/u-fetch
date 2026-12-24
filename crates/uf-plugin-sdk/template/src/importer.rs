use uf_plugin_sdk::importer::{Guest, ImportInput, ImportResult, ImportedRequest, PluginError};

struct Plugin;

impl Guest for Plugin {
    /// De 0 (format inconnu) à 100 (certain).
    fn detect(input: ImportInput) -> Result<u32, PluginError> {
        Ok(if input.text.starts_with("MON-FORMAT") { 100 } else { 0 })
    }

    fn import_content(input: ImportInput) -> Result<ImportResult, PluginError> {
        let requests = input
            .text
            .lines()
            .skip(1)
            .map(|url| ImportedRequest {
                folder: Vec::new(),
                name: url.to_owned(),
                method: "GET".to_owned(),
                url: url.to_owned(),
                headers: Vec::new(),
                body: None,
            })
            .collect();
        Ok(ImportResult {
            name: input.name,
            requests,
            warnings: Vec::new(),
        })
    }
}

uf_plugin_sdk::export_importer!(Plugin);
