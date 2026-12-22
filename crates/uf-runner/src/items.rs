//! Éléments parcourus par `forEach` (plan 32) : liste d'une expression ou d'un
//! fichier CSV/JSON, lu en flux pour ne pas garder un gros fichier en mémoire.

use std::io::{self, BufReader, Bytes, Cursor, Read};

use serde_json::{Map, Value};
use uf_model::CoreError;

/// Éléments à venir ; une erreur interrompt la boucle.
pub type Items = Box<dyn Iterator<Item = Result<Value, CoreError>>>;

/// Format d'un fichier de données, d'après son extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    Json,
}

impl Format {
    pub fn of(file: &str) -> Option<Self> {
        match file.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "csv" => Some(Format::Csv),
            "json" => Some(Format::Json),
            _ => None,
        }
    }
}

/// Liste d'une valeur : tableau tel quel, texte JSON ou séparé par des virgules.
pub fn list(value: Value) -> Result<Vec<Value>, CoreError> {
    let not_a_list = || CoreError::new("automation-loop-list");
    match value {
        Value::Array(items) => Ok(items),
        Value::String(text) if text.trim_start().starts_with('[') => {
            serde_json::from_str(&text).map_err(|_| not_a_list())
        }
        Value::String(text) => Ok(text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(Value::from)
            .collect()),
        _ => Err(not_a_list()),
    }
}

/// Lignes d'un fichier de données, une à une.
pub fn read(file: &str, format: Format, source: Box<dyn Read>) -> Result<Items, CoreError> {
    let file = file.to_owned();
    let not_an_array = CoreError::new("automation-loop-file-array").arg("file", file.as_str());
    let invalid = move |message: String| {
        CoreError::new("automation-loop-file-invalid")
            .arg("file", file.as_str())
            .arg("message", message)
    };
    let source = without_bom(source).map_err(|error| invalid(error.to_string()))?;
    match format {
        Format::Json => Ok(Box::new(JsonItems::new(source).map(move |item| {
            item.map_err(|error| match error {
                JsonError::NotAnArray => not_an_array.clone(),
                JsonError::Invalid(message) => invalid(message),
            })
        }))),
        Format::Csv => {
            let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(source);
            let columns = reader
                .headers()
                .map_err(|error| invalid(error.to_string()))?
                .clone();
            Ok(Box::new(reader.into_records().map(move |record| {
                let record = record.map_err(|error| invalid(error.to_string()))?;
                let row: Map<String, Value> = columns
                    .iter()
                    .enumerate()
                    .map(|(index, column)| {
                        let cell = record.get(index).unwrap_or_default();
                        (column.to_owned(), Value::from(cell))
                    })
                    .collect();
                Ok(Value::Object(row))
            })))
        }
    }
}

type Source = io::Chain<Cursor<Vec<u8>>, Box<dyn Read>>;

/// Retire la marque UTF-8 qu'ajoute Excel, sinon collée au nom de la première colonne.
fn without_bom(mut source: Box<dyn Read>) -> io::Result<Source> {
    let mut start = Vec::with_capacity(3);
    source.by_ref().take(3).read_to_end(&mut start)?;
    if start == [0xEF, 0xBB, 0xBF] {
        start.clear();
    }
    Ok(Cursor::new(start).chain(source))
}

enum JsonError {
    /// Le document n'est pas un tableau, ou s'arrête avant sa fin.
    NotAnArray,
    Invalid(String),
}

/// Éléments du tableau JSON qui forme un document, analysés un par un.
struct JsonItems {
    bytes: Bytes<BufReader<Source>>,
    started: bool,
    ended: bool,
}

impl JsonItems {
    fn new(source: Source) -> Self {
        Self {
            bytes: BufReader::new(source).bytes(),
            started: false,
            ended: false,
        }
    }

    /// Octet suivant ; la fin du fichier est une erreur, le tableau étant ouvert.
    fn byte(&mut self) -> Result<u8, JsonError> {
        match self.bytes.next() {
            Some(byte) => byte.map_err(|error| JsonError::Invalid(error.to_string())),
            None => Err(JsonError::NotAnArray),
        }
    }

    fn read(&mut self) -> Result<Option<Value>, JsonError> {
        let first = !self.started;
        while !self.started {
            match self.byte()? {
                b'[' => self.started = true,
                byte if byte.is_ascii_whitespace() => {}
                _ => return Err(JsonError::NotAnArray),
            }
        }
        let mut item = Vec::new();
        let (mut depth, mut quoted, mut escaped) = (0u32, false, false);
        loop {
            let byte = self.byte()?;
            match byte {
                _ if escaped => escaped = false,
                b'\\' if quoted => escaped = true,
                b'"' => quoted = !quoted,
                _ if quoted => {}
                b'[' | b'{' => depth += 1,
                b',' if depth == 0 => break,
                b']' if depth == 0 => {
                    self.ended = true;
                    break;
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            item.push(byte);
        }
        if first && self.ended && item.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        serde_json::from_slice(&item)
            .map(Some)
            .map_err(|error| JsonError::Invalid(error.to_string()))
    }
}

impl Iterator for JsonItems {
    type Item = Result<Value, JsonError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.ended {
            return None;
        }
        let item = self.read();
        self.ended |= item.is_err();
        item.transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rows(file: &str, text: &str) -> Result<Vec<Value>, CoreError> {
        let source = Box::new(Cursor::new(text.as_bytes().to_vec()));
        read(file, Format::of(file).unwrap(), source)?.collect()
    }

    #[test]
    fn reads_csv_rows_as_objects() {
        assert_eq!(
            rows("a.csv", "\u{feff}id,name\n1,\"Ada, L.\"\n2\n").unwrap(),
            [
                json!({"id": "1", "name": "Ada, L."}),
                json!({"id": "2", "name": ""})
            ]
        );
        assert_eq!(rows("a.CSV", "id\n").unwrap(), [json!(null); 0]);
    }

    #[test]
    fn streams_json_arrays() {
        let text = r#" [ {"a":"],\"}","b":[1,{"c":2}]} , 3, "x,y", null ] "#;
        assert_eq!(
            rows("a.json", text).unwrap(),
            [
                json!({"a": "],\"}", "b": [1, {"c": 2}]}),
                json!(3),
                json!("x,y"),
                json!(null)
            ]
        );
        assert_eq!(rows("a.json", "[ ]").unwrap(), [json!(null); 0]);
        for (bad, code) in [
            ("", "array"),
            ("{}", "array"),
            ("[1", "array"),
            ("[1,]", "invalid"),
            ("[{},}]", "invalid"),
        ] {
            assert_eq!(
                rows("a.json", bad).unwrap_err().code,
                format!("automation-loop-file-{code}"),
                "{bad}"
            );
        }
        assert_eq!(Format::of("data/clients.xlsx"), None);
    }

    #[test]
    fn values_become_lists() {
        assert_eq!(list(json!([1, 2])).unwrap(), [json!(1), json!(2)]);
        assert_eq!(list(json!("a, b,,")).unwrap(), [json!("a"), json!("b")]);
        assert_eq!(list(json!("[1, \"b\"]")).unwrap(), [json!(1), json!("b")]);
        assert!(list(json!("")).unwrap().is_empty());
        for bad in [json!({"a": 1}), json!("[1"), json!(3)] {
            assert_eq!(list(bad).unwrap_err().code, "automation-loop-list");
        }
    }
}
