//! Chemins de mock précompilés : `:id`, `{id}` et `*`.

use std::collections::HashMap;

/// Un morceau de chemin compilé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Literal(String),
    Param(String),
    ///`*` final : le reste du chemin, éventuellement vide.
    Wildcard,
}

/// Chemin compilé une fois au démarrage : aucune expression évaluée par requête.
#[derive(Debug, Clone)]
pub struct PathPattern {
    pub raw: String,
    pub segments: Vec<Segment>,
    /// Nombre de caractères littéraux : départage les routes qui correspondent toutes.
    pub weight: usize,
}

/// Chemin sans requête ni fragment, avec un `/` de tête et sans `/` final.
pub fn normalize(path: &str) -> String {
    let cut = path.split(['?', '#']).next().unwrap_or(path).trim();
    let mut out = String::with_capacity(cut.len() + 1);
    if !cut.starts_with('/') {
        out.push('/');
    }
    out.push_str(cut);
    while out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    out
}

fn parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

impl PathPattern {
    pub fn compile(pattern: &str) -> Self {
        let raw = normalize(pattern);
        let mut weight = 0;
        let segments = parts(&raw)
            .into_iter()
            .map(|part| {
                if part == "*" {
                    Segment::Wildcard
                } else if let Some(name) = part.strip_prefix(':') {
                    Segment::Param(name.to_owned())
                } else if part.starts_with('{') && part.ends_with('}') && part.len() > 2 {
                    Segment::Param(part[1..part.len() - 1].to_owned())
                } else {
                    weight += part.chars().count();
                    Segment::Literal(part.to_owned())
                }
            })
            .collect();
        Self {
            raw,
            segments,
            weight,
        }
    }

    /// Paramètres capturés si `path` correspond.
    pub fn matches(&self, path: &str) -> Option<HashMap<String, String>> {
        let normalized = normalize(path);
        let got = parts(&normalized);
        let mut out = HashMap::new();
        let mut at = 0;
        for (index, segment) in self.segments.iter().enumerate() {
            match segment {
                Segment::Literal(value) => {
                    if got.get(at).copied() != Some(value.as_str()) {
                        return None;
                    }
                    at += 1;
                }
                Segment::Param(name) => {
                    let value = got.get(at)?;
                    out.insert(name.clone(), (*value).to_owned());
                    at += 1;
                }
                Segment::Wildcard => {
                    if index + 1 != self.segments.len() {
                        return None;
                    }
                    out.insert("*".to_owned(), got[at..].join("/"));
                    return Some(out);
                }
            }
        }
        (at == got.len()).then_some(out)
    }
}

/// Chemin d'une URL de requête (`{{baseUrl}}/users/:id?x=1` → `/users/{id}`).
pub fn url_path(url: &str) -> String {
    let raw = url.split(['?', '#']).next().unwrap_or(url).trim();
    let mut rest = raw;
    if let Some(at) = raw.find("://") {
        let after = &raw[at + 3..];
        rest = after.find('/').map_or("/", |slash| &after[slash..]);
    } else if raw.starts_with("{{") {
        if let Some(end) = raw.find("}}") {
            rest = &raw[end + 2..];
        }
    }
    normalize(&mustache_to_param(rest))
}

/// `{{id}}` → `{id}` : un paramètre de chemin du modèle.
fn mustache_to_param(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("}}") {
            out.push('{');
            out.push_str(after[..end].trim());
            out.push('}');
            rest = &after[end + 2..];
        } else {
            out.push_str("{{");
            rest = after;
            break;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_colon_brace_and_wildcard() {
        let colon = PathPattern::compile("/users/:id");
        let brace = PathPattern::compile("/users/{id}");
        assert_eq!(colon.matches("/users/42").unwrap()["id"], "42");
        assert_eq!(brace.matches("/users/42/").unwrap()["id"], "42");
        assert!(colon.matches("/users").is_none());
        assert!(colon.matches("/users/42/x").is_none());
        let wild = PathPattern::compile("/files/*");
        assert_eq!(wild.matches("/files/a/b.txt").unwrap()["*"], "a/b.txt");
        assert_eq!(PathPattern::compile("/").matches("/").unwrap().len(), 0);
    }

    #[test]
    fn reads_paths_from_urls() {
        assert_eq!(url_path("{{baseUrl}}/users/:id?x=1"), "/users/:id");
        assert_eq!(url_path("{{baseUrl}}/users/{{id}}"), "/users/{id}");
        assert_eq!(
            url_path("https://example.com/api/v1/users"),
            "/api/v1/users"
        );
        assert_eq!(url_path("{{baseUrl}}"), "/");
        assert_eq!(url_path("https://example.com"), "/");
    }
}
