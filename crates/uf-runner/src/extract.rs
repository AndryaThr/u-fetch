//! Extraction d'une valeur de réponse (plan 31) : JSONPath, XPath, header,
//! cookie, statut et expression régulière. Les scripts sont évalués par l'hôte.

use serde_json::Value;
use sxd_xpath::{Context, Factory};
use uf_model::CoreError;
use uf_model::automation::{ExtractFrom, Extractor};

use crate::expr;

/// Réponse d'une étape, telle que la voient extracteurs et étapes suivantes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    /// Cookies posés par la réponse.
    pub cookies: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub duration_ms: f64,
    /// URL qui a répondu, redirections suivies.
    pub url: String,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn incomplete(field: &str) -> CoreError {
    CoreError::new("automation-extractor-incomplete").arg("field", field)
}

/// Vérifie qu'un extracteur a les champs de son type et que ses motifs se lisent.
pub fn check(extractor: &Extractor) -> Result<(), CoreError> {
    let needs = |value: &Option<String>, field: &str| match value {
        Some(text) if !text.trim().is_empty() => Ok(text.clone()),
        _ => Err(incomplete(field)),
    };
    match extractor.from {
        ExtractFrom::Header | ExtractFrom::Cookie => needs(&extractor.name, "name").map(drop),
        ExtractFrom::Script => needs(&extractor.code, "code").map(drop),
        ExtractFrom::Regex => pattern(&needs(&extractor.pattern, "pattern")?).map(drop),
        ExtractFrom::Body => {
            if let Some(path) = &extractor.path {
                expr::jsonpath(path, &Value::Null)?;
            }
            if let Some(xpath) = &extractor.xpath {
                compile_xpath(xpath)?;
            }
            Ok(())
        }
        ExtractFrom::Status => Ok(()),
    }
}

fn pattern(text: &str) -> Result<regex::Regex, CoreError> {
    regex::Regex::new(text)
        .map_err(|_| CoreError::new("automation-regex-invalid").arg("pattern", text))
}

fn compile_xpath(text: &str) -> Result<sxd_xpath::XPath, CoreError> {
    Factory::new()
        .build(text)
        .ok()
        .flatten()
        .ok_or_else(|| CoreError::new("automation-xpath-invalid").arg("path", text))
}

/// Valeur tirée de `response` ; `None` si elle est absente (ou `null`).
/// `ExtractFrom::Script` n'est pas traité ici : il lui faut un moteur de scripts.
pub fn extract(extractor: &Extractor, response: &Response) -> Result<Option<Value>, CoreError> {
    let value = match extractor.from {
        ExtractFrom::Status => Some(Value::from(response.status)),
        ExtractFrom::Header => extractor
            .name
            .as_deref()
            .and_then(|name| response.header(name))
            .map(Value::from),
        ExtractFrom::Cookie => response
            .cookies
            .iter()
            .rev()
            .find(|(name, _)| Some(name) == extractor.name.as_ref())
            .map(|(_, value)| Value::from(value.as_str())),
        ExtractFrom::Regex => {
            let regex = pattern(extractor.pattern.as_deref().unwrap_or_default())?;
            let group = extractor
                .group
                .map_or(usize::from(regex.captures_len() > 1), |group| {
                    group as usize
                });
            regex
                .captures(&response.text())
                .and_then(|found| found.get(group).map(|found| Value::from(found.as_str())))
        }
        ExtractFrom::Body => match (&extractor.path, &extractor.xpath) {
            (Some(path), _) => {
                let body: Value = serde_json::from_slice(&response.body).map_err(|error| {
                    CoreError::new("response-not-json").arg("message", error.to_string())
                })?;
                expr::jsonpath(path, &body)?
            }
            (None, Some(path)) => xpath(path, &response.text())?,
            (None, None) => Some(Value::from(response.text())),
        },
        ExtractFrom::Script => None,
    };
    Ok(value.filter(|value| !value.is_null()))
}

/// Résultat d'un XPath 1.0 : texte, nombre ou booléen ; plusieurs nœuds donnent
/// une liste. Les préfixes déclarés dans le document sont utilisables tels quels.
fn xpath(path: &str, text: &str) -> Result<Option<Value>, CoreError> {
    let compiled = compile_xpath(path)?;
    let package = sxd_document::parser::parse(text.trim_start_matches('\u{feff}').trim())
        .map_err(|_| CoreError::new("automation-response-not-xml"))?;
    let document = package.as_document();
    let mut context = Context::new();
    let mut pending = document.root().children();
    let mut elements = Vec::new();
    while let Some(child) = pending.pop() {
        if let sxd_document::dom::ChildOfRoot::Element(element) = child {
            elements.push(element);
        }
    }
    while let Some(element) = elements.pop() {
        for namespace in element.namespaces_in_scope() {
            context.set_namespace(namespace.prefix(), namespace.uri());
        }
        elements.extend(element.children().into_iter().filter_map(|c| c.element()));
    }
    let value = compiled
        .evaluate(&context, document.root())
        .map_err(|_| CoreError::new("automation-xpath-invalid").arg("path", path))?;
    Ok(match value {
        sxd_xpath::Value::Boolean(value) => Some(Value::Bool(value)),
        sxd_xpath::Value::Number(value) => serde_json::Number::from_f64(value).map(Value::Number),
        sxd_xpath::Value::String(value) => (!value.is_empty()).then_some(Value::String(value)),
        sxd_xpath::Value::Nodeset(nodes) => {
            let mut texts: Vec<Value> = nodes
                .document_order()
                .iter()
                .map(|node| Value::String(node.string_value()))
                .collect();
            match texts.len() {
                0 => None,
                1 => texts.pop(),
                _ => Some(Value::Array(texts)),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn extractor(from: ExtractFrom) -> Extractor {
        Extractor {
            from,
            path: None,
            xpath: None,
            name: None,
            pattern: None,
            group: None,
            code: None,
            default: None,
            secret: false,
            save_to: None,
            extra: Default::default(),
        }
    }

    fn response(body: &str) -> Response {
        Response {
            status: 201,
            headers: vec![("X-Total".into(), "12".into())],
            cookies: vec![("sid".into(), "old".into()), ("sid".into(), "s1".into())],
            body: body.as_bytes().to_vec(),
            duration_ms: 1.0,
            url: String::new(),
        }
    }

    #[test]
    fn reads_every_source() {
        let json = response(r#"{"id":7,"tags":["a","b"],"none":null}"#);
        let body = |path: &str| Extractor {
            path: Some(path.into()),
            ..extractor(ExtractFrom::Body)
        };
        let get = |e: &Extractor| extract(e, &json).unwrap();
        assert_eq!(get(&body("$.id")), Some(json!(7)));
        assert_eq!(get(&body("$.tags[*]")), Some(json!(["a", "b"])));
        assert_eq!(get(&body("$.none")), None);
        assert_eq!(get(&body("$.nope")), None);
        assert_eq!(get(&extractor(ExtractFrom::Status)), Some(json!(201)));
        let named = |from, name: &str| Extractor {
            name: Some(name.into()),
            ..extractor(from)
        };
        assert_eq!(
            get(&named(ExtractFrom::Header, "x-total")),
            Some(json!("12"))
        );
        assert_eq!(get(&named(ExtractFrom::Cookie, "sid")), Some(json!("s1")));
        assert_eq!(get(&named(ExtractFrom::Cookie, "SID")), None);
        let regex = |pattern: &str, group| Extractor {
            pattern: Some(pattern.into()),
            group,
            ..extractor(ExtractFrom::Regex)
        };
        assert_eq!(get(&regex(r#""id":(\d)"#, None)), Some(json!("7")));
        assert_eq!(
            get(&regex(r#""id":(\d)"#, Some(0))),
            Some(json!("\"id\":7"))
        );
        assert_eq!(get(&regex(r"\d", None)), Some(json!("7")));
        assert_eq!(get(&regex("zzz", None)), None);
        assert_eq!(
            extract(&body("$.id"), &response("<x/>")).unwrap_err().code,
            "response-not-json"
        );
    }

    #[test]
    fn reads_xml_with_the_prefixes_of_the_document() {
        let xml = response(
            r#"<?xml version="1.0"?><s:Envelope xmlns:s="urn:soap"><s:Body><r xmlns:p="urn:p"><p:id>42</p:id><n>a</n><n>b</n></r></s:Body></s:Envelope>"#,
        );
        let get = |path: &str| {
            let e = Extractor {
                xpath: Some(path.into()),
                ..extractor(ExtractFrom::Body)
            };
            extract(&e, &xml).unwrap()
        };
        assert_eq!(get("/s:Envelope/s:Body/r/p:id"), Some(json!("42")));
        assert_eq!(get("//n"), Some(json!(["a", "b"])));
        assert_eq!(get("count(//n)"), Some(json!(2.0)));
        assert_eq!(get("//missing"), None);
    }

    #[test]
    fn checks_required_fields_and_patterns() {
        let code = |e: Extractor| check(&e).unwrap_err().code;
        assert_eq!(
            code(extractor(ExtractFrom::Header)),
            "automation-extractor-incomplete"
        );
        let mut regex = extractor(ExtractFrom::Regex);
        regex.pattern = Some("(".into());
        assert_eq!(code(regex), "automation-regex-invalid");
        let mut body = extractor(ExtractFrom::Body);
        body.path = Some("$[".into());
        assert_eq!(code(body.clone()), "response-jsonpath-invalid");
        body.path = None;
        body.xpath = Some("//[".into());
        assert_eq!(code(body), "automation-xpath-invalid");
        assert!(check(&extractor(ExtractFrom::Body)).is_ok());
    }
}
