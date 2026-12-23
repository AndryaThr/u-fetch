//! Pagination (plan 33) : position de chaque page et arrêt. Rien n'est envoyé
//! ici : l'hôte injecte la position dans la requête.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uf_model::CoreError;
use uf_model::automation::{ExtractFrom, NextFrom, Paginate, PaginateKind, Step};
use url::Url;

use crate::expr::text_of;
use crate::extract::{self, Response};
use crate::validate::fail;

/// Où en est une pagination : ce qu'il faut pour demander une page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    /// Numéro de la page : la valeur du paramètre pour `page`, son rang depuis 1 sinon.
    pub number: u64,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

impl Position {
    pub fn first(paginate: &Paginate) -> Self {
        match paginate.kind {
            PaginateKind::Page => Position {
                number: paginate.start.unwrap_or(1),
                ..Position::default()
            },
            PaginateKind::Offset => Position {
                number: 1,
                offset: Some(paginate.start.unwrap_or(0)),
                ..Position::default()
            },
            _ => Position {
                number: 1,
                ..Position::default()
            },
        }
    }

    /// Sortie `steps.<id>.page.<name>`, hors `body`.
    pub(crate) fn get(&self, name: &str) -> Option<Value> {
        match name {
            "number" => Some(self.number.into()),
            "offset" => self.offset.map(Value::from),
            "cursor" => self.cursor.as_deref().map(Value::from),
            "url" => self.url.as_deref().map(Value::from),
            _ => None,
        }
    }

    /// Page suivante d'après la réponse à celle-ci ; `None` si c'était la dernière.
    /// `items` est le nombre d'éléments de la page, s'il est connu.
    pub(crate) fn next(
        &self,
        step: &Step,
        paginate: &Paginate,
        response: &Response,
        items: Option<usize>,
    ) -> Result<Option<Self>, CoreError> {
        let mut next = Position {
            number: self.number.saturating_add(1),
            ..Position::default()
        };
        match paginate.kind {
            PaginateKind::Page | PaginateKind::Offset => {
                let full = paginate.limit.unwrap_or(1).max(1);
                if items.is_some_and(|items| (items as u64) < full) {
                    return Ok(None);
                }
                if paginate.kind == PaginateKind::Page {
                    next.number = self.number.saturating_add(paginate.step.unwrap_or(1));
                } else {
                    let offset = self.offset.unwrap_or(0);
                    next.offset = Some(offset.saturating_add(paginate.limit.unwrap_or(0)));
                }
            }
            PaginateKind::Cursor => {
                let Some(cursor) = extracted(paginate, response)? else {
                    return Ok(None);
                };
                next.cursor = Some(cursor);
            }
            PaginateKind::Relay => {
                let Some(cursor) = end_cursor(paginate, response)? else {
                    return Ok(None);
                };
                next.cursor = Some(cursor);
            }
            PaginateKind::LinkHeader => {
                let links = response
                    .headers
                    .iter()
                    .filter(|(name, _)| name.eq_ignore_ascii_case("link"));
                let Some(link) = links.filter_map(|(_, value)| next_link(value)).next() else {
                    return Ok(None);
                };
                next.url = Some(follow(step, response, &link)?);
            }
            PaginateKind::NextUrl => {
                let Some(link) = extracted(paginate, response)? else {
                    return Ok(None);
                };
                next.url = Some(follow(step, response, &link)?);
            }
        }
        // Un serveur qui rend toujours le même curseur bouclerait sans fin.
        let stuck = (next.cursor.is_some() && next.cursor == self.cursor)
            || (next.url.is_some() && (next.url == self.url || next.url == clean(&response.url)));
        if stuck {
            return Err(fail("automation-pagination-stuck", &step.id));
        }
        Ok(Some(next))
    }
}

/// `pageInfo.endCursor` d'une connexion, tant que `hasNextPage` est vrai.
fn end_cursor(paginate: &Paginate, response: &Response) -> Result<Option<String>, CoreError> {
    let connection = paginate.connection.as_deref().unwrap_or_default();
    let read = |field: &str| {
        let extractor = NextFrom::Path(format!("{connection}.pageInfo.{field}"));
        extract::extract(&extractor.extractor(), response)
    };
    if read("hasNextPage")? != Some(Value::Bool(true)) {
        return Ok(None);
    }
    Ok(read("endCursor")?
        .filter(|cursor| !cursor.is_null())
        .map(|cursor| text_of(&cursor)))
}

/// Curseur ou lien lu par `nextFrom` ; vide ou absent, il n'y a plus de page.
fn extracted(paginate: &Paginate, response: &Response) -> Result<Option<String>, CoreError> {
    let Some(next) = &paginate.next_from else {
        return Ok(None);
    };
    let value = extract::extract(&next.extractor(), response)?;
    Ok(value
        // `has_more: false` désigne aussi la fin.
        .filter(|value| *value != Value::Bool(false))
        .map(|value| text_of(&value))
        .filter(|text| !text.trim().is_empty()))
}

fn clean(url: &str) -> Option<String> {
    let mut url = Url::parse(url).ok()?;
    url.set_fragment(None);
    Some(url.into())
}

/// URL absolue d'un lien. Un autre serveur recevrait l'authentification de la
/// requête : il est refusé.
fn follow(step: &Step, response: &Response, link: &str) -> Result<String, CoreError> {
    let invalid = || fail("automation-pagination-url", &step.id).arg("url", link);
    let base = Url::parse(&response.url).map_err(|_| invalid())?;
    let mut url = base.join(link.trim()).map_err(|_| invalid())?;
    if url.origin() != base.origin() {
        return Err(fail("automation-pagination-origin", &step.id)
            .arg("url", url.origin().ascii_serialization()));
    }
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_fragment(None);
    Ok(url.into())
}

/// Cible du lien `rel="next"` d'un header `Link` (RFC 8288).
fn next_link(header: &str) -> Option<String> {
    let mut rest = header;
    loop {
        let start = rest.find('<')?;
        let end = start + rest[start..].find('>')?;
        let target = &rest[start + 1..end];
        rest = &rest[end + 1..];
        let mut next = false;
        // Paramètres jusqu'à la virgule qui sépare deux liens, hors guillemets.
        loop {
            rest = rest.trim_start_matches([' ', '\t', ';']);
            if rest.is_empty() || rest.starts_with(',') {
                break;
            }
            let name_end = rest.find(['=', ';', ',']).unwrap_or(rest.len());
            let name = rest[..name_end].trim();
            let relation = name.eq_ignore_ascii_case("rel");
            rest = &rest[name_end..];
            let Some(value) = rest.strip_prefix('=') else {
                continue;
            };
            let value = value.trim_start();
            let text;
            (text, rest) = match value.strip_prefix('"') {
                Some(quoted) => {
                    let mut escaped = false;
                    let end = quoted.find(|c| {
                        let closes = c == '"' && !escaped;
                        escaped = c == '\\' && !escaped;
                        closes
                    })?;
                    (&quoted[..end], &quoted[end + 1..])
                }
                None => value.split_at(value.find([';', ',']).unwrap_or(value.len())),
            };
            next |= relation
                && text
                    .split_ascii_whitespace()
                    .any(|rel| rel.eq_ignore_ascii_case("next"));
        }
        if next {
            return Some(target.to_owned());
        }
    }
}

/// Vrai si `collect` compte tous les éléments d'une page : un filtre en
/// écarterait, et une page pleine paraîtrait courte.
pub(crate) fn counts(collect: Option<&str>) -> bool {
    collect.is_some_and(|path| !path.contains('?'))
}

/// Vérifie les champs d'une pagination, et qu'elle finit par s'arrêter.
pub(crate) fn check(step: &Step, paginate: &Paginate) -> Result<(), CoreError> {
    let id = step.id.as_str();
    let missing = |field: &str| Err(fail("automation-pagination-field", id).arg("field", field));
    let blank = |value: &Option<String>| value.as_deref().is_none_or(|text| text.trim().is_empty());
    let kind = paginate.kind;
    let by_param = matches!(
        kind,
        PaginateKind::Page | PaginateKind::Offset | PaginateKind::Cursor
    );
    if by_param && blank(&paginate.param) {
        return missing("param");
    }
    if kind == PaginateKind::Offset && paginate.limit.unwrap_or(0) == 0 {
        return missing("limit");
    }
    if paginate.limit_param.is_some() && paginate.limit.is_none() {
        return missing("limit");
    }
    if kind == PaginateKind::Page && paginate.step == Some(0) {
        return missing("step");
    }
    if kind == PaginateKind::Relay {
        let Some(connection) = paginate.connection.as_deref().map(str::trim) else {
            return missing("connection");
        };
        if connection.is_empty() {
            return missing("connection");
        }
        extract::check(&NextFrom::Path(connection.to_owned()).extractor())
            .map_err(|error| error.arg("step", id))?;
    }
    if matches!(kind, PaginateKind::Cursor | PaginateKind::NextUrl) {
        match &paginate.next_from {
            None => return missing("nextFrom"),
            Some(NextFrom::Path(path)) if path.trim().is_empty() => return missing("nextFrom"),
            Some(next) => {
                let extractor = next.extractor();
                if extractor.from == ExtractFrom::Script {
                    return missing("nextFrom");
                }
                extract::check(&extractor).map_err(|error| error.arg("step", id))?;
            }
        }
    }
    let short = paginate.limit.is_some_and(|limit| limit > 0) && counts(step.collect.as_deref());
    let bounded = match kind {
        PaginateKind::Page | PaginateKind::Offset => {
            short || paginate.stop_when.is_some() || paginate.max_pages.is_some()
        }
        _ => true,
    };
    if !bounded || paginate.max_pages == Some(0) {
        return Err(fail("automation-pagination-unbounded", id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_next_links() {
        for (header, expected) in [
            (r#"</a?page=2>; rel="next""#, Some("/a?page=2")),
            (
                r#"</a?q=1,2>; title="x, <y>; rel=next"; rel=prev , </b>; rel="last NEXT""#,
                Some("/b"),
            ),
            ("</a>; Rel=next", Some("/a")),
            (r#"</a>; rel="prev", </b>; rel="last""#, None),
            (r#"</a>; anchor="\"rel=next""#, None),
            ("</a>; rel=\"next", None),
            ("rel=next", None),
            ("", None),
        ] {
            assert_eq!(next_link(header).as_deref(), expected, "{header}");
        }
    }
}
