//! Corpus du plan 22 : chaque fichier s'importe, et les formats exportables
//! reviennent sans perte (`format → IR → format → IR`).

mod common;

use common::corpus;
use uf_convert::{Format, Input, postman};

fn counter() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id{n}")
    }
}

#[test]
fn every_corpus_file_imports_with_its_format() {
    for (name, bytes) in corpus() {
        let input = Input::new(name.clone(), bytes);
        let expected = match name.split('/').next().unwrap() {
            "postman" if name.contains("environment") => Format::PostmanEnvironment,
            "postman" => Format::Postman,
            "insomnia" => Format::Insomnia,
            "openapi" => Format::Openapi,
            "har" => Format::Har,
            "curl" => Format::Curl,
            "graphql" => Format::GraphqlSchema,
            other => panic!("dossier inconnu {other}"),
        };
        assert_eq!(uf_convert::detect(&input), Some(expected), "{name}");
        let out =
            uf_convert::import(&input, &mut counter()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(
            out.requests() > 0 || !out.environments.is_empty() || !out.files.is_empty(),
            "{name} : rien d'importé"
        );
    }
}

#[test]
fn postman_round_trips_without_loss() {
    for (name, bytes) in corpus()
        .into_iter()
        .filter(|(n, _)| n.ends_with(".postman_collection.json"))
    {
        let first = uf_convert::import(&Input::new(name.clone(), bytes), &mut counter()).unwrap();
        let exported = postman::export(&first);
        let second =
            uf_convert::import(&Input::new(name.clone(), exported.as_str()), &mut counter())
                .unwrap();
        assert_eq!(first.items, second.items, "{name}");
        assert_eq!(first.root, second.root, "{name}");
        assert_eq!(first.name, second.name, "{name}");
        // Point fixe : réexporter l'import de l'export donne le même texte.
        assert_eq!(postman::export(&second), exported, "{name}");
    }
}
