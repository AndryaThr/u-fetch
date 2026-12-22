//! Pont entre les jetons de couleur du plan 10 et les utilitaires Tailwind
//! (plan 77, §7).
//!
//! `packages/ui/src/theme/tokens.generated.css` est dérivé des schémas de
//! `packages/ui/src/theme/schemes` : un jeton ajouté là-bas y apparaît sans
//! intervention, donc sans risque d'être oublié côté Tailwind. Aucune couleur
//! en dur : chaque entrée renvoie à un `--uf-color-*`, pour que le contrôle de
//! contraste WCAG couvre bien ce qui est affiché.
//!
//! Les jetons `syntax.*` sont hors champ : ils sont lus par `theme/codemirror.ts`,
//! pas par des classes utilitaires.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::contrast::{self, Scheme};

/// Chemin du fichier généré, relatif à la racine du dépôt.
pub const GENERATED: &str = "packages/ui/src/theme/tokens.generated.css";

/// Dossier des schémas, relatif à la racine du dépôt.
pub const SCHEMES: &str = "packages/ui/src/theme/schemes";

const HEADER: &str = "/* Généré par `cargo xtask gen` depuis theme/schemes/*.yaml (plan 77, §7).\n * Ne pas modifier à la main : `cargo xtask check` échoue si ce fichier diverge.\n * Un jeton de couleur du plan 10 devient ici l'utilitaire Tailwind de même nom\n * (`text-method-get`, `bg-status-2xx`…). */\n";

/// Nom d'utilitaire Tailwind d'un jeton de schéma : `method.get` → `method-get`.
fn utility(token: &str) -> String {
    token.replace('.', "-")
}

/// Contenu attendu du fichier généré.
///
/// Le jeu de jetons est celui du schéma de référence ; les schémas devant tous
/// définir les mêmes jetons (plan 10), une divergence est une erreur.
pub fn render(schemes: &BTreeMap<String, Scheme>) -> Result<String, String> {
    let reference = schemes
        .get("u-fetch-dark")
        .ok_or("schéma de référence u-fetch-dark introuvable")?;
    let tokens: Vec<&String> = reference
        .keys()
        .filter(|k| !k.starts_with("syntax."))
        .collect();
    for (id, scheme) in schemes {
        for token in &tokens {
            if !scheme.contains_key(*token) {
                return Err(format!("le schéma {id} ne définit pas le jeton {token}"));
            }
        }
    }

    let mut out = String::from(HEADER);
    out.push_str("\n@theme inline {\n");
    for token in tokens {
        let name = utility(token);
        out.push_str(&format!("  --color-{name}: var(--uf-color-{name});\n"));
    }
    out.push_str("}\n");
    Ok(out)
}

/// Écrit le fichier généré ; renvoie vrai s'il a changé.
pub fn write(root: &Path) -> Result<bool, String> {
    let schemes = contrast::load(&root.join(SCHEMES))?;
    let wanted = render(&schemes)?;
    let path = root.join(GENERATED);
    if fs::read_to_string(&path).is_ok_and(|current| current == wanted) {
        return Ok(false);
    }
    fs::write(&path, wanted).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("racine du dépôt")
            .to_path_buf()
    }

    #[test]
    fn maps_every_colour_token_to_a_utility() {
        let schemes = contrast::load(&root().join(SCHEMES)).expect("schémas");
        let css = render(&schemes).expect("rendu");
        assert!(css.contains("--color-method-get: var(--uf-color-method-get);"));
        assert!(css.contains("--color-bg-selected: var(--uf-color-bg-selected);"));
        assert!(css.contains("--color-timing-dns: var(--uf-color-timing-dns);"));
        // Les jetons de coloration syntaxique ne deviennent pas des utilitaires.
        assert!(!css.contains("--color-syntax-"));
        // Aucune couleur en dur : tout renvoie à un jeton du plan 10.
        for line in css
            .lines()
            .filter(|l| l.trim_start().starts_with("--color-"))
        {
            assert!(line.contains("var(--uf-color-"), "{line}");
        }
    }

    /// Fraîcheur du fichier généré ; `UF_UPDATE_GENERATED=1` le réécrit.
    #[test]
    fn generated_token_bridge_is_up_to_date() {
        let root = root();
        if std::env::var_os("UF_UPDATE_GENERATED").is_some() {
            write(&root).expect("écriture");
            return;
        }
        let schemes = contrast::load(&root.join(SCHEMES)).expect("schémas");
        let wanted = render(&schemes).expect("rendu");
        let current = fs::read_to_string(root.join(GENERATED)).unwrap_or_default();
        assert_eq!(
            current, wanted,
            "{GENERATED} n'est plus à jour : lancer `cargo xtask gen`"
        );
    }
}
