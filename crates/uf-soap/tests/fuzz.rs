//! Fuzzing par mutation des lecteurs XML, XSD et WSDL (plan 46), comme les autres
//! crates : `cargo test` lance une courte campagne déterministe, `cargo xtask fuzz`
//! une longue (`UF_FUZZ_SECONDS`, rejouable avec `UF_FUZZ_SEED`).

use std::path::Path;
use std::time::{Duration, Instant};

use uf_soap::{complete, envelope, mtom, wsdl, xml, xpath};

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

const FRAGMENTS: &[&str] = &[
    "<",
    ">",
    "/>",
    "&",
    "&#x0;",
    "&#xD800;",
    "]]>",
    "<![CDATA[",
    "<!DOCTYPE a [<!ENTITY b \"c\">]>",
    "xmlns=\"\"",
    " maxOccurs=\"4294967295\"",
    " minOccurs=\"4000000\"",
    " type=\"xsd:anyType\"",
    "é",
    "\0",
];

/// Morceaux entre guillemets : les échanger change le schéma sans casser le XML.
fn quoted(text: &str) -> Vec<(usize, usize)> {
    let marks: Vec<usize> = text.match_indices('"').map(|(at, _)| at).collect();
    marks
        .as_chunks()
        .0
        .iter()
        .map(|[from, to]| (from + 1, *to))
        .collect()
}

fn mutate(rng: &mut Rng, text: &str) -> String {
    let mut out = text.to_owned();
    for _ in 0..1 + rng.below(6) {
        let places = quoted(&out);
        if rng.below(4) > 0 && places.len() > 1 {
            let (from, to) = (
                places[rng.below(places.len())],
                places[rng.below(places.len())],
            );
            let value = out[from.0..from.1].to_owned();
            out.replace_range(to.0..to.1, &value);
        } else {
            let mut at = rng.below(out.len() + 1);
            while !out.is_char_boundary(at) {
                at -= 1;
            }
            out.insert_str(at, FRAGMENTS[rng.below(FRAGMENTS.len())]);
        }
    }
    out
}

fn check(text: &str) {
    let _ = xpath::evaluate("//*[1]", text, &[]);
    let _ = envelope::fault(text);
    let _ = mtom::envelope("multipart/related; boundary=\"x\"", text.as_bytes());
    let Ok(found) = wsdl::parse("a.wsdl", &|location| {
        (location == "a.wsdl").then(|| text.to_owned())
    }) else {
        return;
    };
    for port in found.services.iter().flat_map(|s| &s.ports) {
        for operation in port.operations.iter().take(3) {
            let envelope = envelope::generate(&found, port.version, operation, true);
            xml::parse(&envelope).map(drop).unwrap_or_else(|e| {
                // Un nom de schéma illisible reste illisible dans l'enveloppe.
                assert!(e.code.starts_with("xml-"), "{e}");
            });
            let _ = envelope::validate(&found, port.version, operation, &envelope);
            let _ = complete::hints(&found, port.version, operation);
        }
    }
}

fn campaign(seed: u64, budget: Duration, max_iterations: u64) -> u64 {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut corpus: Vec<(String, String)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.metadata().unwrap().len() < 40_000)
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "wsdl"))
        .map(|entry| {
            (
                entry.file_name().into_string().unwrap(),
                xml::decode(&std::fs::read(entry.path()).unwrap()),
            )
        })
        .collect();
    corpus.sort();
    let mut rng = Rng(seed | 1);
    let start = Instant::now();
    let mut n = 0;
    while n < max_iterations && start.elapsed() < budget {
        let (name, base) = &corpus[rng.below(corpus.len())];
        let input = mutate(&mut rng, base);
        let begun = Instant::now();
        let outcome = std::panic::catch_unwind(|| check(&input));
        let slow = begun.elapsed() > Duration::from_secs(5);
        if outcome.is_err() || slow {
            let dir = std::env::temp_dir().join("uf-fuzz-crash");
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(format!("soap-{seed}-{n}"));
            std::fs::write(&file, &input).unwrap();
            panic!(
                "entrée fautive ({name}, lente : {slow}) : {}",
                file.display()
            );
        }
        n += 1;
    }
    n
}

#[test]
fn short_deterministic_campaign() {
    campaign(0x5eed, Duration::from_secs(20), 1_000);
}

#[test]
#[ignore = "campagne longue : cargo xtask fuzz"]
fn long_campaign() {
    let read = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<u64>().ok());
    let seconds = read("UF_FUZZ_SECONDS").unwrap_or(60);
    let seed = read("UF_FUZZ_SEED").unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
    });
    eprintln!("fuzz : graine {seed} (UF_FUZZ_SEED={seed} pour rejouer), {seconds} s");
    let n = campaign(seed, Duration::from_secs(seconds), u64::MAX);
    eprintln!("fuzz : {n} entrées, aucune panique");
}
