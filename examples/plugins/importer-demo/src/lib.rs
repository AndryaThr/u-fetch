//! Plugin d'exemple `importer` : format texte « UFETCH-DEMO 1 ».
//!
//! ```text
//! UFETCH-DEMO 1
//! name: Ma collection
//! GET https://exemple.test/a | Première requête
//! POST https://exemple.test/b | Dossier / Deuxième requête
//! ```

use uf_plugin_sdk::importer::{Guest, ImportInput, ImportResult, ImportedRequest, PluginError};

const HEADER: &str = "UFETCH-DEMO 1";

struct ExampleImporter;

impl Guest for ExampleImporter {
    fn detect(input: ImportInput) -> Result<u32, PluginError> {
        let first = input.text.lines().next().map(str::trim);
        Ok(if first == Some(HEADER) { 100 } else { 0 })
    }

    fn import_content(input: ImportInput) -> Result<ImportResult, PluginError> {
        let mut lines = input.text.lines();
        if lines.next().map(str::trim) != Some(HEADER) {
            return Err(PluginError::InvalidInput(
                "en-tête UFETCH-DEMO 1 attendu".to_owned(),
            ));
        }
        let mut name = input.name.clone();
        let mut requests = Vec::new();
        for (index, line) in lines.enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(given) = line.strip_prefix("name:") {
                name = given.trim().to_owned();
                continue;
            }
            let (left, label) = match line.split_once('|') {
                Some((left, label)) => (left.trim(), Some(label.trim())),
                None => (line, None),
            };
            let mut parts = left.split_whitespace();
            let Some(method) = parts.next() else {
                return Err(PluginError::InvalidInput(format!(
                    "ligne {} vide",
                    index + 1
                )));
            };
            let Some(url) = parts.next() else {
                return Err(PluginError::InvalidInput(format!(
                    "ligne {} : URL manquante",
                    index + 1
                )));
            };
            if parts.next().is_some() {
                return Err(PluginError::InvalidInput(format!(
                    "ligne {} : jeton en trop",
                    index + 1
                )));
            }
            let label = label.filter(|label| !label.is_empty());
            // « Dossier / Nom » range la requête dans un dossier.
            let mut path: Vec<String> = label
                .unwrap_or(url)
                .split(" / ")
                .map(|part| part.trim().to_owned())
                .collect();
            let name = path.pop().unwrap_or_default();
            requests.push(ImportedRequest {
                folder: path,
                name,
                method: method.to_ascii_uppercase(),
                url: url.to_owned(),
                headers: Vec::new(),
                body: None,
            });
        }
        if requests.is_empty() {
            return Err(PluginError::InvalidInput("aucune requête".to_owned()));
        }
        Ok(ImportResult {
            name,
            requests,
            warnings: Vec::new(),
        })
    }
}

uf_plugin_sdk::export_importer!(ExampleImporter);
