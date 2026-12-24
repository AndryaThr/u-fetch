//! Spécifications (plan 53) : export et mise à jour OpenAPI, export AsyncAPI.

mod common;

use std::collections::BTreeMap;

use common::{corpus, reimport};
use serde_json::{Value, json};
use uf_convert::live::Live;
use uf_convert::openapi::{self, check::check};
use uf_convert::{Format, Import, ImportItem, Input};
use uf_model::collection::{AuthConfig, KeyValue, Request, Scripts};
use uf_model::node::Map;

fn read(name: &str, bytes: &[u8]) -> Import {
    let mut n = 0;
    let mut ids = || {
        n += 1;
        format!("id{n}")
    };
    uf_convert::import(&Input::new(name, bytes), &mut ids).unwrap()
}

fn errors(text: &str) -> Vec<String> {
    use uf_model::collection::LintLevel;
    let found = check(text, &|_| None, &|_| false);
    let grave = found.diagnostics.into_iter();
    grave
        .filter(|d| d.level == LintLevel::Error)
        .map(|d| format!("{} {} {:?}", d.pointer, d.code, d.args))
        .collect()
}

fn first(items: &mut [ImportItem], wanted: &str) -> Option<Request> {
    let mut found = None;
    edit(items, wanted, &mut |r| found = Some(r.clone()));
    found
}

fn edit(items: &mut [ImportItem], wanted: &str, change: &mut dyn FnMut(&mut Request)) {
    for item in items {
        match item {
            ImportItem::Folder { children, .. } => edit(children, wanted, change),
            ImportItem::Request { request, .. } if request.name == wanted => change(request),
            _ => {}
        }
    }
}

/// Toute collection du corpus donne un document valide.
#[test]
fn every_export_is_a_valid_document() {
    for (name, bytes) in corpus() {
        let Ok(import) = std::panic::catch_unwind(|| read(&name, &bytes)) else {
            continue; // export de compte : plusieurs collections
        };
        for format in [Format::Openapi, Format::Asyncapi, Format::Asyncapi2] {
            let export = uf_convert::export(&import, format).unwrap();
            assert_eq!(errors(&export.files[0].1), [""; 0], "{name} {format:?}");
        }
    }
}

const SPEC: &str = "\
# Contrat de la boutique
openapi: 3.1.0
info:
  title: Boutique
  version: 1.10
  x-owner: equipe
paths:
  /products/{id}:
    parameters:
      - $ref: '#/components/parameters/Id'
    get:
      operationId: getProduct
      summary: Un produit
      tags: [products]
      x-limit: 5
      parameters:
        - { name: lang, in: query, description: Langue, schema: { type: string, enum: [fr, en] } }
      responses:
        '200': { description: OK, content: { application/json: { schema: { $ref: '#/components/schemas/Product' } } } }
  /products:
    post:
      summary: Créer
      requestBody:
        content:
          application/json:
            schema: { $ref: '#/components/schemas/Product' }
      responses:
        '201': { description: Créé }
components:
  parameters:
    Id: { name: id, in: path, required: true, schema: { type: integer, example: 7 } }
  schemas:
    Product:
      type: object
      properties: { name: { type: string, example: Vis } }
";

fn updated(import: &Import) -> (Value, String) {
    let old = openapi::parse_document(SPEC).unwrap();
    let (value, _) = openapi::update(Some(&old), &BTreeMap::new(), import);
    let text = openapi::write_like(&value, SPEC);
    (value, text)
}

#[test]
fn an_unchanged_collection_leaves_the_spec_as_it_is() {
    let import = read("s.yaml", SPEC.as_bytes());
    let (value, text) = updated(&import);
    assert_eq!(value, openapi::parse_document(SPEC).unwrap());
    assert!(text.starts_with("# Contrat de la boutique\nopenapi: 3.1.0\n"));
    assert!(text.contains("version: 1.10\n"), "{text}");
}

#[test]
fn edits_reach_the_spec_and_keep_the_rest() {
    let mut import = read("s.yaml", SPEC.as_bytes());
    let mut added = first(&mut import.items, "Créer").unwrap();
    edit(&mut import.items, "Un produit", &mut |request| {
        request.params[0].value = Some("en".into());
        request.headers.push(uf_convert::ir::kv("X-Trace", "t1"));
        request.auth = Some(AuthConfig::Bearer {
            token: "secret-en-clair".into(),
            prefix: None,
        });
    });
    edit(&mut import.items, "Créer", &mut |request| {
        request.body.as_mut().unwrap().content = Some("{\"name\": \"Clou\"}".into());
    });
    added.name = "Supprimer un produit".into();
    added.method = "DELETE".into();
    added.url = "{{baseUrl}}/products/:id".into();
    added.body = None;
    added.headers.clear();
    added.path_params = vec![uf_convert::ir::kv("id", "3")];
    added.extra = Map::new();
    import.items.push(ImportItem::Request {
        request: added,
        examples: Vec::new(),
    });
    let (value, text) = updated(&import);
    assert_eq!(errors(&text), [""; 0]);
    let get = &value["paths"]["/products/{id}"]["get"];
    assert_eq!(get["x-limit"], 5);
    assert_eq!(get["parameters"][0]["example"], "en");
    assert_eq!(get["parameters"][0]["schema"]["enum"], json!(["fr", "en"]));
    let trace = get["parameters"].as_array().unwrap().iter();
    assert!(trace.clone().any(|p| p["name"] == "X-Trace"));
    assert_eq!(get["security"], json!([{ "bearerAuth": [] }]));
    assert!(!text.contains("secret-en-clair"));
    assert!(get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"].is_string());
    let media = &value["paths"]["/products"]["post"]["requestBody"]["content"]["application/json"];
    assert_eq!(media["example"], json!({ "name": "Clou" }));
    assert_eq!(media["schema"]["$ref"], "#/components/schemas/Product");
    assert!(
        value["paths"]["/products"]["post"]
            .get("operationId")
            .is_none()
    );
    let new = &value["paths"]["/products/{id}"]["delete"];
    assert_eq!(new["operationId"], "supprimerUnProduit");
    // Une seconde écriture ne change plus rien.
    let again = read("s.yaml", text.as_bytes());
    let old = openapi::parse_document(&text).unwrap();
    let (twice, _) = openapi::update(Some(&old), &BTreeMap::new(), &again);
    assert_eq!(twice, old);
}

#[test]
fn what_openapi_cannot_say_is_reported() {
    let mut import = read(
        "c.sh",
        b"curl https://x.test/a?b=1 -H 'X-A: 1' -d '{\"a\":1}'",
    );
    let ImportItem::Request { request, .. } = &mut import.items[0] else {
        panic!("requête attendue");
    };
    request.scripts = Some(Scripts {
        pre_request: Some("1".into()),
        post_response: None,
        dialect: None,
        extra: Map::new(),
    });
    request.headers.push(KeyValue {
        enabled: false,
        ..uf_convert::ir::kv("X-Off", "1")
    });
    let mut twin = import.items[0].clone();
    if let ImportItem::Request { request, .. } = &mut twin {
        request.name = "Jumelle".into();
    }
    import.items.push(twin);
    let export = uf_convert::export(&import, Format::Openapi).unwrap();
    let codes: Vec<&str> = export.report.ignored.iter().map(|n| &*n.code).collect();
    for code in ["lost-scripts", "lost-disabled", "duplicate-operation"] {
        assert!(codes.contains(&code), "{code} : {codes:?}");
    }
}

#[test]
fn realtime_requests_round_trip_through_asyncapi() {
    let source = r##"{ "asyncapi": "3.0.0", "info": { "title": "Direct", "version": "1" },
      "servers": {
        "ws": { "host": "a.test", "pathname": "/v1", "protocol": "wss" },
        "sio": { "host": "b.test", "protocol": "socket.io" } },
      "channels": {
        "salon": { "address": "/salon/{id}", "title": "Salon", "servers": [ { "$ref": "#/servers/ws" } ],
          "parameters": { "id": { "default": "7" } },
          "bindings": { "ws": { "query": { "type": "object", "properties": { "lang": { "type": "string", "default": "fr" } } } } },
          "messages": { "dire": { "name": "dire", "examples": [ { "payload": { "texte": "salut" } } ] } } },
        "jeu": { "address": "/jeu", "title": "Jeu", "servers": [ { "$ref": "#/servers/sio" } ],
          "messages": { "coup": { "name": "coup", "examples": [ { "payload": ["e4", 2] } ] }, "etat": { "name": "etat" } } } },
      "operations": {
        "a": { "action": "receive", "channel": { "$ref": "#/channels/salon" } },
        "b": { "action": "receive", "channel": { "$ref": "#/channels/jeu" }, "messages": [ { "$ref": "#/channels/jeu/messages/coup" } ] },
        "c": { "action": "send", "channel": { "$ref": "#/channels/jeu" }, "messages": [ { "$ref": "#/channels/jeu/messages/etat" } ] } } }"##;
    let import = read("d.json", source.as_bytes());
    assert_eq!(import.requests(), 2);
    for format in [Format::Asyncapi, Format::Asyncapi2] {
        let export = uf_convert::export(&import, format).unwrap();
        assert!(export.report.ignored.is_empty(), "{:?}", export.report);
        let again = reimport(&export).unwrap();
        let shown = |import: &Import| -> Vec<String> {
            let live = import.items.iter().map(|item| match item {
                ImportItem::Live(live) => match live.as_ref() {
                    Live::Ws(r) => format!("{} {:?} {:?}", r.url, r.params, r.messages),
                    Live::Sio(r) => format!("{} {:?} {:?}", r.url, r.socketio, r.emits),
                    other => panic!("{other:?}"),
                },
                other => panic!("{other:?}"),
            });
            let mut all: Vec<String> = live.collect();
            all.sort();
            all
        };
        assert_eq!(shown(&import), shown(&again), "{format:?}");
        assert_eq!(import.root.variables.len(), again.root.variables.len());
    }
}
