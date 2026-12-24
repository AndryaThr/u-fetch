//! Sorties vues par l'agent : masquées par un seul filtre, courtes et décrites.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::sync::Mutex;

use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use uf_core::CoreError;
use uf_core::exec::http::Header;
use uf_core::secrets::mask;

/// Réponses entières gardées pour être relues par plages.
const KEPT_BODIES: usize = 8;
/// Plage lue par défaut dans un body, et au plus (octets).
const RANGE: usize = 64 << 10;
const MAX_RANGE: usize = 256 << 10;

/// En-têtes dont la valeur est un secret, même sans variable secrète.
const SENSITIVE: [&str; 5] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
];
const HIDDEN: &str = "••••";

/// Masque les secrets de tous les textes d'une valeur, clés comprises.
pub(crate) fn mask_value(value: Value, secrets: &[String]) -> Value {
    match value {
        Value::String(text) => Value::String(mask(&text, secrets)),
        Value::Array(items) => items
            .into_iter()
            .map(|item| mask_value(item, secrets))
            .collect(),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, item)| (mask(&key, secrets), mask_value(item, secrets)))
                .collect(),
        ),
        other => other,
    }
}

/// En-têtes d'une requête ou d'une réponse, sans leurs jetons.
pub(crate) fn headers(list: &[Header]) -> Vec<(String, String)> {
    list.iter()
        .map(|header| {
            let hidden = SENSITIVE.contains(&header.name.to_ascii_lowercase().as_str());
            let value = if hidden { HIDDEN } else { &header.value };
            (header.name.clone(), value.to_owned())
        })
        .collect()
}

/// Même règle sur les en-têtes d'une requête enregistrée (JSON).
pub(crate) fn hide_headers(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(hide_headers),
        Value::Object(map) => {
            let sensitive = map
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| SENSITIVE.contains(&name.to_ascii_lowercase().as_str()));
            if sensitive && map.get("value").is_some_and(|value| !template(value)) {
                map.insert("value".into(), HIDDEN.into());
            }
            map.values_mut().for_each(hide_headers);
        }
        _ => {}
    }
}

/// `Bearer {{token}}` et `«secret:token»` disent d'où vient le secret sans le montrer.
fn template(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| text.contains("{{") || text.contains("«secret:"))
}

/// Coupe `text` à `max` octets au plus, sur une limite de caractère.
pub(crate) fn cut(text: &str, max: usize) -> &str {
    let mut end = max.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Raccourcit les textes, puis les listes, jusqu'à ce que `value` tienne dans
/// `limit` octets de JSON.
pub(crate) fn fit(mut value: Value, limit: usize) -> Value {
    fn shorten(value: &mut Value, chars: usize, items: usize) {
        match value {
            Value::String(text) if text.len() > chars => {
                let kept = cut(text, chars).to_owned();
                let lost = text.len() - kept.len();
                *text = format!("{kept}… (+{lost})");
            }
            Value::Array(list) => {
                list.truncate(items);
                list.iter_mut().for_each(|item| shorten(item, chars, items));
            }
            Value::Object(map) => {
                let extra: Vec<String> = map.keys().skip(items * 4).cloned().collect();
                extra.iter().for_each(|key| drop(map.remove(key)));
                map.values_mut()
                    .for_each(|item| shorten(item, chars, items));
            }
            _ => {}
        }
    }
    let (mut chars, mut items) = (limit / 2, 256);
    while value.to_string().len() > limit && items > 0 {
        shorten(&mut value, chars, items);
        chars = (chars / 2).max(16);
        items = if chars > 256 { items } else { items / 2 };
    }
    value
}

/// Structure d'un JSON : clés et types, sans ses valeurs. Lue en flux, un gros
/// body n'est jamais gardé en mémoire.
#[derive(Debug, Default)]
struct Shape {
    scalars: BTreeSet<&'static str>,
    fields: BTreeMap<String, Shape>,
    items: Option<Box<Shape>>,
}

/// Éléments d'un tableau regardés pour en déduire la forme, profondeur et clés.
const SAMPLE: usize = 20;
const DEPTH: usize = 8;
const FIELDS: usize = 60;
/// Taille de la structure rendue (octets).
const SHAPE: usize = 4 << 10;

struct Reader<'a> {
    shape: &'a mut Shape,
    depth: usize,
}

impl<'de> serde::de::DeserializeSeed<'de> for Reader<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        if self.depth == 0 {
            return input.deserialize_ignored_any(IgnoredAny).map(drop);
        }
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Reader<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON")
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        self.shape.scalars.insert("null");
        Ok(())
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        self.shape.scalars.insert("boolean");
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        self.shape.scalars.insert("integer");
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        self.shape.scalars.insert("integer");
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        self.shape.scalars.insert("number");
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        self.shape.scalars.insert("string");
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let items = self.shape.items.get_or_insert_default();
        let mut read = 0;
        loop {
            let more = if read < SAMPLE {
                let depth = self.depth - 1;
                seq.next_element_seed(Reader {
                    shape: items,
                    depth,
                })?
                .is_some()
            } else {
                seq.next_element::<IgnoredAny>()?.is_some()
            };
            if !more {
                return Ok(());
            }
            read += 1;
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            let room = self.shape.fields.len() < FIELDS || self.shape.fields.contains_key(&key);
            if room {
                let depth = self.depth - 1;
                let shape = self.shape.fields.entry(key).or_default();
                map.next_value_seed(Reader { shape, depth })?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

impl Shape {
    fn json(&self, depth: usize) -> Value {
        if depth == 0 {
            return "…".into();
        }
        let mut forms: Vec<Value> = Vec::new();
        if !self.scalars.is_empty() {
            forms.push(
                self.scalars
                    .iter()
                    .copied()
                    .collect::<Vec<_>>()
                    .join("|")
                    .into(),
            );
        }
        if !self.fields.is_empty() {
            let fields = self
                .fields
                .iter()
                .map(|(key, shape)| (key.clone(), shape.json(depth - 1)));
            forms.push(Value::Object(fields.collect()));
        }
        if let Some(items) = &self.items {
            forms.push(Value::Array(vec![items.json(depth - 1)]));
        }
        match forms.len() {
            0 => "any".into(),
            1 => forms.remove(0),
            _ => Value::Object(
                [("anyOf".to_owned(), Value::Array(forms))]
                    .into_iter()
                    .collect(),
            ),
        }
    }
}

/// Clés et types d'un body JSON ; `None` si ce n'en est pas un.
pub(crate) fn shape(body: &[u8]) -> Option<Value> {
    let mut shape = Shape::default();
    let mut input = serde_json::Deserializer::from_slice(body);
    let reader = Reader {
        shape: &mut shape,
        depth: DEPTH,
    };
    serde::de::DeserializeSeed::deserialize(reader, &mut input).ok()?;
    input.end().ok()?;
    let mut depths = (1..=DEPTH).rev().map(|depth| shape.json(depth));
    depths.find(|value| value.to_string().len() <= SHAPE)
}

/// Body sans secret. Un body binaire garde sa taille : chaque secret y est écrasé.
pub(crate) fn mask_bytes(body: &[u8], secrets: &[String]) -> Vec<u8> {
    if let Ok(text) = std::str::from_utf8(body) {
        return mask(text, secrets).into_bytes();
    }
    let mut out = body.to_vec();
    for secret in secrets
        .iter()
        .map(String::as_bytes)
        .filter(|s| !s.is_empty())
    {
        let mut at = 0;
        while let Some(found) = out[at..]
            .windows(secret.len())
            .position(|part| part == secret)
        {
            out[at + found..at + found + secret.len()].fill(b'*');
            at += found + secret.len();
        }
    }
    out
}

/// Plage d'un body.
#[derive(Debug)]
pub(crate) struct Range {
    pub bytes: Vec<u8>,
    pub offset: usize,
    pub total: usize,
}

impl Range {
    pub fn next(&self) -> Option<usize> {
        let end = self.offset + self.bytes.len();
        (end < self.total).then_some(end)
    }
}

/// Bodies entiers des derniers envois, masqués, dans des fichiers temporaires :
/// l'historique n'en garde que le début.
#[derive(Debug, Default)]
pub(crate) struct Bodies {
    files: Mutex<VecDeque<(String, std::fs::File)>>,
}

impl Bodies {
    /// Garde un body déjà masqué.
    pub fn keep(&self, id: String, body: &[u8]) -> Result<(), CoreError> {
        let io = |error: std::io::Error| {
            CoreError::new("io")
                .arg("path", "body")
                .arg("message", error.to_string())
        };
        let mut file = tempfile::tempfile().map_err(io)?;
        file.write_all(body).map_err(io)?;
        let mut files = crate::lock(&self.files);
        files.push_back((id, file));
        if files.len() > KEPT_BODIES {
            files.pop_front();
        }
        Ok(())
    }

    /// Body `id` entier.
    pub fn all(&self, id: &str) -> Option<Vec<u8>> {
        let mut files = crate::lock(&self.files);
        let (_, file) = files.iter_mut().find(|(known, _)| known == id)?;
        let mut body = Vec::new();
        file.seek(SeekFrom::Start(0)).ok()?;
        file.read_to_end(&mut body).ok()?;
        Some(body)
    }

    /// Plage du body `id`, ou `None` s'il n'est plus gardé.
    pub fn read(&self, id: &str, offset: usize, length: Option<usize>) -> Option<Range> {
        let mut files = crate::lock(&self.files);
        let (_, file) = files.iter_mut().find(|(known, _)| known == id)?;
        let total = usize::try_from(file.metadata().ok()?.len()).ok()?;
        let offset = offset.min(total);
        let mut bytes = vec![
            0;
            length
                .unwrap_or(RANGE)
                .clamp(4, MAX_RANGE)
                .min(total - offset)
        ];
        file.seek(SeekFrom::Start(offset as u64)).ok()?;
        file.read_exact(&mut bytes).ok()?;
        Some(range(bytes, offset, total))
    }
}

/// Plage de `body`, déjà masqué.
pub(crate) fn slice(body: &[u8], offset: usize, length: Option<usize>) -> Range {
    let offset = offset.min(body.len());
    let end = (offset + length.unwrap_or(RANGE).clamp(4, MAX_RANGE)).min(body.len());
    range(body[offset..end].to_vec(), offset, body.len())
}

/// Un caractère UTF-8 coupé à la fin attend la plage suivante.
fn range(mut bytes: Vec<u8>, offset: usize, total: usize) -> Range {
    if offset + bytes.len() < total
        && let Err(error) = std::str::from_utf8(&bytes)
        && error.error_len().is_none()
        && error.valid_up_to() > 0
    {
        bytes.truncate(error.valid_up_to());
    }
    Range {
        bytes,
        offset,
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shape_lists_keys_and_types() {
        let body =
            json!({ "items": [{ "id": 1, "tag": null }, { "id": 2.5, "tag": "a" }], "ok": true });
        assert_eq!(
            shape(body.to_string().as_bytes()).unwrap(),
            json!({ "items": [{ "id": "integer|number", "tag": "null|string" }], "ok": "boolean" })
        );
        assert_eq!(shape(b"<html>"), None);
        assert_eq!(shape(b"{} rest"), None);
    }

    #[test]
    fn output_always_fits() {
        let long = json!({ "text": "é\"".repeat(40_000), "list": vec!["item"; 50_000], "n": 1 });
        let short = fit(long, 16 << 10);
        assert!(short.to_string().len() <= 16 << 10);
        assert_eq!(short["n"], 1);
        assert_eq!(fit(json!({ "a": "b" }), 100), json!({ "a": "b" }));
    }

    #[test]
    fn bodies_are_masked_and_read_by_ranges() {
        let bodies = Bodies::default();
        let body = format!("{}s3cret{}", "é".repeat(50_000), "a".repeat(30_000));
        bodies
            .keep("1".into(), &mask_bytes(body.as_bytes(), &["s3cret".into()]))
            .unwrap();
        let (mut all, mut at) = (Vec::new(), Some(0));
        while let Some(offset) = at {
            let part = bodies.read("1", offset, Some(1001)).unwrap();
            assert!(std::str::from_utf8(&part.bytes).is_ok());
            at = part.next();
            all.extend(part.bytes);
        }
        assert_eq!(
            String::from_utf8(all).unwrap(),
            body.replace("s3cret", "••••")
        );
        for id in 2..=9 {
            bodies.keep(id.to_string(), b"x").unwrap();
        }
        assert!(
            bodies.read("1", 0, None).is_none(),
            "les plus anciens partent"
        );
    }

    #[test]
    fn binary_bodies_lose_their_secrets() {
        let out = mask_bytes(b"\xff\x00s3cret\xfe s3cret", &["s3cret".into()]);
        assert_eq!(out, b"\xff\x00******\xfe ******");
    }
}
