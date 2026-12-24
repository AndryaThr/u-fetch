//! Appels de fonction dans un gabarit (plan 64) : `{{fn:<nom> <argument>…}}`.
//!
//! Les arguments sont séparés par des espaces ; des guillemets simples ou doubles
//! en regroupent, `\` échappe un caractère, et `$nom` vaut la variable `nom`.

use uf_model::CoreError;

const PREFIX: &str = "fn:";

/// Fonctions fournies par l'hôte (plugins `template-fn`).
pub trait TemplateFunctions: Send + Sync + std::fmt::Debug {
    /// `None` : fonction inconnue, le jeton reste tel quel.
    fn evaluate(&self, name: &str, args: &[String]) -> Option<Result<String, CoreError>>;
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Argument {
    Text(String),
    Variable(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Call<'a> {
    pub name: &'a str,
    pub args: Vec<Argument>,
}

/// `None` si le jeton n'est pas un appel.
pub(crate) fn parse(token: &str) -> Option<Result<Call<'_>, CoreError>> {
    let rest = token.strip_prefix(PREFIX)?.trim();
    let (name, args) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let invalid = |message: &str| {
        CoreError::new("vars-function-invalid")
            .arg("call", token)
            .arg("message", message)
    };
    if name.is_empty() {
        return Some(Err(invalid("a function name is expected")));
    }
    Some(
        arguments(args)
            .map(|args| Call { name, args })
            .ok_or_else(|| invalid("a quote is not closed")),
    )
}

/// `None` si un guillemet n'est pas fermé.
fn arguments(text: &str) -> Option<Vec<Argument>> {
    let mut out = Vec::new();
    // Argument en cours, et s'il commence par un `$` nu.
    let mut current: Option<(String, bool)> = None;
    let mut quote = None;
    let mut chars = text.chars();
    let finish = |current: Option<(String, bool)>, out: &mut Vec<Argument>| match current {
        Some((name, true)) => out.push(Argument::Variable(name)),
        Some((text, false)) => out.push(Argument::Text(text)),
        None => {}
    };
    while let Some(c) = chars.next() {
        if quote.is_none() && c.is_whitespace() {
            finish(current.take(), &mut out);
        } else if quote.is_none() && c == '$' && current.is_none() {
            current = Some((String::new(), true));
        } else if quote == Some(c) {
            quote = None;
        } else {
            let (text, _) = current.get_or_insert_default();
            match c {
                '"' | '\'' if quote.is_none() => quote = Some(c),
                '\\' => text.extend(chars.next()),
                _ => text.push(c),
            }
        }
    }
    finish(current, &mut out);
    quote.is_none().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_calls() {
        let text = |text: &str| Argument::Text(text.to_owned());
        let args = |token| parse(token).unwrap().unwrap().args;
        assert!(parse("name").is_none());
        assert_eq!(parse("fn: up ").unwrap().unwrap().name, "up");
        assert_eq!(
            args(r#"fn:f a "b c" 'd "e"' \$x "" $token"#),
            [
                text("a"),
                text("b c"),
                text("d \"e\""),
                text("$x"),
                text(""),
                Argument::Variable("token".into())
            ]
        );
        assert_eq!(args(r#"fn:f "$5""#), [text("$5")]);
        assert!(parse("fn:").unwrap().is_err());
        assert!(parse("fn:f \"x").unwrap().is_err());
    }
}
