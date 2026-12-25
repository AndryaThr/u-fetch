//! Corpus des plans 22 et 35 : chaque fichier s'importe, et les formats
//! exportables reviennent sans perte (`format → IR → format → IR`).

mod common;

use common::{corpus, reimport};
use serde_json::Value;
use uf_convert::ir::Import;
use uf_convert::live::Live;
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
            "asyncapi" => Format::Asyncapi,
            "yaak" => Format::Yaak,
            "altair" => Format::Altair,
            "wsdl" => Format::Wsdl,
            "soapui" => Format::Soapui,
            "proto" => Format::Proto,
            "paw" => Format::Paw,
            "raml" => Format::Raml,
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

/// Les requêtes temps réel et gRPC n'ont pas d'export : le rapport le dit.
fn kept(items: &[ImportItem]) -> Vec<ImportItem> {
    items
        .iter()
        .filter(|item| !matches!(item, ImportItem::Live(_)))
        .map(|item| match item {
            ImportItem::Folder { folder, children } => ImportItem::Folder {
                folder: folder.clone(),
                children: kept(children),
            },
            other => other.clone(),
        })
        .collect()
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

/// L'export OpenAPI nomme les opérations qui n'avaient pas d'`operationId`.
fn without_new_ids(first: &[ImportItem], second: &mut [ImportItem]) {
    for pair in first.iter().zip(second) {
        match pair {
            (
                ImportItem::Folder { children, .. },
                ImportItem::Folder {
                    children: others, ..
                },
            ) => without_new_ids(children, others),
            (ImportItem::Request { request, .. }, ImportItem::Request { request: other, .. })
                if request.extra.is_empty() =>
            {
                other.extra.take("ext");
            }
            _ => {}
        }
    }
}

#[test]
fn exportable_formats_round_trip_without_loss() {
    let mut seen = Vec::new();
    for (name, _, first) in exportable() {
        seen.push(first.format);
        let (files, second) = round_trip(&name, &first, first.format);
        if first.format == Format::Asyncapi {
            // Un canal par topic : les titres et clients MQTT ne sont pas décrits.
            assert!(second.requests() > 0, "{name}");
            continue;
        }
        let mut items = second.items.clone();
        if first.format == Format::Openapi {
            without_new_ids(&first.items, &mut items);
        }
        assert_eq!(kept(&first.items), items, "{name}");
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
        let known = seen.contains(format) || *format == Format::Asyncapi2;
        assert!(known, "aucun corpus {format:?}");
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
                let dir = dir.join(to.code());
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
            if *to == Format::Asyncapi2 {
                let root = uf_convert::openapi::parse_document(&export.files[0].1).unwrap();
                let channels = root["channels"].as_object().unwrap();
                assert!(channels.keys().all(|key| !key.is_empty()), "{name}");
            }
            let again = reimport(&export).unwrap_or_else(|e| panic!("{name} → {to:?}: {e:?}"));
            let kept: usize = match to {
                // Une description n'a qu'une opération par méthode et chemin.
                Format::Openapi => export.report.imported as usize,
                Format::Asyncapi | Format::Asyncapi2 => again.requests(),
                _ => kept(&first.items).iter().map(ImportItem::requests).sum(),
            };
            assert_eq!(kept, again.requests(), "{name} → {to:?}");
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
            let export = uf_convert::export(&import, import.format).unwrap();
            assert!(!export.report.ignored.is_empty(), "{name}");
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
            // Temps réel : pas d'export, et le rapport le dit.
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
            ImportItem::Live(live) => out.push(format!("{path} {live:?}")),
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

fn live(name: &str) -> (Import, Vec<Live>) {
    let bytes = corpus().remove(name).unwrap();
    let out = uf_convert::import(&Input::new(name, bytes), &mut counter()).unwrap();
    let found = out
        .items
        .iter()
        .filter_map(|item| match item {
            ImportItem::Live(live) => Some(live.as_ref().clone()),
            _ => None,
        })
        .collect();
    (out, found)
}

/// (nom, contenu) des messages d'une requête WebSocket.
fn messages(live: &Live) -> Vec<(&str, &str)> {
    let Live::Ws(ws) = live else {
        panic!("{live:?}")
    };
    ws.messages
        .iter()
        .map(|m| {
            (
                m.name.as_deref().unwrap_or(""),
                m.content.as_deref().unwrap_or(""),
            )
        })
        .collect()
}

#[test]
fn a_captured_websocket_session_keeps_what_was_sent() {
    let (_, found) = live("har/websocket.har");
    let [Live::Ws(ws)] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert_eq!(ws.url, "ws://localhost:4010/ws/echo");
    let names: Vec<&str> = ws.headers.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["Origin"]);
    assert_eq!(
        messages(&found[0]),
        [("message-1", "{\"hello\":1}"), ("message-2", "AAEC")]
    );
    assert_eq!(ws.on_open.len(), 2);
}

#[test]
fn jetbrains_bruno_and_insomnia_live_requests_are_imported() {
    let (_, http) = live("http-file/temps-reel.http");
    assert_eq!(
        messages(&http[0]),
        [("message-1", "{\"a\": 1}"), ("message-2", "suite")]
    );
    let Live::Grpc(grpc) = &http[1] else {
        panic!("{http:?}")
    };
    assert_eq!(
        (&*grpc.url, &*grpc.service, &*grpc.method),
        ("grpc://localhost:50051", "test.Greeter", "SayHello")
    );

    let (_, bruno) = live("opencollection/temps-reel.yml");
    assert_eq!(
        messages(&bruno[0]),
        [("bonjour", "{\"a\":1}"), ("texte", "suite")]
    );
    let Live::Grpc(grpc) = &bruno[1] else {
        panic!("{bruno:?}")
    };
    assert_eq!(grpc.messages, ["{\"name\":\"a\"}", "{\"name\":\"b\"}"]);
    assert_eq!(grpc.proto.as_deref(), Some("protos/greeter.proto"));

    let (import, insomnia) = live("insomnia/temps-reel.json");
    assert_eq!(messages(&insomnia[0]), [("bonjour", "{\"a\":1}")]);
    let Live::Sio(sio) = &insomnia[1] else {
        panic!("{insomnia:?}")
    };
    assert_eq!(sio.emits[0].args.len(), 2);
    assert!(sio.emits[0].ack);
    let options = sio.socketio.as_ref().unwrap();
    assert_eq!(options.path.as_deref(), Some("/sio4"));
    assert_eq!(options.listen, ["state"]);
    let Live::Grpc(grpc) = &insomnia[2] else {
        panic!("{insomnia:?}")
    };
    assert_eq!(grpc.proto.as_deref(), Some("protos/greeter.proto"));
    assert_eq!(import.files[0].0, "protos/greeter.proto");
    assert!(
        import.report.ignored.is_empty(),
        "{:?}",
        import.report.ignored
    );
}

#[test]
fn asyncapi_channels_become_requests() {
    let (import, v2) = live("asyncapi/chat-v2.yaml");
    let Live::Ws(ws) = &v2[0] else {
        panic!("{v2:?}")
    };
    assert_eq!(ws.url, "{{wsUrl}}/rooms/{{room}}");
    assert_eq!(ws.params[0].name, "lang");
    let sent: Vec<&str> = messages(&v2[0]).iter().map(|m| m.0).collect();
    assert_eq!(sent, ["say", "leave"]);
    assert!(messages(&v2[0])[0].1.contains("bonjour"));
    let variables: Vec<_> = import
        .root
        .variables
        .iter()
        .map(|v| (v.name.as_str(), v.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        variables,
        [("room", "general"), ("wsUrl", "ws://localhost:4010/ws")]
    );
    // Le serveur Kafka est dit, pas oublié.
    assert_eq!(import.report.ignored[0].args["type"], "kafka");
    assert_eq!(import.files[0].0, "specs/chat.yaml");

    let (_, v3) = live("asyncapi/capteurs-v3.json");
    let mqtt = v3
        .iter()
        .find_map(|l| match l {
            Live::Mqtt(m) => Some(m),
            _ => None,
        })
        .unwrap();
    assert_eq!(mqtt.subscriptions.len(), 1);
    assert_eq!(mqtt.subscriptions[0].topic, "capteurs/+/mesure");
    assert_eq!(mqtt.publishes[0].topic, "capteurs/{{id}}/ordre");
    assert_eq!(mqtt.publishes[0].payload.as_deref(), Some("stop"));
    let sse = v3
        .iter()
        .find_map(|l| match l {
            Live::Sse(s) => Some(s),
            _ => None,
        })
        .unwrap();
    assert_eq!(sse.url, "{{baseUrl}}/capteurs/{{id}}/mesure");
}

#[test]
fn yaak_workspaces_are_imported() {
    let (import, found) = live("yaak/espace.json");
    assert_eq!(import.name, "Boutique");
    assert_eq!(import.requests(), 4);
    assert_eq!(messages(&found[0]), [("message-1", "{\"a\":1}")]);
    let Live::Grpc(grpc) = &found[1] else {
        panic!("{found:?}")
    };
    assert_eq!(grpc.service, "test.Greeter");
    let ImportItem::Folder { children, .. } = &import.items[0] else {
        panic!("{:?}", import.items[0])
    };
    let ImportItem::Request { request, .. } = &children[0] else {
        panic!("{children:?}")
    };
    assert_eq!(request.url, "{{base}}/products/:id?dry=1");
    assert_eq!(request.path_params[0].name, "id");
    assert_eq!(request.headers[0].value.as_deref(), Some("{{$guid}}"));
    assert_eq!(
        request.auth,
        Some(AuthConfig::Bearer {
            token: "{{token}}".into(),
            prefix: None
        })
    );
    // `token` a un nom de secret : sa valeur part au trousseau.
    assert_eq!(import.secrets.len(), 1);
}

#[test]
fn altair_collections_are_imported() {
    let bytes = corpus().remove("altair/boutique.agx").unwrap();
    let import = uf_convert::import(&Input::new("boutique.agx", bytes), &mut counter()).unwrap();
    assert_eq!((import.name.as_str(), import.requests()), ("Boutique", 3));
    let ImportItem::Graphql(first) = &import.items[0] else {
        panic!("{:?}", import.items[0])
    };
    assert_eq!(first.operation_name.as_deref(), Some("Produits"));
    let headers: Vec<_> = first
        .headers
        .iter()
        .map(|h| (h.name.as_str(), h.enabled))
        .collect();
    assert_eq!(headers, [("X-Team", true), ("X-Off", false)]);
    assert!(matches!(&first.auth, Some(AuthConfig::Bearer { token, .. }) if token == "{{token}}"));
    assert_eq!(import.report.ignored[0].code, "altair-scripts");
    let ImportItem::Folder { children, .. } = &import.items[2] else {
        panic!("{:?}", import.items[2])
    };
    let ImportItem::Graphql(ticks) = &children[0] else {
        panic!("{children:?}")
    };
    assert_eq!(ticks.transport, uf_model::collection::GraphqlTransport::Ws);
    assert_eq!(ticks.url, "{{wsUrl}}/graphql");
    assert!(ticks.graphql.connection_init.is_some());
}

/// Un projet composite, réparti en dossiers, s'importe comme le projet en un fichier.
#[test]
fn composite_soapui_projects_are_assembled_in_order() {
    let con = "xmlns:con=\"http://eviware.com/soapui/config\"";
    let step = |name: &str| {
        format!(
            "<con:testStep type=\"request\" name=\"{name}\"><con:config><con:interface>I</con:interface><con:operation>Op</con:operation><con:request name=\"{name}\"><con:endpoint>http://h/</con:endpoint><con:request>&lt;e/></con:request></con:request></con:config></con:testStep>"
        )
    };
    let mut input = Input::new(
        "settings.xml",
        format!("<con:soapui-project name=\"P\" compositeProjectFormat=\"1.3\" {con}/>"),
    );
    for (path, text) in [
        ("element.order", "I\nS".to_owned()),
        (
            "I/settings.xml",
            format!(
                "<con:interface name=\"I\" soapVersion=\"1_2\" {con}><con:endpoints><con:endpoint>http://h/</con:endpoint></con:endpoints></con:interface>"
            ),
        ),
        (
            "I/Op.xml",
            format!(
                "<con:operation name=\"Op\" action=\"urn:op\" {con}><con:call name=\"R\"><con:request>&lt;e/></con:request></con:call></con:operation>"
            ),
        ),
        (
            "S/settings.xml",
            format!("<con:testSuite name=\"S\" {con}/>"),
        ),
        ("S/element.order", "B.xml\nA.xml".to_owned()),
        (
            "S/A.xml",
            format!(
                "<con:testCase name=\"A\" {con}>{}</con:testCase>",
                step("a")
            ),
        ),
        (
            "S/B.xml",
            format!(
                "<con:testCase name=\"B\" {con}>{}</con:testCase>",
                step("b")
            ),
        ),
        ("reports/settings.xml", "<x/>".to_owned()),
    ] {
        input.files.insert(path.to_owned(), text.into_bytes());
    }
    let out = uf_convert::import(&input, &mut counter()).unwrap();
    assert_eq!(out.name, "P");
    assert_eq!(out.requests(), 1);
    let names: Vec<&str> = out.automations.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["S - B", "S - A"]);
    let request = &out.automations[0].steps[0].soap.as_ref().unwrap().0;
    assert_eq!(request.action.as_deref(), Some("urn:op"));
}

/// 5 000 requêtes sur 10 niveaux de dossiers, noms en plusieurs écritures : rien ne se
/// perd, ni à l'import, ni à l'aller-retour.
#[test]
fn a_huge_and_deep_collection_round_trips() {
    use serde_json::{Value, json};
    const NAMES: [&str; 5] = ["Été", "日本語", "مرحبا", "👩‍🚀 équipe", "a/b\\c: \"d\""];
    fn level(depth: usize) -> Value {
        let mut items: Vec<Value> = (0..500)
            .map(|i| {
                json!({ "name": format!("{} {depth}-{i}", NAMES[i % 5]), "request": {
                    "method": "POST", "url": format!("https://a.test/{depth}/{i}?q=é"),
                    "body": { "mode": "raw", "raw": format!("{} \u{1}\t{i}", NAMES[i % 5]) } } })
            })
            .collect();
        if depth < 10 {
            items.push(json!({ "name": NAMES[depth % 5], "item": level(depth + 1) }));
        }
        Value::Array(items)
    }
    let source = json!({
        "info": { "name": "Énorme",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
        "item": level(1),
    });
    let input = Input::new("enorme.json", source.to_string());
    let first = uf_convert::import(&input, &mut counter()).unwrap();
    assert_eq!(first.requests(), 5_000);
    let (_, second) = round_trip("enorme.json", &first, Format::Postman);
    assert!(first.items == second.items);
}
