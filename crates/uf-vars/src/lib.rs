//! Portées de variables, résolution et templating `{{ }}` (plan 14).
//!
//! Crate **portable**, sans E/S : les portées sont construites par l'appelant
//! (paramètres, fichiers de collection, base globale, trousseau…).

pub mod dynamic;
mod functions;
pub mod resolver;

pub use functions::TemplateFunctions;
pub use resolver::{
    CI_PREFIX, MAX_DEPTH, Rendered, Resolved, Resolver, Scope, ScopeKind, Span, Value, VarRef,
    ci_scope, cli_scope, token_names,
};

/// Remplace chaque valeur secrète par `••••`, les plus longues d'abord, y compris
/// ses formes encodées dans une URL, un formulaire ou une chaîne JSON.
pub fn mask(text: &str, secrets: &[String]) -> String {
    let mut forms: Vec<String> = Vec::new();
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        forms.push(secret.clone());
        forms.push(percent_encode(secret, "%20"));
        forms.push(percent_encode(secret, "+"));
        forms.push(
            secret
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n"),
        );
    }
    forms.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    forms.dedup();
    let mut out = text.to_owned();
    for form in forms {
        out = out.replace(&form, "••••");
    }
    out
}

fn percent_encode(text: &str, space: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str(space),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn masks_encoded_forms() {
        let secrets = ["a+b/c d".to_owned(), "q\"x".to_owned()];
        for text in [
            "a+b/c d",
            "?t=a%2Bb%2Fc+d",
            "/a%2Bb%2Fc%20d",
            r#"{"v":"q\"x"}"#,
        ] {
            let hidden = mask(text, &secrets);
            assert!(hidden.contains("••••"), "{text} → {hidden}");
            assert!(
                !hidden.contains("%2F") && !hidden.contains("q\\"),
                "{hidden}"
            );
        }
    }
}
