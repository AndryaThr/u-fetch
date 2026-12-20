//! Recherche floue (palette `Ctrl+K`, plan 07) : `nucleo-matcher`, comme Helix.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::Serialize;

/// Un élément retenu par [`fuzzy`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Match {
    /// Position de l'élément dans la liste reçue.
    pub index: u32,
    pub score: u32,
    /// Positions (en caractères Unicode, pas en octets) des lettres trouvées, croissantes.
    pub positions: Vec<u32>,
}

/// Classe `items` selon `query`, meilleur score d'abord (ordre d'origine à
/// égalité). Requête vide : tous les éléments, dans l'ordre.
pub fn fuzzy<S: AsRef<str>>(query: &str, items: &[S]) -> Vec<Match> {
    if query.trim().is_empty() {
        return (0..items.len() as u32)
            .map(|index| Match {
                index,
                score: 0,
                positions: Vec::new(),
            })
            .collect();
    }
    let mut config = Config::DEFAULT;
    config.prefer_prefix = true;
    let mut matcher = Matcher::new(config);
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut buf = Vec::new();
    let mut matches: Vec<Match> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let mut positions = Vec::new();
            let haystack = Utf32Str::new(item.as_ref(), &mut buf);
            let score = pattern.indices(haystack, &mut matcher, &mut positions)?;
            positions.sort_unstable();
            positions.dedup();
            Some(Match {
                index: index as u32,
                score,
                positions,
            })
        })
        .collect();
    matches.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_prefix_ranks_first() {
        let items = [
            "Close other tabs",
            "New tab",
            "Reopen closed tab",
            "Close tab",
        ];
        let found = fuzzy("close", &items);
        assert_eq!(found[0].index, 0);
        assert!(found.iter().take(2).all(|m| [0, 3].contains(&m.index)));
        assert_eq!(found[0].positions, [0, 1, 2, 3, 4]);
        assert!(!found.iter().any(|m| m.index == 1));
    }

    #[test]
    fn empty_query_keeps_everything_in_order() {
        let found = fuzzy("  ", &["b", "a"]);
        assert_eq!(found.iter().map(|m| m.index).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn ignores_case_and_accents() {
        let found = fuzzy("fenetre", &["Nouvelle fenêtre", "Onglet"]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].index, 0);
    }
}
