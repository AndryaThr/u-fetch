//! Schéma JSON déduit d'exemples (plans 53 et 54).

use serde_json::{Map, Value, json};

/// Schéma qui accepte tous les exemples : types vus, propriétés toujours présentes
/// exigées, format des textes quand tous le suivent.
pub fn infer(samples: &[&Value]) -> Value {
    let mut types: Vec<&'static str> = Vec::new();
    let mut objects = Vec::new();
    let mut items = Vec::new();
    let mut arrays = false;
    let mut texts = Vec::new();
    let mut scalars: Vec<&Value> = Vec::new();
    let mut all_scalars = true;
    for sample in samples {
        scalars.push(sample);
        if matches!(sample, Value::Object(_) | Value::Array(_)) {
            all_scalars = false;
        }
        let kind = match sample {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(n) if n.is_f64() => "number",
            Value::Number(_) => "integer",
            Value::String(text) => {
                texts.push(text.as_str());
                "string"
            }
            Value::Array(values) => {
                arrays = true;
                items.extend(values);
                "array"
            }
            Value::Object(map) => {
                objects.push(map);
                "object"
            }
        };
        if !types.contains(&kind) {
            types.push(kind);
        }
    }
    // Un entier est aussi un nombre.
    if types.contains(&"number") {
        types.retain(|kind| *kind != "integer");
    }
    let mut out = Map::new();
    match types.as_slice() {
        [] => return Value::Object(out),
        [one] => out.insert("type".into(), json!(one)),
        several => out.insert("type".into(), json!(several)),
    };
    if let Some(format) = format_of(&texts) {
        out.insert("format".into(), json!(format));
    }
    // Petites cardinalités : une énumération aide à voir les valeurs possibles.
    if all_scalars && samples.len() >= 3 {
        let mut distinct: Vec<String> = Vec::new();
        for sample in &scalars {
            let text = sample.to_string();
            if !distinct.contains(&text) {
                distinct.push(text);
            }
        }
        if (2..=5).contains(&distinct.len()) && distinct.len() < samples.len() {
            let values: Vec<Value> = distinct
                .iter()
                .map(|text| serde_json::from_str(text).unwrap_or(Value::Null))
                .collect();
            out.insert("enum".into(), Value::Array(values));
        }
    }
    if !objects.is_empty() {
        let mut names: Vec<&String> = Vec::new();
        for name in objects.iter().flat_map(|map| map.keys()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let properties: Map<String, Value> = names
            .iter()
            .map(|name| {
                let values: Vec<&Value> = objects.iter().filter_map(|map| map.get(*name)).collect();
                ((*name).clone(), infer(&values))
            })
            .collect();
        let required: Vec<&String> = names
            .into_iter()
            .filter(|name| objects.iter().all(|map| map.contains_key(*name)))
            .collect();
        if !properties.is_empty() {
            out.insert("properties".into(), Value::Object(properties));
        }
        if !required.is_empty() {
            out.insert("required".into(), json!(required));
        }
    }
    if arrays {
        out.insert("items".into(), infer(&items));
    }
    Value::Object(out)
}

/// Format commun à tous les textes.
fn format_of(texts: &[&str]) -> Option<&'static str> {
    type Test = fn(&str) -> bool;
    const FORMATS: &[(&str, Test)] = &[
        ("uuid", is_uuid),
        ("date-time", is_date_time),
        ("date", is_date),
        ("email", is_email),
        ("uri", is_uri),
    ];
    if texts.is_empty() {
        return None;
    }
    FORMATS
        .iter()
        .find(|(_, test)| texts.iter().all(|text| test(text)))
        .map(|(name, _)| *name)
}

/// `pattern` : `9` pour un chiffre, `h` pour un chiffre hexadécimal, le reste tel quel.
fn follows(text: &str, pattern: &str) -> bool {
    text.len() == pattern.len()
        && text.bytes().zip(pattern.bytes()).all(|(c, p)| match p {
            b'9' => c.is_ascii_digit(),
            b'h' => c.is_ascii_hexdigit(),
            p => c == p,
        })
}

fn is_uuid(text: &str) -> bool {
    follows(text, "hhhhhhhh-hhhh-hhhh-hhhh-hhhhhhhhhhhh")
}

fn is_date(text: &str) -> bool {
    if !follows(text, "9999-99-99") {
        return false;
    }
    let number = |range: std::ops::Range<usize>| text[range].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (number(0..4), number(5..7), number(8..10));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    (1..=last).contains(&day)
}

fn is_date_time(text: &str) -> bool {
    let Some((date, time)) = text.split_once(['T', 't']) else {
        return false;
    };
    let zone = time.find(['Z', 'z', '+', '-']);
    let Some((clock, zone)) = zone.map(|at| time.split_at(at)) else {
        return false;
    };
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, "0"));
    let under =
        |range: std::ops::Range<usize>, max: u8| clock[range].parse::<u8>().is_ok_and(|n| n < max);
    is_date(date)
        && follows(clock, "99:99:99")
        && under(0..2, 24)
        && under(3..5, 60)
        && under(6..8, 60)
        && !fraction.is_empty()
        && fraction.bytes().all(|b| b.is_ascii_digit())
        && (zone.eq_ignore_ascii_case("z") || follows(&zone[1..], "99:99"))
}

fn is_email(text: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && !part.ends_with('.')
            && !part.contains("..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._%+-".contains(&b))
    };
    let host = |part: &str| {
        plain(part)
            && part.contains('.')
            && part.split('.').all(|label| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
    };
    text.split_once('@')
        .is_some_and(|(user, domain)| plain(user) && host(domain))
}

fn is_uri(text: &str) -> bool {
    text.split_once("://").is_some_and(|(scheme, rest)| {
        matches!(scheme, "http" | "https" | "ws" | "wss" | "ftp")
            && !rest.is_empty()
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~:/?@!$&'()*+,;=".contains(&b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schema_covers_every_sample() {
        let samples = [
            json!({ "id": 1, "tags": ["a"], "at": "2024-01-02T03:04:05Z", "note": null }),
            json!({ "id": 2.5, "tags": [], "at": "2024-01-02T03:04:05.5+03:00" }),
            json!({ "id": 3, "tags": [1], "at": "2024-01-02T03:04:05Z", "note": "x" }),
        ];
        let schema = infer(&samples.iter().collect::<Vec<_>>());
        assert_eq!(schema["properties"]["id"], json!({ "type": "number" }));
        assert_eq!(schema["properties"]["at"]["format"], "date-time");
        assert_eq!(
            schema["properties"]["note"]["type"],
            json!(["null", "string"])
        );
        assert_eq!(schema["required"], json!(["id", "tags", "at"]));
        assert_eq!(
            schema["properties"]["tags"]["items"]["type"],
            json!(["string", "integer"])
        );
    }

    #[test]
    fn formats_are_strict() {
        let of = |text: &str| infer(&[&json!(text)]).get("format").cloned();
        assert_eq!(of("ada@example.com"), Some(json!("email")));
        assert_eq!(of("https://x.test/a?b=c"), Some(json!("uri")));
        assert_eq!(of("2024-02-29"), Some(json!("date")));
        for text in [
            "2023-02-29",
            "2024-13-01",
            "a@b",
            "é@b.fr",
            "12:00",
            "",
            "http://a b",
        ] {
            assert_eq!(of(text), None, "{text}");
        }
    }
}
