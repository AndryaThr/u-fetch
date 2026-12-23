//! WSDL réels (voir `corpus/SOURCES.md`) : chaque opération donne une enveloppe
//! valide contre ses schémas.

use std::path::{Path, PathBuf};

use uf_soap::wsdl::{self, Wsdl};
use uf_soap::{envelope, xml};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

fn load(name: &str) -> Wsdl {
    let dir = corpus();
    wsdl::parse(name, &|location| {
        std::fs::read(dir.join(location))
            .ok()
            .map(|bytes| xml::decode(&bytes))
    })
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn every_operation_generates_a_valid_envelope() {
    let mut names: Vec<String> = std::fs::read_dir(corpus())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".wsdl"))
        .collect();
    names.sort();
    let mut problems = Vec::new();
    let mut total = 0;
    for name in &names {
        let wsdl = load(name);
        let mut count = 0;
        for port in wsdl.services.iter().flat_map(|s| &s.ports) {
            for operation in &port.operations {
                count += 1;
                for optional in [false, true] {
                    let text = envelope::generate(&wsdl, port.version, operation, optional);
                    // Pour une comparaison avec un autre validateur.
                    if let Ok(dir) = std::env::var("UF_SOAP_DUMP") {
                        let file =
                            format!("{name}__{}__{}__{optional}.xml", port.name, operation.name);
                        std::fs::write(Path::new(&dir).join(file), &text).unwrap();
                    }
                    let issues = envelope::validate(&wsdl, port.version, operation, &text)
                        .unwrap_or_else(|e| panic!("{name} {}: {e}\n{text}", operation.name));
                    for issue in issues.iter().take(2) {
                        let (line, _) = xml::position(&text, issue.offset);
                        problems.push(format!(
                            "{name} {} optional={optional} l.{line} <{}> {} {:?}",
                            operation.name, issue.element, issue.code, issue.args
                        ));
                    }
                }
            }
        }
        assert!(count > 0, "{name}: aucune opération");
        println!("{name}: {count} opérations, manquants {:?}", wsdl.missing);
        total += count;
    }
    assert!(
        problems.is_empty(),
        "{} écarts\n{}",
        problems.len(),
        problems[..problems.len().min(40)].join("\n")
    );
    assert!(names.len() >= 20, "{} WSDL", names.len());
    assert!(total > 150, "{total} opérations");
}
