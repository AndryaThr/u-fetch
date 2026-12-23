//! Contraste des schémas de couleurs intégrés (plan 10) : ratio WCAG 2 des
//! paires texte/surface et graphique/surface. AA (4,5:1) partout, AAA (7:1)
//! pour les schémas `high-contrast-*` ; éléments graphiques : 3:1.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use uf_model::node::Node;

/// Couleurs d'un schéma résolu (`extends` appliqué) : `colors.*` et `syntax.*`.
pub type Scheme = BTreeMap<String, String>;

/// Paires vérifiées : (avant-plan, fond). Les jetons `syntax.*` sont ajoutés à part.
const TEXT_PAIRS: &[(&str, &str)] = &[
    ("fg", "bg"),
    ("fg-muted", "bg"),
    ("fg", "bg-subtle"),
    ("fg-muted", "bg-subtle"),
    ("fg", "bg-raised"),
    ("fg-muted", "bg-raised"),
    ("fg", "bg-hover"),
    ("fg", "bg-selected"),
    ("accent", "bg"),
    ("accent", "bg-subtle"),
    ("accent-fg", "accent"),
    ("warning", "bg"),
    ("danger", "bg"),
    ("success", "bg"),
    ("fg", "diff.added-bg"),
    ("fg", "diff.removed-bg"),
];

/// Préfixes de jetons de texte à vérifier contre `bg`.
const TEXT_PREFIXES: &[&str] = &[
    "method.",
    "status.",
    "log.",
    "git.",
    "diff.added",
    "diff.removed",
    "syntax.",
];

/// Éléments graphiques (3:1 contre `bg`).
const GRAPHIC_PREFIXES: &[&str] = &["graph.", "timing.", "focus"];

/// Lit `dir/*.yaml` et résout `extends`. Erreur si un schéma manque ou boucle.
pub fn load(dir: &Path) -> Result<BTreeMap<String, Scheme>, String> {
    let mut raw = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{} : {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "yaml") {
            continue;
        }
        let id = path.file_stem().unwrap().to_string_lossy().into_owned();
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let doc = uf_store::yaml::parse(&text).map_err(|e| format!("{id} : {e}"))?;
        raw.insert(id, doc.root);
    }
    raw.keys()
        .map(|id| Ok((id.clone(), resolve(&raw, id, &mut Vec::new())?)))
        .collect()
}

fn resolve(
    raw: &BTreeMap<String, Node>,
    id: &str,
    seen: &mut Vec<String>,
) -> Result<Scheme, String> {
    if seen.iter().any(|s| s == id) {
        return Err(format!("theme-extends-cycle : {} → {id}", seen.join(" → ")));
    }
    seen.push(id.to_owned());
    let Some(Node::Map(map)) = raw.get(id) else {
        return Err(format!("schéma introuvable : {id}"));
    };
    let mut scheme = match map.get("extends") {
        Some(Node::Scalar(parent)) => resolve(raw, &parent.text, seen)?,
        _ => Scheme::new(),
    };
    for (section, prefix) in [("colors", ""), ("syntax", "syntax.")] {
        if let Some(Node::Map(entries)) = map.get(section) {
            for (key, value) in &entries.0 {
                if let Node::Scalar(s) = value {
                    scheme.insert(format!("{prefix}{key}"), s.text.clone());
                }
            }
        }
    }
    Ok(scheme)
}

/// `#rrggbb` → luminance relative WCAG.
fn luminance(hex: &str) -> Option<f64> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |i: usize| -> Option<f64> {
        let c = u8::from_str_radix(&hex[i..i + 2], 16).ok()? as f64 / 255.0;
        Some(if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        })
    };
    Some(0.2126 * channel(0)? + 0.7152 * channel(2)? + 0.0722 * channel(4)?)
}

/// Ratio de contraste WCAG entre deux couleurs `#rrggbb`.
pub fn ratio(a: &str, b: &str) -> Option<f64> {
    let (la, lb) = (luminance(a)?, luminance(b)?);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    Some((hi + 0.05) / (lo + 0.05))
}

/// Paires sous le seuil, pour un schéma.
pub fn failures(id: &str, scheme: &Scheme) -> Vec<String> {
    let high = id.starts_with("high-contrast");
    let text_min = if high { 7.0 } else { 4.5 };
    let mut pairs: Vec<(String, String, f64)> = TEXT_PAIRS
        .iter()
        .map(|(f, b)| (f.to_string(), b.to_string(), text_min))
        .collect();
    for key in scheme.keys() {
        if TEXT_PREFIXES.iter().any(|p| key.starts_with(p)) && !key.ends_with("-bg") {
            pairs.push((key.clone(), "bg".into(), text_min));
        }
        if GRAPHIC_PREFIXES.iter().any(|p| key.starts_with(p)) {
            pairs.push((key.clone(), "bg".into(), 3.0));
        }
    }
    if high {
        pairs.push(("border".into(), "bg".into(), 3.0));
    }
    let mut out = Vec::new();
    for (fg, bg, min) in pairs {
        let (Some(f), Some(b)) = (scheme.get(&fg), scheme.get(&bg)) else {
            out.push(format!("{id} : jeton manquant {fg} ou {bg}"));
            continue;
        };
        match ratio(f, b) {
            Some(r) if r + 1e-9 >= min => {}
            Some(r) => out.push(format!(
                "{id} : {fg} {f} sur {bg} {b} = {r:.2}:1 (minimum {min}:1)"
            )),
            None => out.push(format!("{id} : couleur invalide {fg}={f} ou {bg}={b}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_wcag_ratios() {
        assert!((ratio("#000000", "#ffffff").unwrap() - 21.0).abs() < 1e-9);
        assert!((ratio("#777777", "#ffffff").unwrap() - 4.48).abs() < 0.01);
    }

    #[test]
    fn detects_extends_cycles() {
        let mut raw = BTreeMap::new();
        raw.insert(
            "a".to_owned(),
            uf_store::yaml::parse("extends: b\n").unwrap().root,
        );
        raw.insert(
            "b".to_owned(),
            uf_store::yaml::parse("extends: a\n").unwrap().root,
        );
        let err = resolve(&raw, "a", &mut Vec::new()).unwrap_err();
        assert!(err.starts_with("theme-extends-cycle"), "{err}");
    }

    #[test]
    fn builtin_schemes_pass_their_threshold() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/ui/src/theme/schemes");
        let schemes = load(&dir).unwrap();
        assert_eq!(schemes.len(), 20);
        // Témoin : un schéma faible doit échouer.
        let mut weak = schemes["u-fetch-light"].clone();
        weak.insert("fg-muted".into(), "#999999".into());
        assert!(!failures("u-fetch-light", &weak).is_empty());
        let all: Vec<String> = schemes.iter().flat_map(|(id, s)| failures(id, s)).collect();
        assert!(all.is_empty(), "\n{}", all.join("\n"));
    }
}
