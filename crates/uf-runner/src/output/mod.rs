//! Fichiers de sortie des automatisations (plan 33). Un [`Sink`] met en forme les
//! éléments au fur et à mesure : rien n'est gardé en mémoire. L'écriture passe par
//! [`OutputFile`], fourni par l'hôte.

mod rows;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uf_model::CoreError;
use uf_model::automation::{Output, OutputFormat, OutputMode};
use uf_vars::mask;

use self::rows::Rows;
use crate::expr::{Expr, text_of};

/// Fichier ouvert par l'hôte. Rien n'est visible à sa place définitive avant
/// `commit`, sauf en ajout (`append`).
pub trait OutputFile: Send {
    fn write(&mut self, bytes: &[u8]) -> Result<(), CoreError>;

    /// Écrit réellement ce qui attend et rend la taille du fichier.
    fn sync(&mut self) -> Result<u64, CoreError>;

    /// Revient à `length` octets.
    fn truncate(&mut self, length: u64) -> Result<(), CoreError>;

    /// Met le fichier à sa place définitive.
    fn commit(self: Box<Self>) -> Result<(), CoreError>;

    /// Abandonne l'écriture ; `keep` garde ce qui est écrit pour une reprise.
    fn abandon(self: Box<Self>, keep: bool);
}

/// Fichier à ouvrir.
#[derive(Debug)]
pub struct Opening<'a> {
    /// Chemin demandé, variables remplacées.
    pub file: &'a str,
    pub mode: OutputMode,
    /// Reprise : nom définitif déjà choisi, et taille à laquelle revenir.
    pub resume: Option<&'a Partial>,
}

/// Fichier inachevé d'une exécution interrompue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Partial {
    pub file: String,
    pub bytes: u64,
    pub items: u64,
    #[serde(default)]
    pub columns: Vec<String>,
}

/// Ce qu'écrit une sortie (`from`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Source {
    /// Rapport complet.
    All,
    /// Éléments cumulés d'une étape.
    Collected(String),
    /// Body d'une étape, octet pour octet.
    Body(String),
    Value(Expr),
}

impl Source {
    pub fn parse(from: &str) -> Result<Self, CoreError> {
        if from.trim() == "all" {
            return Ok(Source::All);
        }
        let expr = Expr::parse(from)?;
        if let Expr::Reference(reference) = &expr
            && let Some([root, step, rest @ ..]) = reference.plain()
            && root == "steps"
        {
            let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
            match rest.as_slice() {
                ["collected"] => return Ok(Source::Collected(step.clone())),
                ["body"] | ["page", "body"] => return Ok(Source::Body(step.clone())),
                _ => {}
            }
        }
        Ok(Source::Value(expr))
    }

    /// Étape dont vient la valeur.
    pub fn step(&self) -> Option<&String> {
        match self {
            Source::All => None,
            Source::Collected(step) | Source::Body(step) => Some(step),
            Source::Value(expr) => expr
                .references()
                .into_iter()
                .find(|reference| reference.segments[0] == "steps")?
                .segments
                .get(1),
        }
    }
}

/// Format demandé, sinon d'après l'extension.
pub(crate) fn format_of(output: &Output) -> Option<OutputFormat> {
    output.format.or_else(|| {
        let extension = output.file.rsplit_once('.')?.1.to_ascii_lowercase();
        match extension.as_str() {
            "json" => Some(OutputFormat::Json),
            "jsonl" | "ndjson" => Some(OutputFormat::Jsonl),
            "csv" => Some(OutputFormat::Csv),
            _ => None,
        }
    })
}

/// Séparateur du CSV : un seul caractère ASCII, `\t` compris.
pub(crate) fn separator(output: &Output) -> Option<u8> {
    match output.separator.as_deref() {
        None => Some(b','),
        Some("\\t") => Some(b'\t'),
        Some(text) => match text.as_bytes() {
            [byte] if byte.is_ascii() && !matches!(byte, b'"' | b'\n' | b'\r') => Some(*byte),
            _ => None,
        },
    }
}

/// Éléments écrits dans un fichier, un à un.
pub(crate) struct Sink {
    /// Nom choisi par l'hôte (horodaté au besoin).
    pub file: String,
    pub items: u64,
    format: OutputFormat,
    target: Box<dyn OutputFile>,
    rows: Rows,
    header: bool,
    /// Taille et colonnes à l'ouverture : `append` garde ce qui précède.
    start: u64,
    include_secrets: bool,
}

impl Sink {
    pub fn new(
        output: &Output,
        format: OutputFormat,
        file: String,
        mut target: Box<dyn OutputFile>,
        resume: Option<&Partial>,
    ) -> Result<Self, CoreError> {
        let start = target.sync()?;
        let mut columns = output.columns.clone();
        if let Some(partial) = resume {
            columns.clone_from(&partial.columns);
        }
        Ok(Self {
            file,
            items: resume.map_or(0, |partial| partial.items),
            format,
            target,
            rows: Rows::new(separator(output).unwrap_or(b','), columns),
            // Déjà écrit dans un fichier repris ou complété.
            header: output.header && start == 0,
            start,
            include_secrets: output.include_secrets,
        })
    }

    /// Recommence à vide : la valeur écrite a été remise à zéro.
    pub fn restart(&mut self, output: &Output) -> Result<(), CoreError> {
        self.items = 0;
        self.header = output.header && self.start == 0;
        self.rows = Rows::new(separator(output).unwrap_or(b','), output.columns.clone());
        self.target.truncate(self.start)
    }

    /// Revient à un état antérieur du même fichier.
    pub fn rollback(&mut self, output: &Output, to: &Partial) -> Result<(), CoreError> {
        self.items = to.items;
        self.header = output.header && self.start == 0 && to.bytes == 0;
        self.rows = Rows::new(separator(output).unwrap_or(b','), to.columns.clone());
        self.target.truncate(to.bytes)
    }

    pub fn write(&mut self, items: &[Value], secrets: &[String]) -> Result<(), CoreError> {
        let mut text = Vec::new();
        if self.format == OutputFormat::Csv && !items.is_empty() {
            self.rows.learn(items);
            if std::mem::take(&mut self.header) {
                self.rows.header(&mut text);
            }
        }
        for item in items {
            let masked;
            let item = if self.include_secrets {
                item
            } else {
                masked = masked_value(item, secrets);
                &masked
            };
            match self.format {
                OutputFormat::Jsonl => {
                    text.extend_from_slice(item.to_string().as_bytes());
                    text.push(b'\n');
                }
                OutputFormat::Json => {
                    text.extend_from_slice(if self.items == 0 { b"[\n  " } else { b",\n  " });
                    text.extend_from_slice(item.to_string().as_bytes());
                }
                OutputFormat::Csv => self.rows.row(item, &mut text),
                OutputFormat::Raw => text.extend_from_slice(text_of(item).as_bytes()),
            }
            self.items += 1;
        }
        self.target.write(&text)
    }

    /// Ce qui est sûrement sur le disque, pour reprendre ici.
    pub fn checkpoint(&mut self) -> Result<Partial, CoreError> {
        Ok(Partial {
            file: self.file.clone(),
            bytes: self.target.sync()?,
            items: self.items,
            columns: self.rows.columns().to_vec(),
        })
    }

    /// Termine le fichier et le met en place ; rend sa taille.
    pub fn commit(mut self) -> Result<u64, CoreError> {
        match self.format {
            OutputFormat::Json => {
                self.target
                    .write(if self.items == 0 { b"[]\n" } else { b"\n]\n" })?;
            }
            // Un export vide garde ses colonnes.
            OutputFormat::Csv if self.header => {
                let mut text = Vec::new();
                self.rows.header(&mut text);
                self.target.write(&text)?;
            }
            _ => {}
        }
        let bytes = self.target.sync()?;
        self.target.commit()?;
        Ok(bytes)
    }

    pub fn abandon(self, keep: bool) {
        self.target.abandon(keep);
    }
}

/// Copie d'une valeur, secrets masqués dans ses textes.
fn masked_value(value: &Value, secrets: &[String]) -> Value {
    match value {
        Value::String(text) => Value::String(mask(text, secrets)),
        Value::Array(items) => items.iter().map(|v| masked_value(v, secrets)).collect(),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), masked_value(value, secrets)))
                .collect(),
        ),
        // Un secret peut être un nombre.
        Value::Number(number) if secrets.contains(&number.to_string()) => Value::from("••••"),
        other => other.clone(),
    }
}

/// Valeur entière d'un fichier écrit d'un coup.
pub(crate) enum Content {
    /// Body tel que reçu.
    Bytes(Vec<u8>),
    Value(Value),
}

/// Écrit une valeur entière et met le fichier en place ; rend le nombre
/// d'éléments et la taille.
pub(crate) fn write_all(
    output: &Output,
    format: OutputFormat,
    file: String,
    mut target: Box<dyn OutputFile>,
    content: Content,
    secrets: &[String],
) -> Result<(u64, u64), CoreError> {
    let masking = !output.include_secrets;
    let bytes = match (format, content) {
        (OutputFormat::Raw, Content::Bytes(bytes)) => match std::str::from_utf8(&bytes) {
            // Un fichier binaire reste octet pour octet celui du serveur.
            Ok(text) if masking => mask(text, secrets).into_bytes(),
            _ => bytes,
        },
        (OutputFormat::Raw, Content::Value(value)) if masking => {
            mask(&text_of(&value), secrets).into_bytes()
        }
        (OutputFormat::Raw, Content::Value(value)) => text_of(&value).into_bytes(),
        (_, content) => {
            let value = match content {
                Content::Bytes(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
                    CoreError::new("response-not-json").arg("message", error.to_string())
                })?,
                Content::Value(value) => value,
            };
            match (format, value) {
                (OutputFormat::Json, value) if !value.is_array() => {
                    let value = if masking {
                        masked_value(&value, secrets)
                    } else {
                        value
                    };
                    let mut text = serde_json::to_vec_pretty(&value).unwrap_or_default();
                    text.push(b'\n');
                    text
                }
                (_, value) => {
                    let items = match value {
                        Value::Array(items) => items,
                        value => vec![value],
                    };
                    let mut sink = Sink::new(output, format, file, target, None)?;
                    sink.write(&items, secrets)?;
                    let count = sink.items;
                    return Ok((count, sink.commit()?));
                }
            }
        }
    };
    target.write(&bytes)?;
    let size = target.sync()?;
    target.commit()?;
    Ok((1, size))
}

#[cfg(test)]
mod tests;
