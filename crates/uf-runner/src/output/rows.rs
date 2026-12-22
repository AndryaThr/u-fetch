//! Lignes CSV : colonnes déduites des premiers éléments ou listées, objets
//! imbriqués aplatis en `a.b`.

use serde_json::Value;

use crate::expr::text_of;

/// Colonne d'un élément qui n'est pas un objet.
const VALUE: &str = "value";

pub(super) struct Rows {
    separator: u8,
    columns: Vec<String>,
}

impl Rows {
    pub fn new(separator: u8, columns: Vec<String>) -> Self {
        Self { separator, columns }
    }

    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// Choisit les colonnes d'après la première page, si elles ne le sont pas.
    pub fn learn(&mut self, items: &[Value]) {
        if !self.columns.is_empty() {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        for item in items {
            flatten(item, String::new(), &mut |name| {
                if !seen.contains(&name) {
                    seen.insert(name.clone());
                    self.columns.push(name);
                }
            });
        }
    }

    fn record(&self, cells: impl Iterator<Item = String>, out: &mut Vec<u8>) {
        let mut writer = csv::WriterBuilder::new()
            .delimiter(self.separator)
            .from_writer(out);
        // Écrire dans un `Vec` n'échoue pas.
        let _ = writer.write_record(cells);
        let _ = writer.flush();
    }

    pub fn header(&self, out: &mut Vec<u8>) {
        if !self.columns.is_empty() {
            self.record(self.columns.iter().cloned(), out);
        }
    }

    pub fn row(&self, item: &Value, out: &mut Vec<u8>) {
        let cells = self
            .columns
            .iter()
            .map(|column| cell(item, column).map(text_of).unwrap_or_default());
        self.record(cells, out);
    }
}

/// Noms des colonnes d'un élément, dans l'ordre de ses champs.
fn flatten(value: &Value, name: String, column: &mut dyn FnMut(String)) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, value) in map {
                let name = if name.is_empty() {
                    key.clone()
                } else {
                    format!("{name}.{key}")
                };
                flatten(value, name, column);
            }
        }
        _ if name.is_empty() => column(VALUE.to_owned()),
        _ => column(name),
    }
}

/// Valeur d'une colonne `a.b` : un champ qui contient un point l'emporte.
fn cell<'a>(item: &'a Value, column: &str) -> Option<&'a Value> {
    let Value::Object(map) = item else {
        return (column == VALUE).then_some(item);
    };
    if let Some(value) = map.get(column) {
        return Some(value).filter(|value| !value.is_null());
    }
    column.match_indices('.').find_map(|(at, _)| {
        let inner = map.get(&column[..at])?;
        inner
            .is_object()
            .then(|| cell(inner, &column[at + 1..]))
            .flatten()
    })
}
