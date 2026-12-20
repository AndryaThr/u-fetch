//! Fuzzing par mutation du parseur et de l'émetteur, sans libFuzzer (Windows et Linux).
//!
//! Part du corpus canonique, applique des mutations (octets, insertions de
//! fragments YAML, collages) et vérifie : aucune panique, et pour tout fichier
//! lisible, `write` est un point fixe (`write(read(write(x))) == write(x)`).
//!
//! - `cargo test` : courte campagne déterministe ;
//! - `cargo xtask fuzz [secondes]` : campagne longue (`UF_FUZZ_SECONDS`, graine
//!   aléatoire affichée, rejouable avec `UF_FUZZ_SEED`).

use std::path::Path;
use std::time::{Duration, Instant};

use uf_model::node::Node;
use uf_store::file::{self, Kind};
use uf_store::storage::{FsStorage, Storage};
use uf_store::yaml;

const FRAGMENTS: &[&str] = &[
    ": ",
    "\n",
    "\n  ",
    "- ",
    "|\n",
    "|-\n",
    "|+\n",
    ">\n",
    "\"",
    "'",
    "&a ",
    "*a",
    "!!str ",
    "---\n",
    "...\n",
    "{",
    "}",
    "[",
    "]",
    ",",
    "#",
    "? ",
    "\t",
    "\\",
    "\u{0}",
    "é",
    "\u{feff}",
    "~",
    "yes",
    "1e3",
    "format: 2\n",
    "format: 1\n",
    "  - name: x\n",
    "%YAML 1.2\n",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn corpus() -> Vec<(String, Vec<u8>)> {
    let storage = FsStorage::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/canonical"));
    storage
        .list("")
        .unwrap()
        .into_iter()
        .map(|p| {
            let bytes = storage.read(&p).unwrap();
            (p, bytes)
        })
        .collect()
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
                let end = (at + rng.below(16)).min(out.len());
                out.drain(at.min(end)..end);
            }
            2 => {
                let fragment = FRAGMENTS[rng.below(FRAGMENTS.len())].as_bytes();
                out.splice(at..at, fragment.iter().copied());
            }
            3 => {
                let other = &corpus[rng.below(corpus.len())].1;
                let start = rng.below(other.len());
                let end = (start + rng.below(64)).min(other.len());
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

/// Même contenu : textes identiques ; un scalaire nu (booléen, nombre…) reste nu.
/// Une chaîne entre guillemets peut redevenir nue : c'est la forme canonique ; un
/// scalaire nu illisible en contexte bloc passe entre guillemets.
fn same(a: &Node, b: &Node) -> bool {
    match (a, b) {
        (Node::Scalar(x), Node::Scalar(y)) => {
            x.text == y.text && (!x.plain || y.plain || !yaml::plain_safe(&x.text))
        }
        (Node::Seq(x), Node::Seq(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
        }
        (Node::Map(x), Node::Map(y)) => {
            x.len() == y.len()
                && x.0
                    .iter()
                    .zip(&y.0)
                    .all(|((ka, a), (kb, b))| ka == kb && same(a, b))
        }
        _ => false,
    }
}

/// Propriétés vérifiées sur une entrée.
fn check(path: &str, bytes: &[u8]) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    if let Ok(doc) = yaml::parse(text) {
        let emitted = yaml::emit(&doc);
        let again = yaml::parse(&emitted)
            .unwrap_or_else(|e| panic!("réémission illisible ({e}) :\n{text:?}\n→\n{emitted:?}"));
        assert!(
            same(&doc.root, &again.root) && doc.header == again.header,
            "l'émission change le document :\n{text:?}\n→\n{emitted:?}"
        );
    }
    let kind = Kind::of(path).expect("corpus typé");
    if let Ok(read) = file::read(kind, text)
        && let Ok(written) = file::write(&read)
    {
        let reread =
            file::read(kind, &written).unwrap_or_else(|e| panic!("relecture ({e}) :\n{written:?}"));
        assert_eq!(
            file::write(&reread).unwrap(),
            written,
            "write n'est pas un point fixe :\n{text:?}"
        );
    }
}

fn campaign(seed: u64, budget: Duration, max_iterations: u64) -> u64 {
    let corpus = corpus();
    let mut rng = Rng(seed | 1);
    let start = Instant::now();
    let mut n = 0;
    while n < max_iterations && start.elapsed() < budget {
        let (path, base) = &corpus[rng.below(corpus.len())];
        let input = mutate(&mut rng, base, &corpus);
        let result = std::panic::catch_unwind(|| check(path, &input));
        if let Err(panic) = result {
            let dir = std::env::temp_dir().join("uf-fuzz-crash");
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(format!("{seed}-{n}.yaml"));
            std::fs::write(&file, &input).unwrap();
            eprintln!("entrée fautive ({path}) enregistrée : {}", file.display());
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
