//! Import Paw / RapidAPI et RAML 1.0 (plan 35, lot P5) : contenu importe.

mod common;

use std::collections::BTreeMap;

use common::corpus;
use uf_convert::ir::Import;
use uf_convert::{Format, ImportItem, Input};
use uf_model::collection::{ApiKeyIn, AuthConfig, BodyType, Example, Request};

fn counter() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id{n}")
    }
}

fn import(name: &str) -> Import {
    let bytes = corpus().remove(name).unwrap();
    uf_convert::import(&Input::new(name.to_owned(), bytes), &mut counter()).unwrap()
}

fn find<'a>(items: &'a [ImportItem], name: &str) -> Option<(&'a Request, &'a Vec<Example>)> {
    for item in items {
        match item {
            ImportItem::Folder { children, .. } => {
                if let Some(found) = find(children, name) {
                    return Some(found);
                }
            }
            ImportItem::Request { request, examples } if request.name == name => {
                return Some((request, examples));
            }
            _ => {}
        }
    }
    None
}

#[test]
fn paw_export_keeps_folders_auth_bodies_and_environments() {
    let import = import("paw/boutique.paw.json");
    assert_eq!(import.format, Format::Paw);
    assert_eq!(import.name, "Boutique");
    assert_eq!(import.requests(), 6);
    assert!(matches!(
        &import.root.auth,
        Some(AuthConfig::Bearer { token, .. }) if token == "{{token}}"
    ));

    let top: Vec<&str> = import.items.iter().map(ImportItem::name).collect();
    assert_eq!(
        top,
        [
            "Produits",
            "Connexion",
            "Téléverser une image",
            "Ancien point d'entrée"
        ]
    );
    let ImportItem::Folder { folder, children } = &import.items[0] else {
        panic!("{:?}", import.items[0]);
    };
    assert_eq!(folder.name.as_deref(), Some("Produits"));
    assert_eq!(folder.docs.as_deref(), Some("Catalogue et stock"));
    let names: Vec<&str> = children.iter().map(ImportItem::name).collect();
    assert_eq!(
        names,
        [
            "Lister les produits",
            "Détail d'un produit",
            "Administration"
        ]
    );
    let ImportItem::Folder {
        children: admin, ..
    } = &children[2]
    else {
        panic!("{:?}", children[2]);
    };
    let ImportItem::Request {
        request: create,
        examples: create_examples,
    } = &admin[0]
    else {
        panic!("{:?}", admin[0]);
    };
    assert_eq!(create.method, "POST");
    assert_eq!(create.url, "{{baseUrl}}/produits");
    let headers: Vec<_> = create
        .headers
        .iter()
        .map(|h| (h.name.as_str(), h.enabled))
        .collect();
    assert_eq!(headers, [("Accept", true), ("X-Debug", false)]);
    let body = create.body.as_ref().unwrap();
    assert_eq!(body.kind, BodyType::Json);
    assert!(body.content.as_deref().unwrap().contains("\"prix\": 49.9"));
    assert_eq!(create_examples.len(), 1);
    assert_eq!(create_examples[0].name, "Créé");
    assert_eq!(create_examples[0].response.status, 201);
    assert_eq!(
        create_examples[0].response.body.as_deref(),
        Some("{\"id\": 42}")
    );

    let (list, _) = find(&import.items, "Lister les produits").unwrap();
    assert_eq!(list.url, "{{baseUrl}}/produits?categorie=mobilier");
    let params: Vec<_> = list
        .params
        .iter()
        .map(|p| (p.name.as_str(), p.enabled))
        .collect();
    assert_eq!(params, [("categorie", true), ("page", false)]);

    let (detail, _) = find(&import.items, "Détail d'un produit").unwrap();
    assert_eq!(detail.url, "{{baseUrl}}/produits/{{id}}?avec=prix");
    assert!(matches!(
        &detail.auth,
        Some(AuthConfig::Basic { username, password })
            if username == "{{user}}" && password == "{{password}}"
    ));

    let (login, _) = find(&import.items, "Connexion").unwrap();
    assert_eq!(login.auth, Some(AuthConfig::None));
    let body = login.body.as_ref().unwrap();
    assert_eq!(body.kind, BodyType::Urlencoded);
    let fields: BTreeMap<&str, &str> = body
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(fields.get("username"), Some(&"{{user}}"));
    assert_eq!(fields.get("password"), Some(&"{{password}}"));
    assert_eq!(fields.get("grant_type"), Some(&"password"));

    let (upload, _) = find(&import.items, "Téléverser une image").unwrap();
    let body = upload.body.as_ref().unwrap();
    assert_eq!(body.kind, BodyType::Form);
    let fields: BTreeMap<&str, &str> = body
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(fields.get("fichier"), Some(&"photo.png"));
    assert_eq!(fields.get("description"), Some(&"Photo principale"));
    assert!(matches!(
        &upload.auth,
        Some(AuthConfig::ApiKey { key, value, place })
            if key == "X-API-Key" && value == "{{apiKey}}" && *place == ApiKeyIn::Header
    ));
    let uuid = upload
        .headers
        .iter()
        .find(|h| h.name == "X-Request-Id")
        .unwrap();
    assert_eq!(uuid.value.as_deref(), Some("{{$guid}}"));

    let (legacy, legacy_examples) = find(&import.items, "Ancien point d'entrée").unwrap();
    assert_eq!(legacy.auth.as_ref().unwrap().kind_code(), "hawk");
    assert_eq!(legacy.body.as_ref().unwrap().kind, BodyType::Text);
    assert_eq!(
        legacy
            .headers
            .iter()
            .find(|h| h.name == "X-Trace")
            .and_then(|h| h.value.as_deref()),
        Some("{{paw_CustomDynamicValue}}")
    );
    assert_eq!(legacy_examples[0].response.status, 410);

    let codes: Vec<&str> = import
        .report
        .approximations
        .iter()
        .map(|note| note.code.as_str())
        .collect();
    for code in [
        "auth-unsupported",
        "paw-options",
        "paw-request-variable",
        "paw-dynamic",
        "secret-suggested",
    ] {
        assert!(codes.contains(&code), "{code} absent de {codes:?}");
    }

    let names: Vec<&str> = import
        .environments
        .iter()
        .map(|environment| environment.name.as_str())
        .collect();
    assert_eq!(names, ["Production", "Local"]);
    let production = &import.environments[0];
    let base = production
        .variables
        .iter()
        .find(|variable| variable.name == "baseUrl")
        .unwrap();
    assert_eq!(base.value.as_deref(), Some("https://boutique.exemple.test"));
    let token = production
        .variables
        .iter()
        .find(|variable| variable.name == "token")
        .unwrap();
    assert!(token.secret && token.value.is_none());
    assert_eq!(import.secrets.len(), 2);
    assert!(
        import
            .secrets
            .iter()
            .any(|secret| secret.value == "jeton-production")
    );
}

#[test]
fn raml_resources_traits_types_and_security_are_imported() {
    let import = import("raml/boutique.raml");
    assert_eq!(import.format, Format::Raml);
    assert_eq!(import.name, "Boutique");
    assert_eq!(import.requests(), 8);
    let variables: BTreeMap<&str, &str> = import
        .root
        .variables
        .iter()
        .map(|v| (v.name.as_str(), v.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        variables.get("baseUrl"),
        Some(&"https://api.boutique.test/{{version}}")
    );
    assert_eq!(variables.get("version"), Some(&"v1"));
    assert!(matches!(
        &import.root.auth,
        Some(AuthConfig::Bearer { token, .. }) if token == "{{token}}"
    ));

    let top: Vec<&str> = import.items.iter().map(ImportItem::name).collect();
    assert_eq!(top, ["health", "produits", "commandes", "import"]);

    let ImportItem::Folder {
        children: health, ..
    } = &import.items[0]
    else {
        panic!("{:?}", import.items[0]);
    };
    let (check, check_examples) = match &health[0] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    assert_eq!(check.name, "Vérifier la santé");
    assert_eq!(check.url, "{{baseUrl}}/health");
    assert_eq!(check.auth, Some(AuthConfig::None));
    assert_eq!(check_examples[0].response.status, 200);
    assert_eq!(check_examples[0].response.body.as_deref(), Some("ok"));

    let ImportItem::Folder {
        folder,
        children: products,
    } = &import.items[1]
    else {
        panic!("{:?}", import.items[1]);
    };
    assert_eq!(folder.docs.as_deref(), Some("Produits de la boutique"));
    let names: Vec<&str> = products.iter().map(ImportItem::name).collect();
    assert_eq!(
        names,
        ["Lister les produits", "Créer un Produit", "{produitId}"]
    );

    let (list, list_examples) = match &products[0] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    assert_eq!(list.method, "GET");
    assert_eq!(list.url, "{{baseUrl}}/produits?page=1");
    let params: Vec<_> = list
        .params
        .iter()
        .map(|p| (p.name.as_str(), p.value.as_deref().unwrap_or(""), p.enabled))
        .collect();
    assert_eq!(params, [("page", "1", true), ("limite", "0", false)]);
    assert!(
        list.headers
            .iter()
            .any(|h| h.name == "X-Trace" && h.value.as_deref() == Some("string"))
    );
    assert_eq!(list_examples.len(), 1);
    assert_eq!(list_examples[0].name, "deuxProduits");
    assert!(
        list_examples[0]
            .response
            .body
            .as_deref()
            .unwrap()
            .contains("Chaise")
    );

    let (create, create_examples) = match &products[1] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    assert_eq!(create.url, "{{baseUrl}}/produits");
    let body = create.body.as_ref().unwrap();
    assert_eq!(body.kind, BodyType::Json);
    let sent: serde_json::Value = serde_json::from_str(body.content.as_deref().unwrap()).unwrap();
    assert_eq!(sent["id"], 42);
    assert_eq!(sent["nom"], "string");
    assert_eq!(create_examples[0].response.status, 201);
    assert_eq!(create_examples[0].name, "Créé");
    assert!(matches!(
        &create.auth,
        Some(AuthConfig::OAuth2(map)) if map.get("grant").is_some()
    ));

    let ImportItem::Folder {
        children: detail_folder,
        ..
    } = &products[2]
    else {
        panic!("{:?}", products[2]);
    };
    let (detail, detail_examples) = match &detail_folder[0] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    assert_eq!(detail.url, "{{baseUrl}}/produits/:produitId");
    assert_eq!(detail.path_params.len(), 1);
    assert_eq!(detail.path_params[0].name, "produitId");
    assert_eq!(detail.path_params[0].value.as_deref(), Some("42"));
    assert_eq!(
        detail
            .headers
            .iter()
            .find(|h| h.name == "Accept")
            .and_then(|h| h.value.as_deref()),
        Some("application/json")
    );
    assert!(detail_examples.iter().any(|e| e.response.status == 200));
    assert_eq!(
        detail_examples
            .iter()
            .find(|e| e.response.status == 404)
            .and_then(|e| e.response.body.as_deref()),
        Some("{\n  \"message\": \"introuvable\",\n  \"code\": 404\n}")
    );

    let (patch, _) = match &detail_folder[1] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    assert_eq!(patch.method, "PATCH");
    let sent: serde_json::Value =
        serde_json::from_str(patch.body.as_ref().unwrap().content.as_deref().unwrap()).unwrap();
    assert_eq!(sent["nom"], "Chaise haute");

    let ImportItem::Folder {
        children: orders, ..
    } = &import.items[2]
    else {
        panic!("{:?}", import.items[2]);
    };
    let (pass, pass_examples) = match &orders[0] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    let body = pass.body.as_ref().unwrap();
    assert_eq!(body.kind, BodyType::Urlencoded);
    let fields: BTreeMap<&str, &str> = body
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(fields.get("produitId"), Some(&"42"));
    assert_eq!(fields.get("quantite"), Some(&"2"));
    assert_eq!(pass_examples[0].response.status, 201);

    let (replace, _) = match &orders[1] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    assert_eq!(replace.body.as_ref().unwrap().kind, BodyType::Json);
    assert!(
        import
            .report
            .approximations
            .iter()
            .any(|note| note.code == "body-variants")
    );

    let ImportItem::Folder {
        children: uploads, ..
    } = &import.items[3]
    else {
        panic!("{:?}", import.items[3]);
    };
    let (upload, _) = match &uploads[0] {
        ImportItem::Request { request, examples } => (request, examples),
        other => panic!("{other:?}"),
    };
    assert!(matches!(&upload.auth, Some(AuthConfig::Basic { .. })));
    let body = upload.body.as_ref().unwrap();
    assert_eq!(body.kind, BodyType::Form);
    let file = body.fields.iter().find(|f| f.name == "fichier").unwrap();
    assert_eq!(file.kind, Some(uf_model::collection::FieldType::File));
    let description = body
        .fields
        .iter()
        .find(|f| f.name == "description")
        .unwrap();
    assert_eq!(description.value.as_deref(), Some("Catalogue 2026"));
}

#[test]
fn raml_missing_templates_and_traits_are_reported() {
    let text = "#%RAML 1.0\ntitle: Brouillon\ntypes:\n  T: !include t.json\ntraits:\n  vue:\n    description: Voir <<inconnu>>\n/items:\n  is: [absente]\n  get:\n    is: [vue]\n    responses: {}\n";
    let import = uf_convert::import(&Input::new("brouillon.raml", text), &mut counter()).unwrap();
    assert_eq!(import.format, Format::Raml);
    assert_eq!(import.requests(), 1);
    let codes: Vec<&str> = import
        .report
        .approximations
        .iter()
        .map(|note| note.code.as_str())
        .collect();
    assert!(codes.contains(&"raml-missing"), "{codes:?}");
    assert!(codes.contains(&"raml-template"), "{codes:?}");
    assert!(codes.contains(&"raml-include"), "{codes:?}");
}
