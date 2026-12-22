//! Affichage : textes traduits, couleurs, sortie machine.

use std::io::{IsTerminal, Write};

use fluent_bundle::{FluentArgs, FluentValue};
use serde::Serialize;
use uf_core::CoreError;
use uf_core::i18n::Localizer;

use crate::args::OutputFormat;

#[derive(Debug, Clone, Copy)]
pub enum Tone {
    Good,
    Bad,
    Dim,
    Strong,
}

/// Les résultats vont sur stdout, les messages et les erreurs sur stderr.
#[derive(Debug)]
pub struct Ui {
    pub words: Localizer,
    pub format: OutputFormat,
    pub quiet: bool,
    pub verbose: bool,
    pub color: bool,
    /// Couleurs sur stderr, décidées à part : souvent un seul des deux est redirigé.
    pub color_err: bool,
    /// Vrai si stdout est un terminal.
    pub terminal: bool,
}

/// Écrit sur stdout ; un tube fermé (`| head`) n'est pas une erreur.
fn put(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

impl Ui {
    pub fn new(words: Localizer, format: OutputFormat, no_color: bool) -> Self {
        let wanted = !no_color && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
        Self {
            words,
            format,
            quiet: false,
            verbose: false,
            color: wanted && std::io::stdout().is_terminal(),
            color_err: wanted && std::io::stderr().is_terminal(),
            terminal: std::io::stdout().is_terminal(),
        }
    }

    pub fn human(&self) -> bool {
        self.format == OutputFormat::Human
    }

    /// Texte `cli-<id>`.
    pub fn text(&self, id: &str, args: &[(&str, &str)]) -> String {
        self.message(&format!("cli-{id}"), args)
    }

    pub fn message(&self, id: &str, args: &[(&str, &str)]) -> String {
        let mut values = FluentArgs::new();
        for (name, value) in args {
            // Un nombre reste un nombre : les pluriels en dépendent.
            let number = value.len() < 16 && value.bytes().all(|b| b.is_ascii_digit());
            let value = match value.parse::<f64>() {
                Ok(number_value) if number => FluentValue::from(number_value),
                _ => FluentValue::from(*value),
            };
            values.set(*name, value);
        }
        self.words
            .message(id, Some(&values))
            .unwrap_or_else(|| id.to_owned())
    }

    pub fn paint(&self, tone: Tone, text: &str) -> String {
        styled(self.color, tone, text)
    }

    /// [`Ui::paint`], pour un texte écrit sur stderr.
    pub fn paint_err(&self, tone: Tone, text: &str) -> String {
        styled(self.color_err, tone, text)
    }

    /// Résultat pour l'humain ; muet en sortie machine.
    pub fn line(&self, text: &str) {
        if self.human() {
            put(&format!("{text}\n"));
        }
    }

    /// Texte brut sur stdout, quel que soit le format.
    pub fn raw(&self, bytes: &[u8]) {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(bytes).and_then(|()| out.flush());
    }

    /// Message de suivi, sur stderr.
    pub fn note(&self, text: &str) {
        if !self.quiet {
            eprintln!("{text}");
        }
    }

    /// Résultat machine : un document (`json`) ou une ligne (`jsonl`).
    pub fn data(&self, value: &impl Serialize) {
        let text = match self.format {
            OutputFormat::Human => return,
            OutputFormat::Json => serde_json::to_string_pretty(value),
            OutputFormat::Jsonl => serde_json::to_string(value),
        };
        put(&(text.unwrap_or_default() + "\n"));
    }

    /// Événement en cours de route, pour `jsonl` seulement.
    pub fn event(&self, value: &impl Serialize) {
        if self.format == OutputFormat::Jsonl {
            self.data(value);
        }
    }

    /// Erreur : traduite pour l'humain, `{ code, args }` pour une machine.
    pub fn error(&self, error: &CoreError) {
        if self.human() {
            let text = self.words.error(error);
            eprintln!("{}", self.text("error", &[("message", &text)]));
        } else {
            eprintln!("{}", serde_json::to_string(error).unwrap_or_default());
        }
    }
}

fn styled(on: bool, tone: Tone, text: &str) -> String {
    if !on {
        return text.to_owned();
    }
    let code = match tone {
        Tone::Good => 32,
        Tone::Bad => 31,
        Tone::Dim => 2,
        Tone::Strong => 1,
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

/// `35 ko` : taille lisible, unités de la langue (`cli-size-*`).
pub fn size(ui: &Ui, bytes: f64) -> String {
    let (value, unit) = if bytes < 1024.0 {
        (format!("{bytes:.0}"), "size-b")
    } else if bytes < 1024.0 * 1024.0 {
        (format!("{:.1}", bytes / 1024.0), "size-kb")
    } else {
        (format!("{:.1}", bytes / 1024.0 / 1024.0), "size-mb")
    };
    ui.text(unit, &[("value", &value)])
}
