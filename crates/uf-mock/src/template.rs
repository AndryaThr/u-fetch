//! Gabarits des corps de mock : données de la requête et faker (plan 14).

use std::collections::HashMap;

use serde_json::Value;
use serde_json_path::JsonPath;
use uf_vars::dynamic::{self, Rng};

/// Ce que le gabarit peut lire de la requête reçue.
pub struct Request<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub query: &'a [(String, String)],
    /// Noms en minuscules.
    pub headers: &'a [(String, String)],
    pub json: Option<&'a Value>,
    /// Corps brut de la requête (XML SOAP, formulaire…).
    pub body: &'a [u8],
    pub params: &'a HashMap<String, String>,
}

impl Request<'_> {
    pub fn query_value(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn header_value(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Rend un gabarit. Un jeton inconnu est laissé tel quel.
    pub fn render(&self, template: &str, rng: &mut Rng) -> String {
        let mut out = String::with_capacity(template.len());
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let Some(end) = after.find("}}") else {
                out.push_str("{{");
                out.push_str(after);
                return out;
            };
            let token = after[..end].trim();
            match self.resolve(token, rng) {
                Some(value) => {
                    if inside_string(&out) {
                        push_json_string(&mut out, &value);
                    } else {
                        out.push_str(&value);
                    }
                }
                None => {
                    out.push_str("{{");
                    out.push_str(&after[..end]);
                    out.push_str("}}");
                }
            }
            rest = &after[end + 2..];
        }
        out.push_str(rest);
        out
    }

    fn resolve(&self, token: &str, rng: &mut Rng) -> Option<String> {
        if let Some(rest) = token.strip_prefix("request.") {
            return Some(self.request_value(rest));
        }
        if let Some(name) = token.strip_prefix("faker.") {
            let variable = faker(name)?;
            return dynamic::generate(variable, rng);
        }
        match token {
            "uuid" | "guid" => dynamic::generate("$guid", rng),
            "now" | "timestamp" => dynamic::generate("$isoTimestamp", rng),
            "nowMs" => Some(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis())
                    .to_string(),
            ),
            _ if token.starts_with('$') => dynamic::generate(token, rng),
            _ => None,
        }
    }

    fn request_value(&self, rest: &str) -> String {
        if let Some(expr) = rest.strip_prefix("body.") {
            let Some(json) = self.json else {
                return String::new();
            };
            let expr = expr.trim();
            let path = if expr.starts_with('$') {
                expr.to_owned()
            } else {
                format!("$.{expr}")
            };
            let Ok(path) = JsonPath::parse(&path) else {
                return String::new();
            };
            return path.query(json).first().map(to_text).unwrap_or_default();
        }
        if let Some(name) = rest.strip_prefix("path.") {
            return self.params.get(name).cloned().unwrap_or_default();
        }
        if let Some(name) = rest.strip_prefix("query.") {
            return self.query_value(name).unwrap_or_default().to_owned();
        }
        if let Some(name) = rest
            .strip_prefix("header.")
            .or_else(|| rest.strip_prefix("headers."))
        {
            return self.header_value(name).unwrap_or_default().to_owned();
        }
        match rest {
            "method" => self.method.to_owned(),
            "path" => self.path.to_owned(),
            _ => String::new(),
        }
    }
}

fn to_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Vrai si le texte déjà écrit finit dans une chaîne JSON (nombre de `"` impair).
fn inside_string(out: &str) -> bool {
    let mut open = false;
    let mut escaped = false;
    for c in out.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' => open = !open,
            _ => {}
        }
    }
    open
}

fn push_json_string(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
}

/// Nom court d'un générateur faker → variable dynamique Postman.
fn faker(name: &str) -> Option<&'static str> {
    Some(match name {
        "name" | "fullName" => "$randomFullName",
        "firstName" => "$randomFirstName",
        "lastName" => "$randomLastName",
        "email" => "$randomEmail",
        "exampleEmail" => "$randomExampleEmail",
        "phone" => "$randomPhoneNumber",
        "city" => "$randomCity",
        "country" => "$randomCountry",
        "countryCode" => "$randomCountryCode",
        "company" => "$randomCompanyName",
        "jobTitle" => "$randomJobTitle",
        "word" => "$randomLoremWord",
        "words" => "$randomLoremWords",
        "sentence" => "$randomLoremSentence",
        "paragraph" => "$randomLoremParagraph",
        "lorem" => "$randomLoremText",
        "slug" => "$randomLoremSlug",
        "url" => "$randomUrl",
        "domain" => "$randomDomainName",
        "ip" => "$randomIP",
        "ipv6" => "$randomIPV6",
        "uuid" => "$guid",
        "boolean" => "$randomBoolean",
        "integer" | "int" => "$randomInt",
        "price" => "$randomPrice",
        "color" => "$randomColor",
        "date" => "$randomDateRecent",
        "dateTime" => "$isoTimestamp",
        "street" => "$randomStreetAddress",
        "file" => "$randomFileName",
        "mime" => "$randomMimeType",
        "currency" => "$randomCurrencyCode",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn renders_request_data_and_faker() {
        let params = HashMap::from([("id".to_owned(), "42".to_owned())]);
        let query = vec![("expand".to_owned(), "yes".to_owned())];
        let headers = vec![("x-tenant".to_owned(), "acme".to_owned())];
        let body = json!({"name": "Ada", "n": 2});
        let request = Request {
            method: "POST",
            path: "/users/42",
            query: &query,
            headers: &headers,
            json: Some(&body),
            body: b"",
            params: &params,
        };
        let mut rng = Rng::new(7);
        assert_eq!(
            request.render("{{request.path.id}} {{request.body.$.name}} {{request.query.expand}} {{request.header.X-Tenant}} {{request.method}}", &mut rng),
            "42 Ada yes acme POST"
        );
        let json = request.render(
            r#"{"name": "{{request.body.$.name}}", "id": {{request.body.$.n}} }"#,
            &mut rng,
        );
        assert_eq!(json, r#"{"name": "Ada", "id": 2 }"#);
        assert_ne!(
            request.render("{{faker.email}}", &mut rng),
            "{{faker.email}}"
        );
        assert_eq!(request.render("{{unknown}}", &mut rng), "{{unknown}}");
    }
}
