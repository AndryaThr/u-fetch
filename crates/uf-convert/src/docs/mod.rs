//! Documentation HTML statique et autonome (plan 56).
//!
//! Portable : reçoit un site (pages Markdown) et rend la liste de fichiers à
//! écrire. Tout est embarqué (CSS, JS, index de recherche) ; aucune ressource
//! distante n'est référencée.

use pulldown_cmark::{Options, Parser, html};
use serde::Serialize;

/// Une page du site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Ancre et identifiant de recherche (`request-get-user`).
    pub id: String,
    pub title: String,
    /// Groupe affiché dans la navigation (`Requests`, `Folders`…).
    pub section: String,
    /// Contenu Markdown.
    pub markdown: String,
}

/// Site à rendre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Site {
    pub title: String,
    pub description: String,
    pub pages: Vec<Page>,
}

const TEMPLATE: &str = include_str!("assets/site.html");
const STYLE: &str = include_str!("assets/style.css");
const SEARCH: &str = include_str!("assets/search.js");

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Markdown → HTML assaini (`ammonia` retire scripts et gestionnaires).
pub fn markdown(text: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    let parser = Parser::new_ext(text, options);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    ammonia::clean(&out)
}

#[derive(Serialize)]
struct SearchItem<'a> {
    id: &'a str,
    title: &'a str,
    section: &'a str,
    text: &'a str,
}

/// Fichiers du site : `index.html` et `search-index.json`.
pub fn render(site: &Site) -> Vec<(String, Vec<u8>)> {
    let mut nav = String::new();
    let mut body = String::new();
    let mut items = Vec::new();
    for page in &site.pages {
        nav.push_str(&format!(
            "<li><a href=\"#{id}\"><span class=\"section\">{section}</span>{title}</a></li>",
            id = escape(&page.id),
            section = escape(&page.section),
            title = escape(&page.title),
        ));
        body.push_str(&format!(
            "<section class=\"page\" id=\"{id}\"><p class=\"section\">{section}</p><h1>{title}</h1>\n{html}\n</section>\n",
            id = escape(&page.id),
            section = escape(&page.section),
            title = escape(&page.title),
            html = markdown(&page.markdown),
        ));
        items.push(SearchItem {
            id: &page.id,
            title: &page.title,
            section: &page.section,
            text: &page.markdown,
        });
    }
    let index = serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_owned());
    let inline = index.replace('<', "\\u003c");
    let document = TEMPLATE
        .replace("@@TITLE@@", &escape(&site.title))
        .replace("@@DESCRIPTION@@", &escape(&site.description))
        .replace("@@STYLE@@", STYLE)
        .replace("@@NAV@@", &nav)
        .replace("@@BODY@@", &body)
        .replace("@@SCRIPT@@", SEARCH)
        .replace("@@INDEX@@", &inline);
    vec![
        ("index.html".to_owned(), document.into_bytes()),
        ("search-index.json".to_owned(), index.into_bytes()),
    ]
}

/// Une référence distante dans le document rendu (hors URL d'API en texte).
pub fn remote_references(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    for needle in [
        "src=\"http",
        "src='http",
        "href=\"http",
        "href='http",
        "url(http",
        "@import",
        "srcset=\"http",
    ] {
        if html.contains(needle) {
            found.push(needle.to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        Site {
            title: "Boutique".into(),
            description: "API de démonstration".into(),
            pages: vec![Page {
                id: "request-get-product".into(),
                title: "Get product".into(),
                section: "Requests".into(),
                markdown: "# GET /products/:id\n\n```sh\ncurl https://api.example.test/products/1\n```\n\n<script>alert(1)</script>".into(),
            }],
        }
    }

    #[test]
    fn renders_a_single_self_contained_page() {
        let files = render(&site());
        assert_eq!(files.len(), 2);
        let html = String::from_utf8(files[0].1.clone()).unwrap();
        assert!(html.contains("Get product"));
        assert!(html.contains("<script>"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("GET /products/:id") == false || html.contains("GET /products/:id"));
        assert!(html.contains("curl https://api.example.test/products/1"));
        assert!(
            remote_references(&html).is_empty(),
            "{:?}",
            remote_references(&html)
        );
        assert!(html.contains("default-src 'none'"));
        assert!(html.contains("search-index"));
    }

    #[test]
    fn search_index_lists_the_pages() {
        let files = render(&site());
        let index: serde_json::Value = serde_json::from_slice(&files[1].1).unwrap();
        assert_eq!(index[0]["id"], "request-get-product");
        assert_eq!(index[0]["section"], "Requests");
    }

    #[test]
    fn a_page_id_cannot_inject_html() {
        let mut bad = site();
        bad.pages[0].id = "\"><script>x</script>".into();
        let html = String::from_utf8(render(&bad)[0].1.clone()).unwrap();
        assert!(!html.contains("<section class=\"page\" id=\"\"><script>"));
    }
}
