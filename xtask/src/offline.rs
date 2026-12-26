//! Garantie hors ligne de l'UI (plan 07) : le build ne référence aucune URL
//! `http(s)://` (police, icône, script, CDN). La CSP l'impose aussi à l'exécution.

use std::fs;
use std::path::Path;

/// Identifiants qui ressemblent à des URL mais ne sont jamais chargés : espaces de
/// noms XML (SVG, MathML, XLink) ; liens dans les descriptions des scalaires et
/// directives intégrés de graphql-js et dans des messages d'erreur ; exemple de
/// l'aide du proxy ; adresse de retour OAuth 2, sur cet ordinateur ; licence de Tailwind ; modèle `pm.sendRequest` de l'éditeur
/// (texte affiché, jamais suivi ; la CSP bloquerait de toute façon).
const ALLOWED: &[&str] = &[
    "http://www.w3.org/",
    "https://en.wikipedia.org/wiki/IEEE_floating_point",
    "https://commonmark.org/",
    "https://yarnpkg.com/en/docs/selective-version-resolutions",
    "https://react.dev/errors/",
    "http://proxy.example.test:8080",
    "http://127.0.0.1",
    "https://tailwindcss.com */",
    "https://\", (err, res) =>",
    // Rendu Markdown (plan 50) : lien d'un message d'erreur, et préfixe seul des
    // liens écrits `www.…` dans une réponse.
    "https://github.com/syntax-tree/hast-util-to-jsx-runtime",
    // Texte d'une erreur du runtime Handlebars embarqué pour le visualiseur (plan 59).
    "https://handlebarsjs.com/api-reference/runtime-options.html#options-to-control-prototype-access",
    "http://`",
    // Adresse composée d'une variable : ce que l'utilisateur a écrit, complété.
    "http://${",
    "https://${",
    // Le site : ouvert par un clic, dans le navigateur (`packages/ui/src/site.ts`).
    "https://u-fetch.herilanto.com",
    // Lecteur PDF (plan 82) : espaces de noms XML et mention de licence de core-js.
    "http://www.xfa.org/schema/",
    "http://ns.adobe.com/",
    "https://github.com/zloirock/core-js",
    // Éditeur riche (plan 79) : texte d'une erreur.
    "https://prosemirror.net/docs/",
];

/// Adresses d'exemple, comparées en entier : trop courtes pour servir de préfixe.
const EXAMPLES: &[&str] = &[
    "https://",
    "https://api.test/users",
    // core-js essaie `URL` avec elles, sans rien demander au réseau.
    "http://example.com",
    "https://a",
    "https://a@b",
    "https://a#б",
    "https://a/c%20d?a=1&c=3",
    "https://foo.bar",
    "https://x",
    "https://тест",
];

/// URL externes trouvées dans les fichiers de `dist`, sous la forme `fichier : url`.
pub fn external_urls(dist: &Path) -> Vec<String> {
    let mut found = Vec::new();
    scan(dist, dist, &mut found);
    found
}

fn scan(root: &Path, dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan(root, &path, found);
            continue;
        }
        // Cœur WASM : schémas, documentation et adresses de fournisseurs, en texte dans du
        // code Rust. La page ne peut rien en charger ; `apps/web/e2e` compte les hôtes joints.
        if path.extension().is_some_and(|ext| ext == "wasm") {
            continue;
        }
        // Fichiers binaires (polices, images) : lus en texte avec perte, les URL restent visibles.
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let name = path.strip_prefix(root).unwrap_or(&path).display();
        for url in urls(&text) {
            found.push(format!("{name} : {url}"));
        }
    }
}

fn urls(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for scheme in ["http://", "https://"] {
        for (i, _) in text.match_indices(scheme) {
            let rest = &text[i..];
            if ALLOWED.iter().any(|a| rest.starts_with(a)) {
                continue;
            }
            let end = rest
                .find(|c: char| c.is_whitespace() || "\"'`)<>".contains(c))
                .unwrap_or(rest.len())
                .min(120);
            let url = &rest[..rest.floor_char_boundary(end)];
            if !EXAMPLES.contains(&url) {
                out.push(url.to_owned());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_external_urls_but_not_xml_namespaces() {
        let text = r#"a="http://www.w3.org/2000/svg";b=`https://cdn.example.com/x.js`;"#;
        assert_eq!(urls(text), ["https://cdn.example.com/x.js"]);
        // Un exemple admis n'ouvre pas la porte à ce qui commence comme lui.
        let text = r#"a="https://a";b="https://a.example/x.js""#;
        assert_eq!(urls(text), ["https://a.example/x.js"]);
    }
}
