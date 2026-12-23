//! Scan de secrets (plan 38) : règles, entropie et empreintes, sans E/S.
//!
//! `uf-core::secret_scan` lit les fichiers et le manifeste ; ce module ne voit
//! que des textes (plus la lecture de l'index git pour `staged_files`). Un
//! [`Finding`] ne porte jamais la valeur secrète, seulement son empreinte
//! SHA-256 (`rule + valeur`) qui sert à l'exempter dans
//! `ufetch.yaml > secretScan.allow`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uf_model::CoreError;
use uf_model::node::Node;

use crate::rules::RULES;

/// Résultat d'un scan : assez pour afficher et exempter, jamais la valeur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Finding {
    pub path: String,
    /// Ligne depuis 1.
    pub line: u32,
    /// Colonne depuis 1, en caractères.
    pub column: u32,
    /// Identifiant stable de la règle (`aws-access-key-id`, `entropy-base64`…).
    pub rule: String,
    /// SHA-256 hexadécimal de `rule + valeur`, l'empreinte de `secretScan.allow`.
    pub fingerprint: String,
}

/// Fichier à scanner : chemin affiché et texte complet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanFile {
    pub path: String,
    pub text: String,
}

impl ScanFile {
    pub fn new(path: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            text: text.into(),
        }
    }
}

/// Détection interne, avec la valeur : réservée à la conversion en variable
/// secrète. Ne jamais l'envoyer à l'UI ni l'écrire dans un journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub finding: Finding,
    pub value: String,
    /// Octets dans le texte du fichier.
    pub start: usize,
    pub end: usize,
}

/// Longueur minimale d'une chaîne soumise à l'entropie.
pub const MIN_ENTROPY_LENGTH: usize = 20;
/// Seuil de Shannon par caractère pour un alphabet base64 (URL comprise).
pub const BASE64_ENTROPY_THRESHOLD: f64 = 4.5;
/// Seuil de Shannon par caractère pour l'alphabet hexadécimal.
pub const HEX_ENTROPY_THRESHOLD: f64 = 3.0;

struct CompiledRule {
    rule: &'static crate::rules::Rule,
    regex: Regex,
}

fn compiled_rules() -> &'static [CompiledRule] {
    static COMPILED: LazyLock<Vec<CompiledRule>> = LazyLock::new(|| {
        RULES
            .iter()
            .map(|rule| CompiledRule {
                rule,
                regex: Regex::new(rule.pattern).expect("motif de règle valide"),
            })
            .collect()
    });
    &COMPILED
}

/// Suite candidate à l'entropie : au moins [`MIN_ENTROPY_LENGTH`] caractères
/// d'un alphabet base64 ou hexadécimal.
static ENTROPY_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9+/=_-]{20,}").expect("motif d'entropie valide"));

/// Toutes les détections d'un lot de fichiers.
pub fn scan(files: &[ScanFile]) -> Vec<Finding> {
    scan_allowed(files, &[])
}

/// Comme [`scan`], en retirant les empreintes de l'allowlist du manifeste.
pub fn scan_allowed(files: &[ScanFile], allow: &[String]) -> Vec<Finding> {
    scan_hits(files, allow)
        .into_iter()
        .map(|hit| hit.finding)
        .collect()
}

/// Détections complètes, triées par chemin, ligne, colonne puis règle.
pub fn scan_hits(files: &[ScanFile], allow: &[String]) -> Vec<Hit> {
    let mut out = Vec::new();
    for file in files {
        out.extend(file_hits(file, allow));
    }
    out.sort_by(|a, b| {
        (
            a.finding.path.as_str(),
            a.finding.line,
            a.finding.column,
            a.finding.rule.as_str(),
            a.start,
        )
            .cmp(&(
                b.finding.path.as_str(),
                b.finding.line,
                b.finding.column,
                b.finding.rule.as_str(),
                b.start,
            ))
    });
    out
}

fn allowed(allow: &[String], fingerprint: &str) -> bool {
    allow.iter().any(|entry| entry == fingerprint)
}

/// Empreinte d'une détection : SHA-256 hexadécimal de `rule + valeur`.
pub fn fingerprint(rule: &str, value: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(rule.as_bytes());
    hash.update(value.as_bytes());
    let digest = hash.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Entropie de Shannon, en bits par caractère.
pub fn shannon(value: &str) -> f64 {
    let len = value.chars().count();
    if len == 0 {
        return 0.0;
    }
    let mut counts: HashMap<char, usize> = HashMap::new();
    for c in value.chars() {
        *counts.entry(c).or_default() += 1;
    }
    counts
        .values()
        .map(|&n| {
            let p = n as f64 / len as f64;
            -p * p.log2()
        })
        .sum()
}

fn is_uuid(token: &str) -> bool {
    let bytes = token.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|&i| bytes[i] == b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| [8, 13, 18, 23].contains(&i) || b.is_ascii_hexdigit())
}

fn looks_like_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "example",
        "placeholder",
        "changeme",
        "your_",
        "your-",
        "dummy",
        "xxxx",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Règle d'entropie applicable à un jeton, avec son seuil par alphabet.
fn entropy_rule(token: &str) -> Option<&'static str> {
    if token.len() < MIN_ENTROPY_LENGTH || looks_like_placeholder(token) {
        return None;
    }
    let hex = token.bytes().all(|b| b.is_ascii_hexdigit());
    if hex {
        // Empreintes usuelles (MD5, SHA-1, SHA-256, SHA-512) : connues, pas des secrets.
        if matches!(token.len(), 32 | 40 | 64 | 128)
            || !token.bytes().any(|b| b.is_ascii_alphabetic())
            || shannon(token) < HEX_ENTROPY_THRESHOLD
        {
            return None;
        }
        return Some("entropy-hex");
    }
    let base64 = token
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'_' | b'-'));
    if !base64
        || is_uuid(token)
        || !token.bytes().any(|b| b.is_ascii_digit())
        || !token.bytes().any(|b| b.is_ascii_alphabetic())
        || shannon(token) < BASE64_ENTROPY_THRESHOLD
    {
        return None;
    }
    Some("entropy-base64")
}

fn position(text: &str, offset: usize) -> (u32, u32) {
    let before = &text[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count() as u32 + 1;
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    let column = before[line_start..].chars().count() as u32 + 1;
    (line, column)
}

fn locate(text: &str, token: &str, from: &mut usize) -> Option<usize> {
    let start = text
        .get(*from..)?
        .find(token)
        .map(|at| at + *from)
        .or_else(|| text.find(token))?;
    *from = start + token.len();
    Some(start)
}

fn file_hits(file: &ScanFile, allow: &[String]) -> Vec<Hit> {
    let text = &file.text;
    let mut hits: Vec<Hit> = Vec::new();
    for compiled in compiled_rules() {
        for caps in compiled.regex.captures_iter(text) {
            let Some(full) = caps.get(0) else { continue };
            let matched = caps
                .get(1)
                .filter(|capture| !capture.as_str().is_empty())
                .unwrap_or(full);
            let value = matched.as_str();
            if value.contains("{{") || value.contains("}}") || looks_like_placeholder(value) {
                continue;
            }
            let print = fingerprint(compiled.rule.id, value);
            let (line, column) = position(text, matched.start());
            hits.push(Hit {
                finding: Finding {
                    path: file.path.clone(),
                    line,
                    column,
                    rule: compiled.rule.id.to_owned(),
                    fingerprint: print,
                },
                value: value.to_owned(),
                start: matched.start(),
                end: matched.end(),
            });
        }
    }
    // Une valeur peut répondre à plusieurs règles : on garde la première
    // (la plus spécifique dans la table) et on refuse les chevauchements.
    hits.sort_by_key(|hit| (hit.start, hit.end));
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut unique: Vec<Hit> = Vec::new();
    for hit in hits {
        if spans
            .iter()
            .any(|&(start, end)| hit.start < end && hit.end > start)
        {
            continue;
        }
        spans.push((hit.start, hit.end));
        unique.push(hit);
    }
    let mut hits = unique;
    // Entropie de Shannon : seulement les champs de valeur de la collection.
    if let Ok(document) = uf_store::yaml::parse(text) {
        let mut scalars = Vec::new();
        collect_scalars(&document.root, false, &mut scalars);
        let mut from = 0usize;
        for scalar in scalars {
            let trimmed = scalar.trim();
            if trimmed.is_empty()
                || trimmed.contains("{{")
                || trimmed.contains("}}")
                || trimmed.contains("://")
            {
                continue;
            }
            for found in ENTROPY_TOKEN.find_iter(&scalar) {
                let token = found.as_str();
                let Some(rule) = entropy_rule(token) else {
                    continue;
                };
                let Some(start) = locate(text, token, &mut from) else {
                    continue;
                };
                let end = start + token.len();
                if spans.iter().any(|&(s, e)| start < e && end > s) {
                    continue;
                }
                let print = fingerprint(rule, token);
                let (line, column) = position(text, start);
                hits.push(Hit {
                    finding: Finding {
                        path: file.path.clone(),
                        line,
                        column,
                        rule: rule.to_owned(),
                        fingerprint: print,
                    },
                    value: token.to_owned(),
                    start,
                    end,
                });
            }
        }
    }
    // L'allowlist s'applique en dernier : une détection explicite exemptée doit
    // continuer à masquer la détection d'entropie qui couvre la même valeur.
    hits.retain(|hit| !allowed(allow, &hit.finding.fingerprint));
    hits
}

fn context_key(key: &str) -> bool {
    matches!(key, "value" | "headers" | "body" | "auth" | "variables")
}

/// Scalaire utilisable pour l'entropie : dans `value`, `headers`, `body`, `auth`
/// ou `variables` ; une variable `secret: true` sans valeur n'est pas lue.
fn collect_scalars(node: &Node, in_context: bool, out: &mut Vec<String>) {
    match node {
        Node::Scalar(scalar) => {
            if in_context {
                out.push(scalar.text.clone());
            }
        }
        Node::Seq(items) => {
            for item in items {
                collect_scalars(item, in_context, out);
            }
        }
        Node::Map(map) => {
            let secret_without_value = map.get("value").is_none()
                && map
                    .get("secret")
                    .and_then(|node| match node {
                        Node::Scalar(scalar) => Some(scalar.text == "true"),
                        _ => None,
                    })
                    .unwrap_or(false);
            if secret_without_value {
                return;
            }
            for (key, child) in &map.0 {
                collect_scalars(child, in_context || context_key(key), out);
            }
        }
    }
}

/// Contenu de l'index git à scanner (`git diff --cached`), sans E/S de plus.
/// Seuls les ajouts, modifications et renommages sont lus ; les binaires et les
/// fichiers non UTF-8 sont ignorés.
pub fn staged_files(dir: &Path) -> Result<Vec<ScanFile>, CoreError> {
    let root = crate::top(dir);
    let listing = git_bytes(
        &root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
        ],
    )?;
    let mut files = Vec::new();
    for path in String::from_utf8_lossy(&listing)
        .split('\0')
        .filter(|path| !path.is_empty())
    {
        let spec = format!(":{path}");
        let blob = git_bytes(&root, &["show", &spec])?;
        if blob.contains(&0) {
            continue;
        }
        let Ok(text) = String::from_utf8(blob) else {
            continue;
        };
        files.push(ScanFile::new(path, text));
    }
    Ok(files)
}

fn git_bytes(dir: &Path, args: &[&str]) -> Result<Vec<u8>, CoreError> {
    let out = crate::git(dir)
        .args(args)
        .output()
        .map_err(|error| crate::spawn_error(args, error))?;
    if !out.status.success() {
        return Err(crate::failed(
            args,
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn corpus(part: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/corpus/secrets")
            .join(part)
    }

    fn read_files(dir: &Path) -> Vec<ScanFile> {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .collect();
        paths.sort();
        paths
            .into_iter()
            .map(|path| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                ScanFile::new(name, std::fs::read_to_string(&path).unwrap())
            })
            .collect()
    }

    #[test]
    fn corpus_positives_are_all_detected() {
        let files = read_files(&corpus("positives"));
        assert!(
            files.len() >= 10,
            "corpus positif trop court : {}",
            files.len()
        );
        for file in &files {
            // Le nom du fichier (avant le premier point) est la règle attendue.
            let expected = file.path.split('.').next().unwrap();
            let findings = scan(std::slice::from_ref(file));
            assert!(
                findings.iter().any(|finding| finding.rule == expected),
                "{} : règle {expected} absente de {findings:?}",
                file.path
            );
            for finding in &findings {
                assert_eq!(finding.path, file.path);
                assert_eq!(finding.fingerprint.len(), 64);
                assert!(finding.line >= 1 && finding.column >= 1);
            }
        }
    }

    #[test]
    fn corpus_negatives_have_no_findings() {
        let files = read_files(&corpus("negatives"));
        assert!(
            files.len() >= 4,
            "corpus négatif trop court : {}",
            files.len()
        );
        for file in &files {
            assert_eq!(
                scan(std::slice::from_ref(file)),
                Vec::new(),
                "faux positif dans {}",
                file.path
            );
        }
    }

    #[test]
    fn fingerprint_and_allowlist_filter_findings() {
        let value = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        let file = ScanFile::new("collection/a.req.yaml", format!("token: {value}\n"));
        let findings = scan(std::slice::from_ref(&file));
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].rule, "github-pat");
        assert_eq!(findings[0].line, 1);
        assert_eq!(findings[0].column, 8);
        assert_eq!(findings[0].fingerprint, fingerprint("github-pat", &value));
        let kept = scan_allowed(
            std::slice::from_ref(&file),
            &[findings[0].fingerprint.clone()],
        );
        assert!(kept.is_empty());
    }

    #[test]
    fn templates_and_secret_variables_without_value_are_ignored() {
        let file = ScanFile::new(
            "environments/dev.yaml",
            [
                "format: 1",
                "id: ENV",
                "name: Dev",
                "variables:",
                "  - name: token",
                "    value: \"{{token}}\"",
                "  - name: apiKey",
                "    secret: true",
            ]
            .join("\n"),
        );
        assert!(scan(&[file]).is_empty());
    }

    #[test]
    fn entropy_ignores_short_values_uuids_and_hashes() {
        let file = ScanFile::new(
            "collection/a.req.yaml",
            [
                "headers:",
                "  - name: X-Id",
                "    value: 123e4567-e89b-12d3-a456-426614174000",
                "  - name: X-Hash",
                "    value: 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "  - name: X-Short",
                "    value: dGhpcyBpcyB1bmVzZWNyZXQ=",
                "  - name: X-Url",
                "    value: https://example.test/a/really/long/path/with/words",
            ]
            .join("\n"),
        );
        assert!(scan(&[file]).is_empty());
    }

    #[test]
    fn entropy_detects_long_values_in_auth_and_body_fields() {
        let secret = "kJ8sQ2mN9vX4cR7tY1pL6wZ3bH5dF0gA8uE2iO4qS7x";
        let file = ScanFile::new(
            "collection/a.req.yaml",
            [
                "auth:".to_owned(),
                format!("  token: {secret}"),
                "body:".to_owned(),
                format!("  content: '{{\"key\": \"{secret}\"}}'"),
            ]
            .join("\n"),
        );
        let findings = scan(&[file]);
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(findings.iter().all(|f| f.rule == "entropy-base64"));
    }

    #[test]
    fn staged_files_read_the_index_and_skip_binaries() {
        let dir = std::env::temp_dir().join(format!("uf-git-scan-staged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::init(&dir).unwrap();
        let token = "ghp_aB3dE7gH1jK5mN9pQ2rS6tU0vW4xY8zAbC3d";
        std::fs::write(dir.join("staged.txt"), format!("token: {token}\n")).unwrap();
        std::fs::write(dir.join("unstaged.txt"), format!("token: {token}\n")).unwrap();
        std::fs::write(dir.join("binary.bin"), [0u8, 1, 2, 255]).unwrap();
        crate::stage(&dir, &["staged.txt".to_owned(), "binary.bin".to_owned()]).unwrap();
        // La copie de travail change après l'indexation : c'est l'index qui compte.
        std::fs::write(dir.join("staged.txt"), "propre\n").unwrap();
        let files = staged_files(&dir).unwrap();
        assert!(files.iter().any(|file| file.path == "staged.txt"));
        assert!(!files.iter().any(|file| file.path == "unstaged.txt"));
        assert!(!files.iter().any(|file| file.path == "binary.bin"));
        let staged = files.iter().find(|file| file.path == "staged.txt").unwrap();
        assert!(staged.text.contains(token));
        assert_eq!(scan(&files).len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
