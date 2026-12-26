//! Contrôles de traduction (plan 06) : chaque clé existe dans les trois langues,
//! aucun texte en dur dans l'UI, clés inutilisées signalées.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use fluent_syntax::ast::Entry;

pub const LANGUAGES: [&str; 3] = ["en", "fr", "es"];

/// Erreurs bloquantes, puis avertissements.
pub fn check(root: &Path) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    // fichier -> langue -> clés
    let mut keys: BTreeMap<String, BTreeMap<&str, BTreeSet<String>>> = BTreeMap::new();
    for lang in LANGUAGES {
        for path in files(&root.join("locales").join(lang), &["ftl"]) {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let source = fs::read_to_string(&path).unwrap_or_default();
            let resource = match fluent_syntax::parser::parse(source) {
                Ok(r) => r,
                Err((_, errs)) => {
                    errors.push(format!(
                        "{} : {} erreur(s) de syntaxe Fluent",
                        rel(root, &path),
                        errs.len()
                    ));
                    continue;
                }
            };
            let set = keys.entry(name).or_default().entry(lang).or_default();
            for entry in resource.body {
                let id = match entry {
                    Entry::Message(m) => m.id.name,
                    Entry::Term(t) => format!("-{}", t.id.name),
                    _ => continue,
                };
                if !set.insert(id.clone()) {
                    errors.push(format!(
                        "locales/{lang}/{} : clé « {id} » en double",
                        rel_name(&path)
                    ));
                }
            }
        }
    }

    let mut all = BTreeSet::new();
    for (file, by_lang) in &keys {
        let union: BTreeSet<&String> = by_lang.values().flatten().collect();
        for lang in LANGUAGES {
            let have = by_lang.get(lang);
            for key in &union {
                if !have.is_some_and(|s| s.contains(*key)) {
                    errors.push(format!("locales/{lang}/{file} : clé « {key} » manquante"));
                }
            }
        }
        all.extend(union.into_iter().cloned());
    }

    let screens = ["packages/ui/src", "apps/web/admin"].map(|dir| files(&root.join(dir), &["tsx"]));
    for path in screens.into_iter().flatten() {
        if path.to_string_lossy().ends_with(".test.tsx") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap_or_default();
        for (line, text) in hardcoded_texts(&source) {
            errors.push(format!(
                "{}:{line} : texte en dur « {text} » (utiliser t(…))",
                rel(root, &path)
            ));
        }
    }

    let code: String = [
        root.join("packages"),
        root.join("apps"),
        root.join("crates"),
    ]
    .iter()
    .flat_map(|dir| files(dir, &["ts", "tsx", "rs"]))
    .filter(|p| !p.components().any(|c| c.as_os_str() == "node_modules"))
    .map(|p| fs::read_to_string(p).unwrap_or_default())
    .collect();
    for key in all.iter().filter(|k| !k.starts_with('-')) {
        if !is_used(key, &code) {
            warnings.push(format!("clé inutilisée : {key}"));
        }
    }
    (errors, warnings)
}

/// Texte d'un message simple (sans variable) de `locales/<lang>/<file>`.
pub fn message(root: &Path, lang: &str, file: &str, id: &str) -> Option<String> {
    use fluent_syntax::ast::{Entry, PatternElement};
    let source = fs::read_to_string(root.join("locales").join(lang).join(file)).ok()?;
    let resource = fluent_syntax::parser::parse(source).ok()?;
    resource.body.into_iter().find_map(|entry| match entry {
        Entry::Message(m) if m.id.name == id => Some(
            m.value?
                .elements
                .into_iter()
                .filter_map(|e| match e {
                    PatternElement::TextElement { value } => Some(value),
                    PatternElement::Placeable { .. } => None,
                })
                .collect(),
        ),
        _ => None,
    })
}

/// Une clé est utilisée si elle apparaît telle quelle, si un gabarit `préfixe-${`
/// la construit, ou, pour `error-<code>`, si le code apparaît comme chaîne.
fn is_used(key: &str, code: &str) -> bool {
    if code.contains(&format!("\"{key}\"")) || code.contains(&format!("`{key}`")) {
        return true;
    }
    if let Some(code_name) = key.strip_prefix("error-")
        && code.contains(&format!("\"{code_name}\""))
    {
        return true;
    }
    // Textes du CLI : `ui.text("id")` lit `cli-<id>`.
    if let Some(id) = key.strip_prefix("cli-")
        && code.contains(&format!("\"{id}\""))
    {
        return true;
    }
    // Gabarits TypeScript (`préfixe-${`) et Rust (`"préfixe-{`) ; `"cli-{` seul
    // couvrirait tout le CLI.
    key.rmatch_indices('-').any(|(i, _)| {
        let prefix = &key[..i];
        code.contains(&format!("`{prefix}-${{"))
            || (prefix != "cli" && code.contains(&format!("\"{prefix}-{{")))
    })
}

/// Textes JSX contenant des lettres, et attributs textuels littéraux.
fn hardcoded_texts(source: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (n, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
            continue;
        }
        // `=>` (fonction fléchée) n'ouvre pas de texte ; un texte JSX se termine
        // par `<` ou `{` sur la même ligne.
        let mut rest = line;
        while let Some(start) = rest.find('>') {
            let before = rest[..start].trim_start();
            // `a > b` est une comparaison : le formateur colle la fin d'une balise.
            let code = before.ends_with(['=', ' ']);
            rest = &rest[start + 1..];
            // Fin d'un paramètre de type (`glob<string>(`, `Omit<A, B> & {`), pas un texte JSX.
            if rest.trim_start().starts_with(['(', ')', '[', ',', '&']) {
                continue;
            }
            let Some(end) = rest.find(['<', '{']) else {
                break;
            };
            let text = rest[..end].trim();
            if !code && text.chars().any(char::is_alphabetic) {
                found.push((n + 1, text.to_owned()));
            }
            rest = &rest[end..];
        }
        for attr in ["title=\"", "placeholder=\"", "aria-label=\"", "alt=\""] {
            if let Some(i) = line.find(attr) {
                let value = line[i + attr.len()..].split('"').next().unwrap_or("");
                // Une adresse d'exemple ne se traduit pas.
                let address = !value.contains(' ') && value.contains(['.', ':']);
                if !address && value.chars().any(char::is_alphabetic) {
                    found.push((n + 1, value.to_owned()));
                }
            }
        }
    }
    found
}

fn files(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "node_modules" && name != "target" && name != "dist" {
                out.extend(files(&path, exts));
            }
        } else if path
            .extension()
            .is_some_and(|e| exts.iter().any(|x| e == *x))
        {
            out.push(path);
        }
    }
    out.sort();
    out
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn rel_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_hardcoded_jsx_text() {
        let src = "return <h1>Hello {name}</h1>;\nconst a = <p>{t(\"x\")}</p>;\n<input placeholder=\"Search\" />";
        let found: Vec<_> = hardcoded_texts(src).into_iter().map(|(_, t)| t).collect();
        assert_eq!(found, ["Hello", "Search"]);
        for code in [
            "const x = glob<string>(\"a/*.svg\", {",
            "failed.length > 0 && t(\"failed\", { count })",
            "}: Omit<Props, \"value\"> & {",
            "}: Pick<Props, \"value\">) {",
            "<input placeholder=\"https://\" />",
        ] {
            assert!(hardcoded_texts(code).is_empty(), "{code}");
        }
    }

    #[test]
    fn detects_dynamic_key_usage() {
        assert!(is_used("language-fr", "t(`language-${lang}`)"));
        assert!(is_used(
            "error-format-too-new",
            "CoreError::new(\"format-too-new\")"
        ));
        assert!(!is_used("app-title", "t(\"app-version\")"));
    }
}
