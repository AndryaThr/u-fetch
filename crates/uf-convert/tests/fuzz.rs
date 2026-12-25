//! Fuzzing par mutation des parseurs d'import (plan 22), sans libFuzzer.
//!
//! Part du corpus `tests/corpus/`, applique des mutations et vérifie : aucune
//! panique, et pour une collection Postman lisible, l'export se relit à l'identique.
//! `cargo test` : courte campagne déterministe ; `cargo xtask fuzz [s]` : campagne
//! longue (`UF_FUZZ_SECONDS`, rejouable avec `UF_FUZZ_SEED`).

mod common;

use std::time::{Duration, Instant};

use uf_convert::{Import, Input};

const FRAGMENTS: &[&str] = &[
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "\"",
    "null",
    "true",
    "1e309",
    "-0",
    "\\u0000",
    "é",
    "😀",
    "\"$ref\": \"#/\"",
    "\"$ref\": \"#/components\"",
    "\"item\": [",
    "\"mode\": \"raw\"",
    "{{",
    "}}",
    "{%",
    "%}",
    "\n",
    "  - ",
    ": ",
    "'",
    "curl ",
    " -H ",
    " -d ",
    "`\n",
    "^\n",
    "\\\n",
    "###\n",
    "> {% ",
    "< {% ",
    "<<",
    ">>",
    "--frontiere",
    "@a = ",
    "# @",
    "GRAPHQL ",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(rng: &mut Rng, input: &[u8], corpus: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = input.to_vec();
    for _ in 0..1 + rng.below(4) {
        let at = rng.below(out.len() + 1);
        match rng.below(5) {
            0 if !out.is_empty() => {
                let i = rng.below(out.len());
                out[i] = rng.next() as u8;
            }
            1 if !out.is_empty() => {
                let end = (at + rng.below(32)).min(out.len());
                out.drain(at.min(end)..end);
            }
            2 => {
                let fragment = FRAGMENTS[rng.below(FRAGMENTS.len())].as_bytes();
                out.splice(at..at, fragment.iter().copied());
            }
            3 => {
                let other = &corpus[rng.below(corpus.len())].1;
                let start = rng.below(other.len());
                let end = (start + rng.below(128)).min(other.len());
                out.splice(at..at, other[start..end].iter().copied());
            }
            _ => {
                let len = out.len();
                if len > 1 {
                    let (a, b) = (rng.below(len), rng.below(len));
                    out.swap(a, b);
                }
            }
        }
    }
    out
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id{n}")
    }
}

/// Exporte au même format puis relit.
fn round_trip(out: &Import) -> Option<Import> {
    let export = uf_convert::export(out, out.format)?;
    let mut again = common::reimport(&export)
        .unwrap_or_else(|e| panic!("export illisible ({e:?}) :\n{}", export.files[0].1));
    again.format = out.format;
    Some(again)
}

fn check(name: &str, bytes: &[u8]) {
    let mut input = Input::new(name, bytes);
    if name.ends_with(".http") {
        input.name = "a.http".to_owned();
    }
    let Ok(first) = uf_convert::import(&input, &mut ids()) else {
        return;
    };
    if first.requests() == 0 {
        return;
    }
    let Some(second) = round_trip(&first) else {
        return;
    };
    // Un document valide revient à l'identique (`corpus.rs`). Abîmé, ce qui sort
    // de son schéma peut se ranger autrement : après quelques relectures, plus
    // rien ne bouge.
    let (mut left, mut right) = (first, second);
    for _ in 0..4 {
        if left.items == right.items {
            break;
        }
        let Some(next) = round_trip(&right) else {
            return;
        };
        left = std::mem::replace(&mut right, next);
    }
    if left.items != right.items {
        let (a, b) = (format!("{:?}", left.items), format!("{:?}", right.items));
        let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
        let at = (0..=at).rev().find(|i| a.is_char_boundary(*i)).unwrap_or(0);
        let from = a[..at].char_indices().rev().nth(200).map_or(0, |(i, _)| i);
        let end = |s: &str| {
            s[at..]
                .char_indices()
                .nth(200)
                .map_or(s.len(), |(i, _)| at + i)
        };
        panic!(
            "export {} avec perte :\n{}\n≠\n{}",
            left.format.code(),
            &a[from..end(&a)],
            &b[from..end(&b)]
        );
    }
}

fn campaign(seed: u64, budget: Duration, max_iterations: u64) -> u64 {
    let corpus: Vec<(String, Vec<u8>)> = common::corpus().into_iter().collect();
    let mut rng = Rng(seed | 1);
    let start = Instant::now();
    let mut n = 0;
    while n < max_iterations && start.elapsed() < budget {
        let (name, base) = &corpus[rng.below(corpus.len())];
        let input = mutate(&mut rng, base, &corpus);
        if let Err(panic) = std::panic::catch_unwind(|| check(name, &input)) {
            let dir = std::env::temp_dir().join("uf-fuzz-crash");
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(format!("convert-{seed}-{n}"));
            std::fs::write(&file, &input).unwrap();
            eprintln!("entrée fautive ({name}) enregistrée : {}", file.display());
            std::panic::resume_unwind(panic);
        }
        n += 1;
    }
    n
}

#[test]
fn short_deterministic_campaign() {
    campaign(0x5eed, Duration::from_secs(20), 3_000);
}

#[test]
#[ignore = "campagne longue : cargo xtask fuzz"]
fn long_campaign() {
    let seconds = std::env::var("UF_FUZZ_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let seed = std::env::var("UF_FUZZ_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    eprintln!("fuzz : graine {seed} (UF_FUZZ_SEED={seed} pour rejouer), {seconds} s");
    let n = campaign(seed, Duration::from_secs(seconds), u64::MAX);
    eprintln!("fuzz : {n} entrées, aucune panique");
}

/// Les mêmes propriétés sur de vrais fichiers : tout ce que contient `UF_CORPUS`.
/// Dit combien de fichiers de chaque format ont été reconnus, et tous les défauts.
#[test]
#[ignore = "demande un dossier de fichiers réels : UF_CORPUS"]
fn real_files() {
    let Some(corpus) = std::env::var_os("UF_CORPUS") else {
        eprintln!("corpus : UF_CORPUS absent, rien à lire");
        return;
    };
    let mut pending = vec![std::path::PathBuf::from(corpus)];
    let (mut formats, mut refused, mut faulty) = (std::collections::BTreeMap::new(), 0, 0);
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            let entries = std::fs::read_dir(&path).unwrap();
            pending.extend(entries.map(|entry| entry.unwrap().path()));
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let input = Input::new(name.as_str(), bytes.as_slice());
        let Some(format) = uf_convert::detect(&input) else {
            continue;
        };
        let start = Instant::now();
        let outcome = std::panic::catch_unwind(|| {
            let read = uf_convert::import(&input, &mut ids());
            check(&name, &bytes);
            read.map(|import| import.requests())
        });
        let (files, requests) = formats.entry(format.code()).or_insert((0, 0));
        *files += 1;
        match outcome {
            Ok(Ok(n)) => *requests += n,
            Ok(Err(error)) => {
                refused += 1;
                eprintln!("refusé {} : {error:?}", path.display());
            }
            Err(_) => {
                faulty += 1;
                eprintln!("FAUTIF {}", path.display());
            }
        }
        if start.elapsed() > Duration::from_secs(5) {
            eprintln!("lent {} : {:?}", path.display(), start.elapsed());
        }
    }
    eprintln!("format : (fichiers, requêtes) {formats:?}, refusés {refused}, fautifs {faulty}");
    assert_eq!(faulty, 0);
}
