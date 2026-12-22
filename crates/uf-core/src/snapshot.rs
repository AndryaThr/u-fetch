//! Snapshots de réponse (plan 27) : capture, comparaison avec tolérances et
//! chemins ignorés, lecture/écriture dans `<requête>.snapshots/<nom>.yaml`.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;
use serde_json_path::JsonPath;
use uf_exec::ResponseMeta;
use uf_model::CoreError;
use uf_model::collection::{FORMAT, KeyValue};
use uf_model::snapshot::{Snapshot, SnapshotResponse, Tolerance};
use uf_store::file::{Item, ItemFile};
use uf_store::storage::{FsStorage, Storage};

/// Une différence entre la référence et la réponse courante.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Difference {
    /// Chemin JSONPath normalisé (`$['body']['id']`) ou `$.status`.
    pub path: String,
    pub expected: String,
    pub actual: String,
}

fn key_value(name: &str, value: &str) -> KeyValue {
    KeyValue {
        name: name.to_owned(),
        value: Some(value.to_owned()),
        enabled: true,
        description: None,
        extra: Default::default(),
    }
}

/// Réponse à figer : les en-têtes volatils (date, cookie de session) ne sont
/// pas copiés dans un fichier commité.
pub fn response(meta: &ResponseMeta, body: &[u8]) -> SnapshotResponse {
    let headers = meta
        .headers
        .iter()
        .filter(|header| {
            !header.name.eq_ignore_ascii_case("date")
                && !header.name.eq_ignore_ascii_case("set-cookie")
        })
        .map(|header| key_value(&header.name, &header.value))
        .collect();
    SnapshotResponse {
        status: meta.status,
        headers,
        body: Some(String::from_utf8_lossy(body).into_owned()),
        extra: Default::default(),
    }
}

/// Capture une réponse sous un nouvel identifiant.
pub fn capture(name: &str, meta: &ResponseMeta, body: &[u8]) -> Snapshot {
    Snapshot {
        format: FORMAT,
        id: crate::collections::new_id(),
        name: name.to_owned(),
        response: response(meta, body),
        ignore: Vec::new(),
        tolerance: Vec::new(),
        extra: Default::default(),
    }
}

/// Capture depuis les seuls champs connus de l'UI (statut, en-têtes, body),
/// sans reconstruire toute la métadonnée du moteur.
pub fn capture_parts(
    name: &str,
    status: u16,
    headers: impl IntoIterator<Item = (String, String)>,
    body: &[u8],
) -> Snapshot {
    let headers = headers
        .into_iter()
        .filter(|(name, _)| {
            !name.eq_ignore_ascii_case("date") && !name.eq_ignore_ascii_case("set-cookie")
        })
        .map(|(name, value)| key_value(&name, &value))
        .collect();
    Snapshot {
        format: FORMAT,
        id: crate::collections::new_id(),
        name: name.to_owned(),
        response: SnapshotResponse {
            status,
            headers,
            body: Some(String::from_utf8_lossy(body).into_owned()),
            extra: Default::default(),
        },
        ignore: Vec::new(),
        tolerance: Vec::new(),
        extra: Default::default(),
    }
}

fn strip_request_extension(path: &str) -> &str {
    for suffix in [".req.yaml", ".gql.yaml", ".soap.yaml"] {
        if let Some(stem) = path.strip_suffix(suffix) {
            return stem;
        }
    }
    path
}

/// Dossier des snapshots d'une requête (`collection/a.req.yaml` →
/// `collection/a.snapshots`).
pub fn directory(request_path: &str) -> String {
    format!("{}.snapshots", strip_request_extension(request_path))
}

/// Chemin canonique d'un snapshot nommé.
pub fn path_for(request_path: &str, name: &str) -> String {
    format!(
        "{}/{}.yaml",
        directory(request_path),
        uf_model::slug::slugify(name)
    )
}

/// Écrit le snapshot en forme canonique et renvoie son chemin.
pub fn save(
    storage: &dyn Storage,
    request_path: &str,
    snapshot: &Snapshot,
) -> Result<String, CoreError> {
    let path = path_for(request_path, &snapshot.name);
    write(storage, &path, snapshot)?;
    Ok(path)
}

fn write(storage: &dyn Storage, path: &str, snapshot: &Snapshot) -> Result<(), CoreError> {
    let file = ItemFile {
        header: String::new(),
        item: Item::Snapshot(snapshot.clone()),
        read_only: None,
    };
    uf_store::collection::save(storage, path, &file)
}

/// Lit un snapshot à son chemin.
pub fn load(storage: &dyn Storage, path: &str) -> Result<Snapshot, CoreError> {
    match uf_store::collection::read_file(storage, path)?.item {
        Item::Snapshot(snapshot) => Ok(snapshot),
        _ => Err(CoreError::new("snapshot-invalid").arg("path", path)),
    }
}

/// Évalue tous les snapshots d'une requête : une différence produit un test
/// en échec (affiché dans l'onglet Tests, repris par le runner et l'historique).
pub fn evaluate(
    storage: &dyn Storage,
    request_path: &str,
    actual: &SnapshotResponse,
) -> Result<Vec<uf_script::TestResult>, CoreError> {
    let dir = directory(request_path);
    let files = storage.list(&dir).map_err(|error| {
        CoreError::new("io")
            .arg("path", dir.clone())
            .arg("message", error.to_string())
    })?;
    let mut results = Vec::new();
    for path in files.into_iter().filter(|path| path.ends_with(".yaml")) {
        let golden = load(storage, &path)?;
        let differences = compare(&golden, actual);
        results.push(uf_script::TestResult {
            name: format!("snapshot {}", golden.name),
            passed: differences.is_empty(),
            skipped: false,
            error: (!differences.is_empty()).then(|| {
                differences
                    .iter()
                    .map(|difference| {
                        format!(
                            "{}: expected {}, got {}",
                            difference.path, difference.expected, difference.actual
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            }),
            line: None,
        });
    }
    Ok(results)
}

/// [`evaluate`] avec le stockage disque de la collection à `root`.
pub fn evaluate_at(
    root: &std::path::Path,
    request_path: &str,
    actual: &SnapshotResponse,
) -> Result<Vec<uf_script::TestResult>, CoreError> {
    evaluate(&FsStorage::new(root), request_path, actual)
}

/// Remplace la réponse attendue des snapshots qui ne correspondent plus ; leurs
/// `ignore` et leurs tolérances restent.
pub fn update_at(
    root: &std::path::Path,
    request_path: &str,
    actual: &SnapshotResponse,
) -> Result<Vec<uf_script::TestResult>, CoreError> {
    let storage = FsStorage::new(root);
    let dir = directory(request_path);
    for path in storage.list(&dir).unwrap_or_default() {
        if !path.ends_with(".yaml") {
            continue;
        }
        let mut golden = load(&storage, &path)?;
        if !compare(&golden, actual).is_empty() {
            golden.response = actual.clone();
            write(&storage, &path, &golden)?;
        }
    }
    evaluate(&storage, request_path, actual)
}

fn json_path(path: &str, name: &str, index: Option<usize>) -> String {
    match index {
        Some(index) => format!("{path}[{index}]"),
        None => format!("{path}['{name}']"),
    }
}

fn difference(path: String, expected: impl Into<String>, actual: impl Into<String>) -> Difference {
    Difference {
        path,
        expected: expected.into(),
        actual: actual.into(),
    }
}

fn tolerance_matches(golden: &Value, actual: &Value, tolerance: &Tolerance) -> bool {
    let (Some(left), Some(right)) = (golden.as_f64(), actual.as_f64()) else {
        return false;
    };
    let delta = (left - right).abs();
    tolerance.abs.is_some_and(|limit| delta <= limit)
        || tolerance
            .rel
            .is_some_and(|limit| delta <= limit * left.abs())
}

fn compare_json(
    path: &str,
    golden: &Value,
    actual: &Value,
    ignored: &HashSet<String>,
    tolerated: &[(HashSet<String>, Tolerance)],
    out: &mut Vec<Difference>,
) {
    if ignored.contains(path) {
        return;
    }
    match (golden, actual) {
        (Value::Object(left), Value::Object(right)) => {
            for (key, expected) in left {
                let child = json_path(path, key, None);
                match right.get(key) {
                    Some(actual) => compare_json(&child, expected, actual, ignored, tolerated, out),
                    None => {
                        if !ignored.contains(&child) {
                            out.push(difference(child, expected.to_string(), "<absent>"));
                        }
                    }
                }
            }
            for (key, actual) in right {
                if !left.contains_key(key) {
                    let child = json_path(path, key, None);
                    if !ignored.contains(&child) {
                        out.push(difference(child, "<absent>", actual.to_string()));
                    }
                }
            }
        }
        (Value::Array(left), Value::Array(right)) => {
            let common = left.len().min(right.len());
            for index in 0..common {
                let child = format!("{path}[{index}]");
                compare_json(&child, &left[index], &right[index], ignored, tolerated, out);
            }
            for (index, expected) in left.iter().enumerate().skip(common) {
                let child = format!("{path}[{index}]");
                if !ignored.contains(&child) {
                    out.push(difference(child, expected.to_string(), "<absent>"));
                }
            }
            for (index, actual) in right.iter().enumerate().skip(common) {
                let child = format!("{path}[{index}]");
                if !ignored.contains(&child) {
                    out.push(difference(child, "<absent>", actual.to_string()));
                }
            }
        }
        (Value::Number(_), Value::Number(_))
            if tolerated.iter().any(|(locations, tolerance)| {
                locations.contains(path) && tolerance_matches(golden, actual, tolerance)
            }) => {}
        _ if golden == actual => {}
        _ => out.push(difference(
            path.to_owned(),
            golden.to_string(),
            actual.to_string(),
        )),
    }
}

fn locations(golden: &Value, expression: &str) -> Result<HashSet<String>, String> {
    let path = JsonPath::parse(expression).map_err(|error| error.to_string())?;
    Ok(path
        .query_located(golden)
        .all()
        .iter()
        .map(|node| node.location().to_string())
        .collect())
}

/// Compare une référence et une réponse. Les `ignore` (JSONPath) portent sur le
/// body JSON ; une expression invalide est signalée comme une différence.
pub fn compare(golden: &Snapshot, actual: &SnapshotResponse) -> Vec<Difference> {
    let mut out = Vec::new();
    if golden.response.status != actual.status {
        out.push(difference(
            "$.status".into(),
            golden.response.status.to_string(),
            actual.status.to_string(),
        ));
    }
    for expected in &golden.response.headers {
        let found = actual
            .headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(&expected.name))
            .and_then(|header| header.value.as_deref());
        let expected_value = expected.value.as_deref().unwrap_or("");
        if found != Some(expected_value) {
            out.push(difference(
                format!("$.headers.{}.", expected.name),
                expected_value.to_owned(),
                found.unwrap_or("<absent>").to_owned(),
            ));
        }
    }

    let expected_body = golden.response.body.as_deref().unwrap_or("");
    let actual_body = actual.body.as_deref().unwrap_or("");
    let golden_json = serde_json::from_str::<Value>(expected_body).ok();
    let actual_json = serde_json::from_str::<Value>(actual_body).ok();
    match (golden_json, actual_json) {
        (Some(golden_value), Some(actual_value)) => {
            let mut ignored = HashSet::new();
            for expression in &golden.ignore {
                match locations(&golden_value, expression) {
                    Ok(found) => ignored.extend(found),
                    Err(message) => out.push(difference(
                        format!("$.ignore[{expression}]"),
                        "valid JSONPath",
                        message,
                    )),
                }
            }
            let tolerated: Vec<(HashSet<String>, Tolerance)> = golden
                .tolerance
                .iter()
                .filter_map(|tolerance| {
                    locations(&golden_value, &tolerance.path)
                        .ok()
                        .map(|found| (found, tolerance.clone()))
                })
                .collect();
            compare_json(
                "$",
                &golden_value,
                &actual_value,
                &ignored,
                &tolerated,
                &mut out,
            );
        }
        _ if expected_body == actual_body => {}
        _ => out.push(difference("$.body".into(), expected_body, actual_body)),
    }
    out
}

/// Aide de test : remplace le body d'une réponse capturée.
#[doc(hidden)]
pub fn actual(status: u16, headers: Vec<(&str, &str)>, body: &str) -> SnapshotResponse {
    SnapshotResponse {
        status,
        headers: headers
            .into_iter()
            .map(|(name, value)| key_value(name, value))
            .collect(),
        body: Some(body.to_owned()),
        extra: Default::default(),
    }
}
