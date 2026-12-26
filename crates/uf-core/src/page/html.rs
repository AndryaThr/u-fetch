//! Ressources d'une page HTML : les trouver, puis les écrire à leur place.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use lol_html::html_content::{ContentType, Element};
use lol_html::{
    ElementContentHandlers, HtmlRewriter, LocalHandlerTypes, Selector, Settings, element, text,
};
use uf_model::CoreError;
use url::Url;

use super::{Key, ResourceKind, css, resolve, split};

type Find<'a> = &'a mut dyn FnMut(Url, ResourceKind) -> Option<String>;

/// Ressources citées par la page, dans l'ordre.
pub fn references(html: &str, url: &Url) -> Result<Vec<Key>, CoreError> {
    let mut out = Vec::new();
    complete(html, url, &mut |url, kind| {
        out.push((split(url).0, kind));
        None
    })?;
    Ok(out)
}

/// Page dont chaque ressource connue de `find` est écrite sur place.
pub fn complete(html: &str, url: &Url, find: Find<'_>) -> Result<String, CoreError> {
    let base = RefCell::new((url.clone(), false));
    let find = RefCell::new(find);
    let ask = |address: &str, kind| {
        let url = resolve(&base.borrow().0, address)?;
        (find.borrow_mut())(url, kind)
    };
    let styles = |text: &str| {
        let base = base.borrow().0.clone();
        css::rewrite(text, &base, &mut |url, kind| (find.borrow_mut())(url, kind))
    };
    // Une balise `<style>` arrive en morceaux.
    let sheet = Rc::new(RefCell::new(String::new()));
    let mut out = Vec::with_capacity(html.len());
    let mut rewriter = HtmlRewriter::new(
        with_handlers(vec![
            element!("base[href]", |el| {
                // Seule la première compte, comme dans un navigateur.
                let mut base = base.borrow_mut();
                if !base.1
                    && let Some(href) = attribute(el, "href")
                    && let Ok(joined) = base.0.join(href.trim())
                {
                    *base = (joined, true);
                }
                Ok(())
            }),
            element!("link[rel][href]", |el| {
                let rel = attribute(el, "rel")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let is = |word| rel.split_ascii_whitespace().any(|one| one == word);
                if !is("stylesheet") || is("alternate") || el.has_attribute("disabled") {
                    return Ok(());
                }
                let href = attribute(el, "href").unwrap_or_default();
                if let Some(sheet) = ask(&href, ResourceKind::Style) {
                    let media = attribute(el, "media").unwrap_or_default();
                    el.replace(&style_tag(&sheet, &media), ContentType::Html);
                }
                Ok(())
            }),
            element!("img, input[src], embed[src]", |el| { picture(el, &ask) }),
            element!("source[srcset]", |el| {
                if let Some(first) = attribute(el, "srcset").and_then(|set| candidate(&set))
                    && let Some(data) = ask(&first, ResourceKind::Image)
                {
                    el.set_attribute("srcset", &data)?;
                }
                Ok(())
            }),
            element!("video[poster]", |el| replace(el, "poster", &ask)),
            element!("[background]", |el| replace(el, "background", &ask)),
            element!("image[href]", |el| replace(el, "href", &ask)),
            element!("[style]", |el| {
                if let Some(style) = attribute(el, "style")
                    && style.contains('(')
                {
                    el.set_attribute("style", &styles(&style).replace('&', "&amp;"))?;
                }
                Ok(())
            }),
            text!("style", |chunk| {
                let mut sheet = sheet.borrow_mut();
                sheet.push_str(chunk.as_str());
                if chunk.last_in_text_node() {
                    let text = std::mem::take(&mut *sheet);
                    chunk.replace(&closed(&styles(&text)), ContentType::Html);
                } else {
                    chunk.remove();
                }
                Ok(())
            }),
        ]),
        |chunk: &[u8]| out.extend_from_slice(chunk),
    );
    let failed = |_| CoreError::new("page-unreadable");
    rewriter.write(html.as_bytes()).map_err(failed)?;
    rewriter.end().map_err(failed)?;
    String::from_utf8(out).map_err(|_| CoreError::new("page-unreadable"))
}

fn with_handlers<'h>(
    handlers: Vec<(
        Cow<'h, Selector>,
        ElementContentHandlers<'h, LocalHandlerTypes>,
    )>,
) -> Settings<'h, 'h, LocalHandlerTypes> {
    handlers
        .into_iter()
        .fold(Settings::new(), Settings::append_element_content_handler)
}

/// Valeur d'un attribut, entités décodées : lol_html la rend telle qu'écrite.
fn attribute(el: &Element<'_, '_>, name: &str) -> Option<String> {
    let raw = el.get_attribute(name)?;
    if !raw.contains('&') {
        return Some(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| Some((entity(&rest[1..end])?, end + 1)));
        match entity {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    Some(out)
}

/// Entités qui apparaissent dans une adresse ou un style.
fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        "lt" => '<',
        "gt" => '>',
        _ => return None,
    })
}

type Handled = Result<(), Box<dyn std::error::Error + Send + Sync>>;
type Ask<'a> = &'a dyn Fn(&str, ResourceKind) -> Option<String>;

fn replace(el: &mut Element<'_, '_>, name: &str, ask: Ask<'_>) -> Handled {
    if let Some(data) = attribute(el, name).and_then(|address| ask(&address, ResourceKind::Image)) {
        el.set_attribute(name, &data)?;
    }
    Ok(())
}

/// Image : `src`, sinon l'adresse que ses scripts y mettraient (`data-src`), sinon la
/// première de `srcset`.
fn picture(el: &mut Element<'_, '_>, ask: Ask<'_>) -> Handled {
    let src = attribute(el, "src").filter(|src| {
        let src = src.trim();
        !src.is_empty() && !src.starts_with("data:")
    });
    let address = src
        .or_else(|| attribute(el, "data-src"))
        .or_else(|| attribute(el, "srcset").and_then(|set| candidate(&set)))
        .or_else(|| attribute(el, "data-srcset").and_then(|set| candidate(&set)));
    if let Some(data) = address.and_then(|address| ask(&address, ResourceKind::Image)) {
        el.set_attribute("src", &data)?;
        // Prioritaires sur `src`, ou en attente d'un script.
        el.remove_attribute("srcset");
        el.remove_attribute("loading");
    }
    Ok(())
}

/// Première adresse d'un `srcset` (`a.png 1x, b.png 2x`).
fn candidate(set: &str) -> Option<String> {
    let first = set.trim().split_ascii_whitespace().next()?;
    let first = first.trim_end_matches(',');
    (!first.is_empty() && !first.starts_with("data:")).then(|| first.to_owned())
}

fn style_tag(sheet: &str, media: &str) -> String {
    let media = media.replace('&', "&amp;").replace('"', "&quot;");
    format!("<style media=\"{media}\">{}</style>", closed(sheet))
}

/// Le texte d'une feuille ne peut pas fermer sa balise.
fn closed(sheet: &str) -> String {
    sheet.replace("</", "<\\/")
}
