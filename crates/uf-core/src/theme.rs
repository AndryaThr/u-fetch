//! Schémas de couleurs (plan 10) : schémas intégrés, schémas personnalisés
//! `<config>/themes/*.yaml`, résolution d'`extends` et import VS Code.
//!
//! Les schémas intégrés sont les fichiers YAML de l'UI
//! (`packages/ui/src/theme/schemes/`), embarqués dans le binaire : le cœur et
//! l'interface lisent exactement les mêmes couleurs.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::record::{FromNode, ToNode};
pub use uf_model::theme::Theme;
use uf_store::yaml::{self, Document};

pub use crate::watch::Watcher;

/// JSON Schema des schémas de couleurs, généré depuis `uf-model`.
pub const SCHEMA: &str = include_str!("../../../schemas/theme.schema.json");

/// Schémas intégrés : identifiant → YAML (ordre de la liste).
const BUILTIN: &[(&str, &str)] = &[
    (
        "u-fetch-light",
        include_str!("../../../packages/ui/src/theme/schemes/u-fetch-light.yaml"),
    ),
    (
        "u-fetch-dark",
        include_str!("../../../packages/ui/src/theme/schemes/u-fetch-dark.yaml"),
    ),
    (
        "github-light",
        include_str!("../../../packages/ui/src/theme/schemes/github-light.yaml"),
    ),
    (
        "github-dark",
        include_str!("../../../packages/ui/src/theme/schemes/github-dark.yaml"),
    ),
    (
        "high-contrast-light",
        include_str!("../../../packages/ui/src/theme/schemes/high-contrast-light.yaml"),
    ),
    (
        "high-contrast-dark",
        include_str!("../../../packages/ui/src/theme/schemes/high-contrast-dark.yaml"),
    ),
    (
        "one-light",
        include_str!("../../../packages/ui/src/theme/schemes/one-light.yaml"),
    ),
    (
        "one-dark",
        include_str!("../../../packages/ui/src/theme/schemes/one-dark.yaml"),
    ),
    (
        "solarized-light",
        include_str!("../../../packages/ui/src/theme/schemes/solarized-light.yaml"),
    ),
    (
        "solarized-dark",
        include_str!("../../../packages/ui/src/theme/schemes/solarized-dark.yaml"),
    ),
    (
        "gruvbox-light",
        include_str!("../../../packages/ui/src/theme/schemes/gruvbox-light.yaml"),
    ),
    (
        "gruvbox-dark",
        include_str!("../../../packages/ui/src/theme/schemes/gruvbox-dark.yaml"),
    ),
    (
        "catppuccin-latte",
        include_str!("../../../packages/ui/src/theme/schemes/catppuccin-latte.yaml"),
    ),
    (
        "catppuccin-mocha",
        include_str!("../../../packages/ui/src/theme/schemes/catppuccin-mocha.yaml"),
    ),
    (
        "nord",
        include_str!("../../../packages/ui/src/theme/schemes/nord.yaml"),
    ),
    (
        "dracula",
        include_str!("../../../packages/ui/src/theme/schemes/dracula.yaml"),
    ),
    (
        "tokyo-night",
        include_str!("../../../packages/ui/src/theme/schemes/tokyo-night.yaml"),
    ),
    (
        "monokai",
        include_str!("../../../packages/ui/src/theme/schemes/monokai.yaml"),
    ),
    (
        "u-fetch-light-cb",
        include_str!("../../../packages/ui/src/theme/schemes/u-fetch-light-cb.yaml"),
    ),
    (
        "u-fetch-dark-cb",
        include_str!("../../../packages/ui/src/theme/schemes/u-fetch-dark-cb.yaml"),
    ),
];

/// Identifiants des schémas intégrés, dans l'ordre de la liste.
pub fn builtin_ids() -> Vec<&'static str> {
    BUILTIN.iter().map(|(id, _)| *id).collect()
}

/// Texte YAML d'un schéma intégré.
pub fn builtin_yaml(id: &str) -> Option<&'static str> {
    BUILTIN
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, text)| *text)
}

/// Lit un schéma (nom, `extends`, jetons) depuis son texte YAML.
pub fn parse(text: &str) -> Result<Theme, CoreError> {
    let doc = yaml::parse(text)?;
    Theme::from_node(doc.root, "")
}

/// Texte YAML canonique d'un schéma.
pub fn to_yaml(theme: &Theme) -> String {
    yaml::emit(&Document {
        header: String::new(),
        root: theme.to_node(),
    })
}

/// Origine d'un schéma : livré avec l'application ou fichier utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum ThemeSource {
    Builtin,
    User,
}

/// Entrée de `themes_list` : de quoi peupler la liste sans charger les couleurs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    pub source: ThemeSource,
    /// Vrai si le fond (`bg`) est sombre.
    pub dark: bool,
    pub extends: Option<String>,
}

/// Dossier des schémas personnalisés, `<config>/themes` par défaut.
#[derive(Debug, Clone)]
pub struct ThemeSet {
    dir: PathBuf,
}

impl ThemeSet {
    /// Dossier système : `<config>/themes`.
    pub fn system() -> Self {
        Self::new(crate::paths::config_dir().join("themes"))
    }

    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.yaml"))
    }

    /// Lit le fichier brut d'un schéma (sans résoudre `extends`) : le fichier
    /// utilisateur l'emporte sur le schéma intégré de même identifiant.
    pub fn read(&self, id: &str) -> Result<Theme, CoreError> {
        let path = self.file(id);
        if path.is_file() {
            let text = std::fs::read_to_string(&path).map_err(|e| io_error(&path, e))?;
            return parse(&text).map_err(|e| with_path(e, &path));
        }
        match builtin_yaml(id) {
            Some(text) => parse(text),
            None => Err(CoreError::new("theme-not-found").arg("name", id)),
        }
    }

    /// Schéma résolu (`extends` appliqué) : les jetons du parent, puis les siens.
    pub fn get(&self, id: &str) -> Result<Theme, CoreError> {
        self.resolve(id, &mut Vec::new())
    }

    fn resolve(&self, id: &str, seen: &mut Vec<String>) -> Result<Theme, CoreError> {
        if seen.iter().any(|s| s == id) {
            let mut chain = seen.clone();
            chain.push(id.to_owned());
            return Err(CoreError::new("theme-extends-cycle").arg("chain", chain.join(" → ")));
        }
        let own = self.read(id)?;
        seen.push(id.to_owned());
        let mut theme = match own.extends.as_deref() {
            Some(parent) if !parent.is_empty() => self.resolve(parent, seen)?,
            _ => Theme::default(),
        };
        theme.colors.extend(own.colors);
        theme.syntax.extend(own.syntax);
        theme.shapes.extend(own.shapes);
        theme.labels.extend(own.labels);
        if own.name.is_some() {
            theme.name = own.name;
        }
        if theme.name.is_none() {
            theme.name = Some(id.to_owned());
        }
        theme.extends = None;
        theme.schema = None;
        Ok(theme)
    }

    /// Liste des schémas intégrés puis personnalisés. Un fichier invalide est
    /// ignoré (il ne bloque pas les autres).
    pub fn list(&self) -> Vec<ThemeInfo> {
        let mut out: Vec<ThemeInfo> = Vec::new();
        let mut known: Vec<String> = Vec::new();
        for (id, _) in BUILTIN {
            let source = if self.file(id).is_file() {
                ThemeSource::User
            } else {
                ThemeSource::Builtin
            };
            let Ok(raw) = self.read(id) else {
                continue;
            };
            out.push(self.info(id, source, &raw));
            known.push((*id).to_owned());
        }
        let mut extra: Vec<String> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|e| e != "yaml") {
                    continue;
                }
                let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                    continue;
                };
                if !known.contains(&id) && !extra.contains(&id) {
                    extra.push(id);
                }
            }
        }
        extra.sort();
        for id in extra {
            let Ok(raw) = self.read(&id) else {
                continue;
            };
            out.push(self.info(&id, ThemeSource::User, &raw));
        }
        out
    }

    fn info(&self, id: &str, source: ThemeSource, raw: &Theme) -> ThemeInfo {
        let dark = self
            .get(id)
            .ok()
            .and_then(|theme| theme.colors.get("bg").cloned())
            .and_then(|bg| luminance(&bg))
            .is_some_and(|value| value < 0.4);
        ThemeInfo {
            id: id.to_owned(),
            name: raw.name.clone().unwrap_or_else(|| id.to_owned()),
            source,
            dark,
            extends: raw.extends.clone(),
        }
    }

    /// Écrit un schéma utilisateur `<dir>/<id>.yaml` en forme canonique.
    /// Un identifiant intégré est refusé (`theme-builtin-readonly`) : il faut
    /// dupliquer le schéma sous un autre identifiant.
    pub fn save(&self, id: &str, theme: &Theme) -> Result<ThemeInfo, CoreError> {
        validate_id(id)?;
        if builtin_yaml(id).is_some() {
            return Err(CoreError::new("theme-builtin-readonly").arg("name", id));
        }
        let text = to_yaml(theme);
        std::fs::create_dir_all(&self.dir).map_err(|e| io_error(&self.dir, e))?;
        let path = self.file(id);
        write_atomic(&path, &text)?;
        let raw = self.read(id)?;
        Ok(self.info(id, ThemeSource::User, &raw))
    }

    /// Supprime un schéma utilisateur.
    pub fn remove(&self, id: &str) -> Result<(), CoreError> {
        validate_id(id)?;
        let path = self.file(id);
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| io_error(&path, e))?;
            return Ok(());
        }
        if builtin_yaml(id).is_some() {
            return Err(CoreError::new("theme-builtin-readonly").arg("name", id));
        }
        Err(CoreError::new("theme-not-found").arg("name", id))
    }

    /// Texte YAML canonique d'un schéma résolu (pour l'export).
    pub fn export(&self, id: &str) -> Result<String, CoreError> {
        Ok(to_yaml(&self.get(id)?))
    }
}

fn validate_id(id: &str) -> Result<(), CoreError> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if valid {
        Ok(())
    } else {
        Err(CoreError::new("theme-invalid-id").arg("name", id))
    }
}

fn with_path(mut error: CoreError, path: &Path) -> CoreError {
    error
        .args
        .entry("path".to_owned())
        .or_insert_with(|| path.display().to_string().into());
    error
}

fn io_error(path: &Path, e: std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", e.to_string())
}

/// Écriture atomique (fichier temporaire puis renommage).
fn write_atomic(path: &Path, text: &str) -> Result<(), CoreError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        uf_model::platform::process_id()
    ));
    std::fs::write(&tmp, text).map_err(|e| io_error(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_error(path, e)
    })
}

/// Luminance relative WCAG d'une couleur `#rrggbb`.
fn luminance(hex: &str) -> Option<f64> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let channel = |i: usize| -> Option<f64> {
        let c = u8::from_str_radix(&digits[i..i + 2], 16).ok()? as f64 / 255.0;
        Some(if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        })
    };
    Some(0.2126 * channel(0)? + 0.7152 * channel(2)? + 0.0722 * channel(4)?)
}

/// Surveille le dossier des schémas (fichiers `.yaml` créés, modifiés ou
/// supprimés) et appelle `on_change` après 50 ms sans nouvel événement.
/// Garder la valeur renvoyée : la surveillance s'arrête avec elle.
pub fn watch(
    dir: &Path,
    on_change: impl Fn() + Send + 'static,
) -> notify::Result<crate::watch::Watcher> {
    crate::watch::watch(
        dir,
        false,
        |path| path.extension().is_some_and(|e| e == "yaml"),
        move |_| on_change(),
    )
}

// ---- Import VS Code --------------------------------------------------------

/// Retire les commentaires et virgules finales d'un JSONC (VS Code).
fn strip_jsonc(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            if c == '\\' && i + 1 < chars.len() {
                out.push(c);
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            out.push(c);
            if c == '"' {
                in_string = false;
            }
            i += 1;
        } else if c == '"' {
            in_string = true;
            out.push(c);
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
        } else if c == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if matches!(chars.get(j), Some('}') | Some(']')) {
                i += 1;
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Normalise une couleur VS Code (`#rgb`, `#rrggbb`, `#rrggbbaa`) en `#rrggbb`.
fn vscode_hex(value: &str) -> Option<String> {
    let digits = value.trim().strip_prefix('#')?;
    let valid = digits.chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return None;
    }
    match digits.len() {
        3 => {
            let mut out = String::from("#");
            for c in digits.chars() {
                out.push(c);
                out.push(c);
            }
            Some(out.to_ascii_lowercase())
        }
        6 => Some(format!("#{}", digits.to_ascii_lowercase())),
        8 => Some(format!("#{}", digits[..6].to_ascii_lowercase())),
        _ => None,
    }
}

/// Correspondance `colors` VS Code → jetons u-fetch (première clé trouvée).
const VSCODE_COLORS: &[(&str, &[&str])] = &[
    ("bg", &["editor.background"]),
    (
        "bg-subtle",
        &["sideBar.background", "editorWidget.background"],
    ),
    (
        "bg-raised",
        &[
            "editorWidget.background",
            "dropdown.background",
            "tab.activeBackground",
        ],
    ),
    (
        "bg-hover",
        &["list.hoverBackground", "toolbar.hoverBackground"],
    ),
    (
        "bg-selected",
        &[
            "list.activeSelectionBackground",
            "editor.selectionBackground",
        ],
    ),
    ("fg", &["editor.foreground", "foreground"]),
    (
        "fg-muted",
        &["descriptionForeground", "editorLineNumber.foreground"],
    ),
    (
        "border",
        &["panel.border", "editorGroup.border", "contrastBorder"],
    ),
    ("accent", &["button.background", "focusBorder"]),
    ("accent-fg", &["button.foreground"]),
    ("focus", &["focusBorder"]),
    (
        "warning",
        &["editorWarning.foreground", "list.warningForeground"],
    ),
    ("danger", &["errorForeground", "editorError.foreground"]),
    ("success", &["terminal.ansiGreen", "testing.iconPassed"]),
    ("mark", &["editor.selectionBackground"]),
    ("diff.added-bg", &["diffEditor.insertedTextBackground"]),
    ("diff.removed-bg", &["diffEditor.removedTextBackground"]),
    ("method.get", &["terminal.ansiGreen"]),
    ("method.post", &["terminal.ansiYellow"]),
    ("method.put", &["terminal.ansiBlue"]),
    ("method.patch", &["terminal.ansiMagenta"]),
    ("method.delete", &["terminal.ansiRed"]),
    ("method.head", &["terminal.ansiCyan"]),
    ("method.options", &["editorLineNumber.foreground"]),
    ("status.1xx", &["terminal.ansiCyan"]),
    ("status.2xx", &["terminal.ansiGreen"]),
    ("status.3xx", &["terminal.ansiBlue"]),
    ("status.4xx", &["terminal.ansiYellow"]),
    ("status.5xx", &["terminal.ansiRed"]),
    (
        "diff.added",
        &[
            "gitDecoration.addedResourceForeground",
            "terminal.ansiGreen",
        ],
    ),
    (
        "diff.removed",
        &[
            "gitDecoration.deletedResourceForeground",
            "terminal.ansiRed",
        ],
    ),
    ("log.sent", &["terminal.ansiBlue"]),
    ("log.received", &["terminal.ansiGreen"]),
    ("log.system", &["editorLineNumber.foreground"]),
    ("git.added", &["gitDecoration.addedResourceForeground"]),
    (
        "git.modified",
        &["gitDecoration.modifiedResourceForeground"],
    ),
    ("git.deleted", &["gitDecoration.deletedResourceForeground"]),
    (
        "git.conflict",
        &["gitDecoration.conflictingResourceForeground"],
    ),
    ("graph.1", &["terminal.ansiBlue"]),
    ("graph.2", &["terminal.ansiGreen"]),
    ("graph.3", &["terminal.ansiYellow"]),
    ("graph.4", &["terminal.ansiMagenta"]),
    ("timing.dns", &["terminal.ansiCyan"]),
    ("timing.connect", &["terminal.ansiBlue"]),
    ("timing.tls", &["terminal.ansiMagenta"]),
    ("timing.wait", &["terminal.ansiYellow"]),
    ("timing.download", &["terminal.ansiGreen"]),
];

/// Scopes TextMate → jetons de syntaxe (du plus précis au plus général).
const VSCODE_SCOPES: &[(&str, &str)] = &[
    ("comment", "comment"),
    ("punctuation.definition.comment", "comment"),
    ("string", "string"),
    ("punctuation.definition.string", "string"),
    ("constant.character", "string"),
    ("constant.numeric", "number"),
    ("constant.language", "number"),
    ("keyword", "keyword"),
    ("storage.type", "keyword"),
    ("storage", "keyword"),
    ("entity.name.function", "function"),
    ("support.function", "function"),
    ("variable.function", "function"),
    ("entity.name.tag", "tag"),
    ("punctuation.definition.tag", "tag"),
    ("entity.other.attribute-name", "attribute"),
    ("support.type.property-name", "property"),
    ("variable.other.property", "property"),
    ("meta.object-literal.key", "property"),
    ("variable", "variable"),
    ("punctuation", "punctuation"),
];

fn scope_key(scope: &str) -> Option<&'static str> {
    let leaf = scope.split_whitespace().last().unwrap_or(scope);
    VSCODE_SCOPES.iter().find_map(|(pattern, key)| {
        (leaf == *pattern || leaf.starts_with(&format!("{pattern}."))).then_some(*key)
    })
}

/// Importe un thème VS Code (JSON/JSONC) : `colors` → jetons et `tokenColors`
/// (scopes TextMate) → `syntax.*`. Les jetons non fournis héritent du schéma
/// `u-fetch-dark` (ou `u-fetch-light` si `"type": "light"`).
pub fn from_vscode(json: &str) -> Result<Theme, CoreError> {
    let cleaned = strip_jsonc(json);
    let value: serde_json::Value = serde_json::from_str(&cleaned)
        .map_err(|e| CoreError::new("theme-vscode-invalid").arg("message", e.to_string()))?;
    let Some(object) = value.as_object() else {
        return Err(CoreError::new("theme-vscode-invalid").arg("message", "objet JSON attendu"));
    };
    let light = object.get("type").and_then(|v| v.as_str()) == Some("light");
    let base_id = if light {
        "u-fetch-light"
    } else {
        "u-fetch-dark"
    };
    let base = parse(builtin_yaml(base_id).expect("schéma intégré présent"))?;
    let mut theme = Theme {
        name: object
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        ..base
    };
    let colors = object.get("colors").and_then(|v| v.as_object());
    if let Some(colors) = colors {
        for (token, keys) in VSCODE_COLORS {
            let found = keys.iter().find_map(|key| {
                colors
                    .get(*key)
                    .and_then(|v| v.as_str())
                    .and_then(vscode_hex)
            });
            if let Some(hex) = found {
                theme.colors.insert((*token).to_owned(), hex);
            }
        }
    }
    if let Some(rules) = object.get("tokenColors").and_then(|v| v.as_array()) {
        for rule in rules {
            let Some(foreground) = rule
                .get("settings")
                .and_then(|s| s.get("foreground"))
                .and_then(|v| v.as_str())
                .and_then(vscode_hex)
            else {
                continue;
            };
            let scopes = rule.get("scope");
            let list: Vec<&str> = match scopes {
                Some(serde_json::Value::String(text)) => text.split(',').collect(),
                Some(serde_json::Value::Array(items)) => {
                    items.iter().filter_map(|v| v.as_str()).collect()
                }
                _ => Vec::new(),
            };
            for scope in list {
                if let Some(key) = scope_key(scope) {
                    theme.syntax.insert(key.to_owned(), foreground.clone());
                }
            }
        }
    }
    Ok(theme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_jsonc_comments_and_trailing_commas() {
        let text = "{ // commentaire\n  \"a\": \"http://x//y\",\n  /* bloc */ \"b\": [1, 2,],\n}";
        let cleaned = strip_jsonc(text);
        let value: serde_json::Value = serde_json::from_str(&cleaned).unwrap();
        assert_eq!(value["a"], "http://x//y");
        assert_eq!(value["b"][1], 2);
    }

    #[test]
    fn normalizes_vscode_colours() {
        assert_eq!(vscode_hex("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(vscode_hex("#AABBCCDD").as_deref(), Some("#aabbcc"));
        assert_eq!(vscode_hex("red"), None);
    }

    #[test]
    fn maps_textmate_scopes() {
        assert_eq!(scope_key("comment.line.double-slash.js"), Some("comment"));
        assert_eq!(scope_key("punctuation.definition.string"), Some("string"));
        assert_eq!(scope_key("entity.name.function"), Some("function"));
        assert_eq!(
            scope_key("source.js entity.other.attribute-name"),
            Some("attribute")
        );
        assert_eq!(scope_key("unknown.scope"), None);
    }
}
