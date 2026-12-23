//! Réponses GraphQL incrémentales (`@defer`, `@stream`, plan 45) : parties d'un
//! `multipart/mixed` lues en flux, puis réunies en une seule réponse.

use serde_json::{Map, Value};

/// Séparateur d'un `multipart/mixed`, d'après son `Content-Type`.
pub(crate) fn boundary(content_type: &str) -> Option<String> {
    let (kind, rest) = content_type.split_once(';').unwrap_or((content_type, ""));
    if !kind.trim().eq_ignore_ascii_case("multipart/mixed") {
        return None;
    }
    let given = rest.split(';').find_map(|part| {
        let (name, value) = part.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("boundary")
            .then(|| value.trim().trim_matches('"').to_owned())
    });
    // La spécification GraphQL prend `-` quand le serveur n'en donne pas.
    Some(
        given
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "-".into()),
    )
}

/// Découpe un `multipart/mixed` reçu par morceaux.
#[derive(Debug)]
pub(crate) struct Parts {
    marker: Vec<u8>,
    buffer: Vec<u8>,
    /// Octets déjà parcourus sans y trouver de séparateur.
    scanned: usize,
    started: bool,
    done: bool,
}

impl Parts {
    pub fn new(boundary: &str) -> Self {
        Self {
            marker: format!("\r\n--{boundary}").into_bytes(),
            // Le premier séparateur n'est pas toujours précédé d'une fin de ligne.
            buffer: b"\r\n".to_vec(),
            scanned: 0,
            started: false,
            done: false,
        }
    }

    /// Octets gardés en attendant la fin d'une partie.
    pub fn held(&self) -> usize {
        self.buffer.len()
    }

    /// Contenus des parties terminées par ce morceau, sans leurs headers.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        if self.done {
            return out;
        }
        self.buffer.extend_from_slice(chunk);
        while let Some(at) = find(&self.buffer[self.scanned..], &self.marker) {
            let at = self.scanned + at;
            if self.started
                && let Some(end) = find(&self.buffer[..at], b"\r\n\r\n")
            {
                out.push(self.buffer[end + 4..at].to_vec());
            }
            self.started = true;
            self.buffer.drain(..at + self.marker.len());
            self.scanned = 0;
        }
        // `--` après un séparateur termine le message ; il arrive avec lui, ou plus tard.
        if self.started && self.buffer.starts_with(b"--") {
            self.done = true;
            self.buffer.clear();
        }
        self.scanned = self.buffer.len().saturating_sub(self.marker.len());
        out
    }
}

fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    text.windows(wanted.len()).position(|part| part == wanted)
}

/// Réunit la première réponse et ses suites, dans les deux formes en usage :
/// `path` par morceau, ou `pending`/`id`/`completed`.
#[derive(Debug, Default)]
pub(crate) struct Merge {
    result: Option<Map<String, Value>>,
    pending: Vec<(Value, Vec<Value>)>,
}

impl Merge {
    pub fn push(&mut self, part: &[u8]) {
        let Ok(Value::Object(mut part)) = serde_json::from_slice::<Value>(part) else {
            return;
        };
        for entry in list(part.remove("pending")) {
            let path = list(entry.get("path").cloned());
            if let Some(id) = entry.get("id") {
                self.pending.push((id.clone(), path));
            }
        }
        part.remove("hasNext");
        let steps = list(part.remove("incremental"));
        let completed = list(part.remove("completed"));
        if self.result.is_none() {
            self.result = Some(part);
        } else if part.contains_key("path") {
            // Forme la plus ancienne : la suite est la partie elle-même.
            self.apply(Value::Object(part));
        }
        for step in steps {
            self.apply(step);
        }
        for entry in completed {
            self.errors(entry.get("errors"));
            self.pending.retain(|(id, _)| Some(id) != entry.get("id"));
        }
    }

    fn errors(&mut self, errors: Option<&Value>) {
        let errors = list(errors.cloned());
        if let Some(result) = self.result.as_mut().filter(|_| !errors.is_empty())
            && let Value::Array(all) = result
                .entry("errors")
                .or_insert_with(|| Value::Array(Vec::new()))
        {
            all.extend(errors);
        }
    }

    fn apply(&mut self, mut step: Value) {
        self.errors(step.get("errors"));
        let mut path = match step.get("id") {
            Some(id) => match self.pending.iter().find(|(known, _)| known == id) {
                Some((_, path)) => path.clone(),
                None => return,
            },
            None => list(step.get("path").cloned()),
        };
        path.extend(list(step.get("subPath").cloned()));
        let data = step.get_mut("data").map(Value::take);
        let items = step.get_mut("items").map(Value::take);
        let Some(root) = self.result.as_mut().and_then(|r| r.get_mut("data")) else {
            return;
        };
        if let Some(Value::Array(items)) = items {
            // L'ancienne forme donne la position du premier élément.
            let at = path
                .last()
                .and_then(Value::as_u64)
                .filter(|_| step.get("id").is_none());
            if at.is_some() {
                path.pop();
            }
            if let Some(Value::Array(found)) = reach(root, &path) {
                let at = at.map_or(found.len(), |at| (at as usize).min(found.len()));
                let end = (at + items.len()).min(found.len());
                found.splice(at..end, items);
            }
        } else if let Some(data) = data.filter(|data| !data.is_null())
            && let Some(found) = reach(root, &path)
        {
            merge(found, data);
        }
    }

    /// Réponse complète ; `None` si rien n'a pu être lu.
    pub fn finish(self) -> Option<Value> {
        self.result.map(Value::Object)
    }
}

fn list(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    }
}

fn reach<'a>(root: &'a mut Value, path: &[Value]) -> Option<&'a mut Value> {
    path.iter().try_fold(root, |at, step| match step {
        Value::String(name) => at.get_mut(name),
        step => at.get_mut(usize::try_from(step.as_u64()?).ok()?),
    })
}

fn merge(into: &mut Value, from: Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                match into.get_mut(&key) {
                    Some(found) => merge(found, value),
                    None => {
                        into.insert(key, value);
                    }
                }
            }
        }
        // Une même liste reçue deux fois se complète élément par élément.
        (Value::Array(into), Value::Array(from)) if into.len() == from.len() => {
            for (into, from) in into.iter_mut().zip(from) {
                merge(into, from);
            }
        }
        (into, from) => *into = from,
    }
}

/// Réponse complète d'un body `multipart/mixed` déjà reçu.
pub(crate) fn merged(boundary: &str, body: &[u8]) -> Option<Vec<u8>> {
    let mut merge = Merge::default();
    for part in Parts::new(boundary).push(body) {
        merge.push(&part);
    }
    serde_json::to_vec_pretty(&merge.finish()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn multipart(parts: &[Value]) -> String {
        let mut out = String::new();
        for part in parts {
            out.push_str("\r\n--sep\r\nContent-Type: application/json\r\n\r\n");
            out.push_str(&part.to_string());
        }
        out + "\r\n--sep--\r\n"
    }

    fn read(parts: &[Value]) -> Value {
        serde_json::from_slice(&merged("sep", multipart(parts).as_bytes()).unwrap()).unwrap()
    }

    #[test]
    fn boundaries() {
        assert_eq!(
            boundary("multipart/mixed; deferSpec=20220824; boundary=\"a b\"").as_deref(),
            Some("a b")
        );
        assert_eq!(boundary("multipart/mixed").as_deref(), Some("-"));
        assert_eq!(boundary("application/json"), None);
    }

    #[test]
    fn parts_do_not_depend_on_the_split() {
        let text = multipart(&[json!({"a": 1}), json!({"b": "--sep"})]);
        for size in 1..text.len() {
            let mut parts = Parts::new("sep");
            let found: Vec<Vec<u8>> = text
                .as_bytes()
                .chunks(size)
                .flat_map(|chunk| parts.push(chunk))
                .collect();
            assert_eq!(
                found,
                [br#"{"a":1}"#.to_vec(), br#"{"b":"--sep"}"#.to_vec()]
            );
            assert_eq!(parts.held(), 0, "{size}");
        }
    }

    #[test]
    fn merges_steps_located_by_path() {
        let merged = read(&[
            json!({"data": {"user": {"id": 1}, "list": [1]}, "hasNext": true}),
            json!({"incremental": [
                {"path": ["user"], "data": {"name": "A"}},
                {"path": ["list", 1], "items": [2, 3]},
            ], "hasNext": true}),
            json!({"path": ["user"], "data": {"age": 3}, "errors": [{"message": "x"}], "hasNext": false}),
        ]);
        assert_eq!(
            merged,
            json!({
                "data": {"user": {"id": 1, "name": "A", "age": 3}, "list": [1, 2, 3]},
                "errors": [{"message": "x"}],
            })
        );
    }

    #[test]
    fn merges_steps_located_by_pending_id() {
        let merged = read(&[
            json!({"data": {"user": {"box": {"a": 1}}, "list": []},
                "pending": [{"id": "0", "path": ["user"]}, {"id": "1", "path": ["list"]}], "hasNext": true}),
            json!({"incremental": [
                {"id": "0", "subPath": ["box"], "data": {"b": 2}},
                {"id": "1", "items": [1, 2]},
            ], "completed": [{"id": "0"}], "hasNext": true}),
            json!({"incremental": [{"id": "0", "data": {"late": true}}, {"id": "1", "items": [3]}],
                "completed": [{"id": "1", "errors": [{"message": "fin"}]}], "hasNext": false}),
        ]);
        assert_eq!(
            merged,
            json!({
                "data": {"user": {"box": {"a": 1, "b": 2}}, "list": [1, 2, 3]},
                "errors": [{"message": "fin"}],
            })
        );
    }
}
