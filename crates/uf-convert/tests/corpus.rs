//! Corpus des plans 22 et 35 : chaque fichier s'importe, et les formats
//! exportables reviennent sans perte (`format → IR → format → IR`).

mod common;

use common::{corpus, reimport};
use serde_json::Value;
use uf_convert::ir::Import;
use uf_convert::{EXPORTS, Format, ImportItem, Input};
use uf_model::collection::AuthConfig;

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
            "postman-dump" => Format::PostmanDump,
            "insomnia" => Format::Insomnia,
            "insomnia-v5" => Format::InsomniaV5,
            "opencollection" => Format::Opencollection,
            "hoppscotch" => Format::Hoppscotch,
            "thunder-client" => Format::Thunder,
            "httpie" => Format::Httpie,
            "http-file" => Format::HttpFile,
            "openapi" => Format::Openapi,
            "har" => Format::Har,
            "curl" => Format::Curl,
            "graphql" => Format::GraphqlSchema,
            other => panic!("dossier inconnu {other}"),
        };
        assert_eq!(uf_convert::detect(&input), Some(expected), "{name}");
        let all = uf_convert::import_all(&input, &mut counter())
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        for out in all {
            assert!(
                out.requests() > 0 || !out.environments.is_empty() || !out.files.is_empty(),
                "{name} : rien d'importé"
            );
        }
    }
}

/// Exporte puis relit au même format.
fn round_trip(name: &str, first: &Import, to: Format) -> (Vec<(String, String)>, Import) {
    let export = uf_convert::export(first, to).unwrap();
    let second = reimport(&export).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    (export.files, second)
}

/// Le corpus de chaque format exportable, avec les fichiers qui l'accompagnent.
fn exportable() -> Vec<(String, Vec<u8>, Import)> {
    corpus()
        .into_iter()
        .filter_map(|(name, bytes)| {
            let mut input = Input::new(name.clone(), bytes.clone());
            if name.ends_with(".http") {
                for (other, bytes) in corpus() {
                    if let Some(file) = other.strip_prefix("http-file/") {
                        input.files.insert(file.to_owned(), bytes);
                    }
                }
            }
            let format = uf_convert::detect(&input)?;
            EXPORTS.contains(&format).then(|| {
                (
                    name,
                    bytes,
                    uf_convert::import(&input, &mut counter()).unwrap(),
                )
            })
        })
        .collect()
}

#[test]
fn exportable_formats_round_trip_without_loss() {
    let mut seen = Vec::new();
    for (name, _, first) in exportable() {
        seen.push(first.format);
        let (files, second) = round_trip(&name, &first, first.format);
        assert_eq!(first.items, second.items, "{name}");
        assert_eq!(first.root, second.root, "{name}");
        if first.requests() > 0 {
            assert_eq!(first.name, second.name, "{name}");
        }
        assert_eq!(environments(&first), environments(&second), "{name}");
        if first.requests() == 0 {
            continue;
        }
        // Point fixe : réexporter l'import de l'export donne le même texte.
        let (again, _) = round_trip(&name, &second, first.format);
        assert_eq!(files, again, "{name}");
    }
    for format in EXPORTS {
        assert!(seen.contains(format), "aucun corpus {format:?}");
    }
}

fn environments(import: &Import) -> Vec<(String, Vec<uf_model::collection::Variable>)> {
    import
        .environments
        .iter()
        .map(|e| (e.name.clone(), e.variables.clone()))
        .collect()
}

/// Feuilles `chemin = valeur` d'un document. Les tableaux d'objets nommés sont
/// repérés par nom : un format peut ranger dossiers et requêtes autrement.
fn leaves(value: &Value, path: &str, out: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                leaves(value, &format!("{path}.{key}"), out);
            }
        }
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                let name = ["name", "key", "_ref_id"]
                    .iter()
                    .find_map(|k| item.get(k).and_then(Value::as_str))
                    .map_or_else(|| at.to_string(), str::to_owned);
                leaves(item, &format!("{path}[{name}]"), out);
            }
        }
        Value::Null => {}
        Value::String(s) => out.push((path.to_owned(), s.clone())),
        other => out.push((path.to_owned(), other.to_string())),
    }
}

/// `UF_EXPORT_DIR` : garde les fichiers, pour les valider contre les schémas
/// publiés des autres outils.
///
/// Chaque collection s'écrit dans tous les formats et s'y relit : même nombre de
/// requêtes, aucune panique.
#[test]
fn every_collection_exports_to_every_format() {
    for (name, _, first) in exportable() {
        for to in EXPORTS {
            let export = uf_convert::export(&first, *to).unwrap();
            if let Ok(dir) = std::env::var("UF_EXPORT_DIR") {
                let dir = std::path::Path::new(&dir).join(name.replace(['/', '.'], "_"));
                std::fs::create_dir_all(&dir).unwrap();
                for (file, text) in &export.files {
                    std::fs::write(dir.join(file), text).unwrap();
                    if file.ends_with(".yml") {
                        let value = uf_convert::openapi::parse_document(text).unwrap();
                        let path = dir.join(format!("{file}.json"));
                        std::fs::write(path, value.to_string()).unwrap();
                    }
                }
                std::fs::write(
                    dir.join(format!("{}.txt", to.code())),
                    format!("{:#?}", export.report),
                )
                .unwrap();
            }
            let again = reimport(&export).unwrap_or_else(|e| panic!("{name} → {to:?}: {e:?}"));
            assert_eq!(first.requests(), again.requests(), "{name} → {to:?}");
        }
    }
}

/// Rien de la source ne manque dans le fichier réécrit.
#[test]
fn exports_give_back_every_value_of_the_source() {
    let parse = |text: &str| -> Value {
        serde_json::from_str(text)
            .ok()
            .or_else(|| uf_convert::openapi::parse_document(text).ok())
            .unwrap()
    };
    for (name, bytes, import) in exportable() {
        // Versions actuelles seulement : une ancienne est réécrite au goût du jour.
        let current = [
            "auth.postman_collection.json",
            "catalogue.postman_collection.json",
            "opencollection/catalogue.yml",
            "insomnia-v5/catalogue.yaml",
            "hoppscotch/catalogue.json",
            "httpie/espace.json",
        ];
        if !current.iter().any(|c| name.ends_with(c)) {
            continue;
        }
        if name.starts_with("insomnia-v5") {
            assert!(!import.report.ignored.is_empty(), "{name}");
        }
        let (files, _) = round_trip(&name, &import, import.format);
        let mut before = Vec::new();
        let mut after = Vec::new();
        leaves(&parse(&String::from_utf8(bytes).unwrap()), "", &mut before);
        leaves(&parse(&files[0].1), "", &mut after);
        let missing: Vec<_> = before
            .into_iter()
            // Couleur par défaut et origine du fichier : sans effet.
            .filter(|leaf| !leaf.0.starts_with(".meta.") || !name.starts_with("httpie"))
            // L'ordre est vérifié par l'aller-retour ; sa clé est réécrite.
            .filter(|leaf| !leaf.0.ends_with(".sortKey"))
            // Insomnia : identifiants et dates internes des environnements, pot vide.
            .filter(|leaf| {
                !(leaf.0.starts_with(".environments") && leaf.0.contains(".meta.")
                    || leaf.0 == ".environments.name"
                    || leaf.0.starts_with(".cookieJar"))
            })
            // Temps réel : plan 41. Laissé de côté, et dit au rapport.
            .filter(|leaf| !leaf.0.contains("[Socket]"))
            .filter(|leaf| leaf.0 != ".entry.environments[Defaults].color")
            // Cette URL cite un paramètre que sa propre liste désactive : il en sort,
            // comme à l'envoi par Postman (vérifié avec Newman).
            .filter(|leaf| leaf.1 != "{{baseUrl}}/users?page=1&limit=")
            .filter(|leaf| {
                // Postman : `url` en texte devient l'objet équivalent.
                let raw = (format!("{}.raw", leaf.0), leaf.1.clone());
                !leaf.1.is_empty() && !after.contains(leaf) && !after.contains(&raw)
            })
            .collect();
        assert!(missing.is_empty(), "{name} : {missing:#?}\n{}", files[0].1);
    }
}

/// Auth qui s'applique vraiment (l'ordre des champs ne compte pas).
fn effective(own: Option<&AuthConfig>, above: &str) -> String {
    match own {
        None | Some(AuthConfig::Inherit) => above.to_owned(),
        Some(AuthConfig::None) => String::new(),
        Some(auth) => match uf_model::record::ToNode::to_node(auth) {
            uf_model::node::Node::Map(mut map) => {
                map.0.sort_by(|a, b| a.0.cmp(&b.0));
                format!("{map:?}")
            }
            other => format!("{other:?}"),
        },
    }
}

fn requests(items: &[ImportItem], path: &str, auth: &str, out: &mut Vec<String>) {
    for item in items {
        let path = format!("{path}/{}", item.name());
        match item {
            ImportItem::Folder { folder, children } => {
                out.push(format!("{path} {:?}", folder.docs));
                let auth = effective(folder.auth.as_ref(), auth);
                requests(children, &path, &auth, out);
            }
            ImportItem::Request { request, examples } => {
                out.push(format!(
                    "{path} {} {} {:?} {:?} {} {:?}",
                    request.method,
                    request.url,
                    request
                        .headers
                        .iter()
                        .map(|h| (&h.name, &h.value, h.enabled))
                        .collect::<Vec<_>>(),
                    request
                        .body
                        .as_ref()
                        .map(|b| (b.kind, &b.content, &b.src, &b.fields)),
                    effective(request.auth.as_ref(), auth),
                    examples
                        .iter()
                        .map(|e| (&e.name, e.response.status, &e.response.body))
                        .collect::<Vec<_>>(),
                ));
            }
            ImportItem::Graphql(gql) => out.push(format!(
                "{path} {} {:?} {:?} {}",
                gql.url,
                gql.graphql.query,
                gql.graphql.variables,
                effective(gql.auth.as_ref(), auth)
            )),
            ImportItem::Soap(soap) => {
                out.push(format!(
                    "{path} {} {:?} {}",
                    soap.url, soap.action, soap.envelope
                ));
            }
        }
    }
}

/// Critère du plan 35 : Postman v2.1 → Bruno → u-fetch.
#[test]
fn postman_to_bruno_keeps_requests_auth_variables_and_examples() {
    for name in ["catalogue", "auth", "scripts"] {
        let file = format!("postman/{name}.postman_collection.json");
        let bytes = corpus().remove(&file).unwrap();
        let first = uf_convert::import(&Input::new(file, bytes), &mut counter()).unwrap();
        let export = uf_convert::export(&first, Format::Opencollection).unwrap();
        let second = reimport(&export).unwrap();
        let (mut before, mut after) = (Vec::new(), Vec::new());
        requests(
            &first.items,
            "",
            &effective(first.root.auth.as_ref(), ""),
            &mut before,
        );
        requests(
            &second.items,
            "",
            &effective(second.root.auth.as_ref(), ""),
            &mut after,
        );
        if name == "auth" {
            // Types que Bruno n'a pas : signalés, jamais perdus en silence.
            let lost: Vec<&str> = export
                .report
                .ignored
                .iter()
                .filter(|n| n.code == "lost-auth")
                .map(|n| n.location.as_str())
                .collect();
            assert_eq!(lost, ["/Hawk", "/JWT", "/Coffre"]);
            let known = |l: &String| !lost.iter().any(|name| l.starts_with(&format!("{name} ")));
            before.retain(known);
            after.retain(known);
        }
        assert_eq!(before, after, "{name}");
        assert_eq!(first.root.variables, second.root.variables, "{name}");
        if name == "scripts" {
            let codes: Vec<&str> = export
                .report
                .approximations
                .iter()
                .filter(|n| n.code == "script-untranslated")
                .map(|n| n.args["code"].as_str())
                .collect();
            assert_eq!(codes, ["pm.visualizer.set"]);
        }
    }
}
