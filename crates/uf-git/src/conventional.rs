//! Conventional Commits : lecture et construction du titre (plan 37).

/// Titre conforme à Conventional Commits.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConventionalCommit {
    /// `feat`, `fix`, `docs`…
    pub kind: String,
    pub scope: Option<String>,
    pub breaking: bool,
    pub description: String,
}

/// Types proposés par l'aide ; d'autres types restent acceptés.
pub const TYPES: [&str; 11] = [
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert",
];

/// Lit la première ligne d'un message. Renvoie `None` si elle n'est pas
/// conventionnelle (type en minuscules, `: ` puis description non vide).
pub fn parse(message: &str) -> Option<ConventionalCommit> {
    let mut lines = message.lines();
    let headline = lines.next()?.trim();
    let colon = headline.find(": ")?;
    let left = &headline[..colon];
    let description = headline[colon + 2..].trim();
    if description.is_empty() {
        return None;
    }
    let (left, marker) = match left.strip_suffix('!') {
        Some(left) => (left, true),
        None => (left, false),
    };
    let (kind, scope) = match left.find('(') {
        Some(at) if left.ends_with(')') => {
            let scope = &left[at + 1..left.len() - 1];
            (
                &left[..at],
                (!scope.trim().is_empty()).then(|| scope.trim().to_owned()),
            )
        }
        Some(_) => return None,
        None => (left, None),
    };
    if kind.is_empty()
        || !kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return None;
    }
    let body_breaking = lines.any(|line| {
        let line = line.trim_start();
        line.starts_with("BREAKING CHANGE:") || line.starts_with("BREAKING-CHANGE:")
    });
    Some(ConventionalCommit {
        kind: kind.to_owned(),
        scope,
        breaking: marker || body_breaking,
        description: description.to_owned(),
    })
}

/// Construit un titre conventionnel à partir de ses morceaux.
pub fn build(kind: &str, scope: &str, description: &str, breaking: bool) -> String {
    let kind = kind.trim();
    let scope = scope.trim();
    let description = description.trim();
    let scope = if scope.is_empty() {
        String::new()
    } else {
        format!("({scope})")
    };
    format!(
        "{kind}{scope}{}: {description}",
        if breaking { "!" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_titre_et_detecte_le_casse() {
        let parsed =
            parse("feat(api)!: ajoute un champ\n\nBREAKING CHANGE: ancien champ retiré").unwrap();
        assert_eq!(parsed.kind, "feat");
        assert_eq!(parsed.scope.as_deref(), Some("api"));
        assert!(parsed.breaking);
        assert_eq!(parsed.description, "ajoute un champ");
        let plain = parse("fix: bouge").unwrap();
        assert_eq!(plain.scope, None);
        assert!(!plain.breaking);
        let body = parse("docs: texte\n\nBREAKING CHANGE: oui").unwrap();
        assert!(body.breaking);
    }

    #[test]
    fn refuse_ce_qui_n_est_pas_conventionnel() {
        assert!(parse("ajout").is_none());
        assert!(parse("feat: ").is_none());
        assert!(parse("Feat: majuscule").is_none());
        assert!(parse("feat(scope: sans fermer").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn construit_un_titre() {
        assert_eq!(
            build("feat", "ui", "ajoute un onglet", false),
            "feat(ui): ajoute un onglet"
        );
        assert_eq!(build("fix", "", "corrige", true), "fix!: corrige");
    }
}
