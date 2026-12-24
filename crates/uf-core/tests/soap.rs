//! SOAP de bout en bout : `.soap.yaml` → requête effective → backend de test (plan 46).

use uf_core::exec::HttpEngine;
use uf_core::request::{effective, render_variables, resolve};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::soap;
use uf_model::collection::SoapRequest;
use uf_store::collection::read_file;
use uf_store::file::Item;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

struct Fixture {
    root: std::path::PathBuf,
    storage: FsStorage,
    server: TestServer,
    engine: HttpEngine,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture(name: &str) -> Fixture {
    let server = TestServer::start().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-soap-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let engine = HttpEngine::start();
    let write = |path: &str, bytes: &[u8]| storage.write(path, bytes).unwrap();
    write(
        "collection/_folder.yaml",
        b"format: 1\nid: ROOT\nname: Racine\n",
    );
    for (query, path) in [
        ("wsdl", "specs/catalog.wsdl"),
        ("xsd=types", "specs/types.xsd"),
    ] {
        let url = format!("{}/soap?{query}", server.url());
        let bytes = uf_core::import::download(&engine, &url).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        write(path, text.replace("?xsd=types", "types.xsd").as_bytes());
    }
    Fixture {
        root,
        storage,
        server,
        engine,
    }
}

impl Fixture {
    fn request(&self, version: &str, operation: &str, options: &str) -> SoapRequest {
        let text = format!(
            "format: 1\nid: S\nname: S\nurl: {}/soap\nwsdl: specs/catalog.wsdl\nsoapVersion: \"{version}\"\naction: urn:catalog#{operation}\nsoap:\n  service: CatalogService\n  operation: {operation}\n{options}envelope: x\n",
            self.server.url()
        );
        self.storage
            .write("collection/s.soap.yaml", text.as_bytes())
            .unwrap();
        let Item::Soap(mut request) = read_file(&self.storage, "collection/s.soap.yaml")
            .unwrap()
            .item
        else {
            panic!("requête SOAP attendue");
        };
        request.envelope = soap::generate(&self.storage, &request, false).unwrap();
        assert_eq!(soap::validate(&self.storage, &request).unwrap(), []);
        request
    }

    fn send(&self, request: &SoapRequest) -> uf_core::send::Exchange {
        let settings = SettingsStore::new(SettingsFiles {
            install: None,
            user: self.root.join("absent.yaml"),
        });
        let item = Item::Soap(request.clone());
        let path = "collection/s.soap.yaml";
        let request = effective(&self.storage, &self.root, path, &item, &settings).unwrap();
        let loaded = uf_core::variables::LoadedVariables {
            resolver: uf_vars::Resolver::new(Vec::new()),
            active_environment: None,
            active_environment_id: None,
            missing_secrets: Vec::new(),
        };
        let request = render_variables(&request, &loaded).unwrap();
        uf_core::send::wait(&self.engine, resolve(&request, &self.root).unwrap()).unwrap()
    }
}

fn text(exchange: &uf_core::send::Exchange) -> String {
    String::from_utf8(exchange.body.clone()).unwrap()
}

#[test]
fn generated_envelopes_are_accepted_in_both_versions() {
    let fixture = fixture("versions");
    for version in ["1.1", "1.2"] {
        for operation in ["GetProduct", "ListProducts", "CreateOrder"] {
            let request = fixture.request(version, operation, "");
            let answer = fixture.send(&request);
            assert_eq!(
                answer.meta.status,
                200,
                "{version} {operation} {}",
                text(&answer)
            );
            assert!(soap::response_xml(&answer.body).unwrap().fault.is_none());
        }
    }
    let mut request = fixture.request("1.2", "GetProduct", "");
    request.envelope = request.envelope.replace("<cat:id>1<", "<cat:id>9999<");
    let answer = fixture.send(&request);
    let fault = soap::response_xml(&answer.body)
        .and_then(|read| read.fault)
        .unwrap();
    assert_eq!(answer.meta.status, 500, "{}", request.envelope);
    assert!(
        fault.reason.contains("9999") && fault.code.contains("Sender"),
        "{fault:?}"
    );
}

#[test]
fn username_tokens_are_checked_in_text_and_digest() {
    let fixture = fixture("security");
    for (kind, password, status) in [
        ("text", "s3cret", 200),
        ("digest", "s3cret", 200),
        ("digest", "faux", 500),
    ] {
        let options = format!(
            "  security: {{ username: demo, password: {password}, passwordType: {kind}, timestamp: true }}\n  addressing: {{ messageId: auto }}\n"
        );
        let answer = fixture.send(&fixture.request("1.1", "GetAccount", &options));
        assert_eq!(answer.meta.status, status, "{kind} {}", text(&answer));
    }
}

#[test]
fn attachments_travel_both_ways() {
    let fixture = fixture("mtom");
    let photo = [0x89, b'P', 0, 0xFF, b'\r', b'\n'];
    fixture.storage.write("files/p.png", &photo).unwrap();
    for (mtom, cited) in [
        (true, "<c:mtom>true</c:mtom>"),
        (false, "<c:mtom>false</c:mtom>"),
    ] {
        let mut request = fixture.request(
            "1.1",
            "SendPhoto",
            &format!("  mtom: {mtom}\n  attachments: [{{ id: photo, src: files/p.png, contentType: image/png }}]\n"),
        );
        request.envelope = uf_soap::envelope::set_text(&request.envelope, "photo", "cid:photo")
            .unwrap()
            .unwrap();
        let answer = text(&fixture.send(&request));
        assert!(answer.contains(cited), "{answer}");
        // sha256 de `photo`.
        assert!(
            answer.contains("dedcc43600057541ae527afb2be6ef9b60d6fc455c852cf722262160540a49eb"),
            "{answer}"
        );
    }
    // La réponse MTOM est ramenée à une seule enveloppe, photo comprise.
    let answer = fixture.send(&fixture.request("1.2", "GetPhoto", ""));
    assert!(
        text(&answer).contains(">iVBORw0KGgoA/w==<"),
        "{}",
        text(&answer)
    );
}

#[test]
fn envelopes_are_checked_against_the_schema() {
    let fixture = fixture("schema");
    let mut request = fixture.request("1.1", "ListProducts", "");
    let hints = soap::hints(&fixture.storage, &request).unwrap();
    let category = hints.iter().find(|h| h.name.ends_with("category")).unwrap();
    assert_eq!(category.values, ["BOOKS", "TOOLS", "CLOTHING"]);
    request.envelope = soap::generate(&fixture.storage, &request, true).unwrap();
    request.envelope = uf_soap::envelope::set_text(&request.envelope, "pageSize", "200")
        .unwrap()
        .unwrap();
    let found = soap::validate(&fixture.storage, &request).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "soap-value-range");
    let described = soap::describe(&fixture.storage, "specs/catalog.wsdl").unwrap();
    assert_eq!(described.services[0].ports.len(), 2);
    assert!(described.missing.is_empty());
}

/// Import d'un WSDL par son adresse : le schéma qu'il cite est annoncé, téléchargé
/// à la demande, et rangé avec lui.
#[test]
fn wsdl_imports_list_their_missing_schemas_and_keep_everything_together() {
    use uf_core::import;
    let fixture = fixture("import");
    let url = format!("{}/soap?wsdl", fixture.server.url());
    let mut input = import::download_input(&fixture.engine, &url).unwrap();
    let first = import::preview_one(&input).unwrap();
    let schema = format!("{}/soap?xsd=types", fixture.server.url());
    assert_eq!(first.missing, [schema]);
    import::fetch_missing(&fixture.engine, &mut input, &first.missing).unwrap();
    let import = import::preview_one(&input).unwrap();
    assert!(import.missing.is_empty() && import.report.ignored.is_empty());

    let dir = fixture.root.join("collection-2");
    import::materialize(&import, &dir).unwrap();
    let storage = FsStorage::new(&dir);
    let tree = uf_core::tree::Tree::open(&dir);
    // Le dossier du premier WSDL n'est ni mélangé ni remplacé.
    import::apply_into(&tree, &import, None).unwrap();
    let found = soap::describe(&storage, "specs/soap-2/soap.wsdl").unwrap();
    assert!(found.missing.is_empty(), "{found:?}");
    for (path, wsdl) in [
        (
            "collection/catalogservice/getproduct.soap.yaml",
            "specs/soap/",
        ),
        (
            "collection/catalog/catalogservice/getproduct.soap.yaml",
            "specs/soap-2/",
        ),
    ] {
        let Item::Soap(request) = read_file(&storage, path).unwrap().item else {
            panic!("requête SOAP attendue");
        };
        assert!(
            request.wsdl.as_ref().unwrap().starts_with(wsdl),
            "{request:?}"
        );
        assert_eq!(request.url, "{{soapUrl}}");
        assert_eq!(soap::validate(&storage, &request).unwrap(), []);
    }

    // Sur le disque, les schémas voisins sont lus, sans remonter plus de deux dossiers.
    let near = |path: &str, text: &str| {
        storage.write(path, text.as_bytes()).unwrap();
    };
    let wsdl = |location: &str| {
        format!(
            "<definitions xmlns=\"http://schemas.xmlsoap.org/wsdl/\"><types><x:schema xmlns:x=\"http://www.w3.org/2001/XMLSchema\"><x:import schemaLocation=\"{location}\"/></x:schema></types></definitions>"
        )
    };
    near(
        "a/xsd/t.xsd",
        "<schema xmlns=\"http://www.w3.org/2001/XMLSchema\"/>",
    );
    near(
        "t.xsd",
        "<schema xmlns=\"http://www.w3.org/2001/XMLSchema\"/>",
    );
    near("a/b/ok.wsdl", &wsdl("../xsd/t.xsd"));
    near("a/b/c/far.wsdl", &wsdl("../../../t.xsd"));
    let read = |path: &str| {
        let input = import::read_input(&dir.join(path)).unwrap();
        import::preview_one(&input).unwrap()
    };
    assert_eq!(read("a/b/ok.wsdl").files.len(), 2);
    let far = read("a/b/c/far.wsdl");
    assert_eq!((far.files.len(), far.missing.len()), (1, 0));
    assert!(
        far.report
            .ignored
            .iter()
            .any(|n| n.code == "wsdl-schema-missing")
    );
}

#[test]
fn xml_responses_are_read_as_fault_tree_and_json() {
    let body = "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><s:Fault><faultcode>s:Client</faultcode><faultstring>inconnu</faultstring><detail><id>9</id></detail></s:Fault></s:Body></s:Envelope>";
    let read = soap::response_xml(body.as_bytes()).unwrap();
    let fault = read.fault.unwrap();
    assert_eq!((&*fault.code, &*fault.reason), ("s:Client", "inconnu"));
    assert!(!read.truncated && read.pretty.contains("\n      <faultcode>"));
    let id = read.nodes.iter().find(|n| n.name == "id").unwrap();
    assert_eq!(id.path, "/s:Envelope/s:Body/s:Fault/detail/id");
    let found = uf_core::response::jsonpath(body.as_bytes(), &id.path).unwrap();
    assert_eq!(found[0].0, "9");
    let kind = uf_core::assertion::AssertionKind::parse("equal").unwrap();
    assert_eq!(
        uf_core::assertion::generate(&id.path, kind, Some(&"9".into())),
        "pm.test(\"/s:Envelope/s:Body/s:Fault/detail/id equals \\\"9\\\"\", () => { pm.expect(uf.xml.xpath(\"/s:Envelope/s:Body/s:Fault/detail/id\")).to.eql(\"9\"); });"
    );
    assert_eq!(soap::response_xml(b"{}"), None);
}

// ---------------------------------------------------------------------------
// Lot P5 : WS-Security avancé (signature X.509, chiffrement XML-Enc, SAML)
// ---------------------------------------------------------------------------

const CLIENT_KEY_PEM: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/server/certs/client.key"
));
const CLIENT_CERT_PEM: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/server/certs/client.crt"
));
const SERVER_KEY_PEM: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/server/certs/server.key"
));
const SERVER_CERT_PEM: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/server/certs/server.crt"
));

/// Dépose les certificats de test (factices, versionnés) dans la collection.
fn install_certificates(fixture: &Fixture) {
    for (path, bytes) in [
        ("certs/client.key", CLIENT_KEY_PEM.as_bytes()),
        ("certs/client.crt", CLIENT_CERT_PEM.as_bytes()),
        ("certs/server.key", SERVER_KEY_PEM.as_bytes()),
        ("certs/server.crt", SERVER_CERT_PEM.as_bytes()),
    ] {
        fixture.storage.write(path, bytes).unwrap();
    }
}

fn signing_key(
    algorithm: uf_soap::wssec::SignatureAlgorithm,
) -> uf_soap::wssec::SigningKey<'static> {
    uf_soap::wssec::SigningKey {
        private_key_pem: CLIENT_KEY_PEM,
        certificate_pem: CLIENT_CERT_PEM,
        algorithm,
    }
}

/// Enveloppe d'une requête directe avec un bloc Security et un Timestamp.
fn with_security(envelope: &str, extra: &str) -> String {
    let block = uf_soap::security::security_block(
        uf_soap::wsdl::Version::V11,
        Some(("2026-01-15T09:30:00Z", "2026-01-15T09:35:00Z")),
        None,
        extra,
    );
    uf_soap::envelope::add_headers(envelope, &block).unwrap()
}

/// Envoie l'enveloppe telle quelle, sans réappliquer les options SOAP.
fn send_raw(
    fixture: &Fixture,
    mut request: SoapRequest,
    envelope: String,
) -> uf_core::send::Exchange {
    request.envelope = envelope;
    request.soap = None;
    fixture.send(&request)
}

#[test]
fn ws_security_advanced_is_validated_by_the_backend() {
    let fixture = fixture("p5-wssec");
    install_certificates(&fixture);

    // Signature RSA-SHA256 et RSA-PSS : le backend vérifie la signature.
    for algorithm in ["rsa-sha256", "rsa-pss-sha256"] {
        let options = format!(
            "  security:\n    timestamp: true\n    signature:\n      privateKey: certs/client.key\n      certificate: certs/client.crt\n      algorithm: {algorithm}\n"
        );
        let answer = fixture.send(&fixture.request("1.1", "GetProduct", &options));
        assert_eq!(answer.meta.status, 200, "{algorithm} {}", text(&answer));
        assert!(
            text(&answer).contains("<c:id>1</c:id>"),
            "{}",
            text(&answer)
        );
    }

    // Enveloppe signée par uf-soap : acceptée telle quelle, refusée si le Body change.
    let raw = fixture.request("1.1", "GetProduct", "");
    let signed = uf_soap::wssec::sign_envelope(
        &with_security(&raw.envelope, ""),
        &signing_key(uf_soap::wssec::SignatureAlgorithm::RsaSha256),
        true,
    )
    .unwrap();
    let accepted = send_raw(&fixture, raw.clone(), signed.clone());
    assert_eq!(accepted.meta.status, 200, "{}", text(&accepted));
    let tampered = signed.replace("<cat:id>1<", "<cat:id>2<");
    let refused = send_raw(&fixture, raw, tampered);
    assert_eq!(refused.meta.status, 500, "{}", text(&refused));
    assert!(
        text(&refused).contains("InvalidSecurity"),
        "{}",
        text(&refused)
    );
    assert!(
        text(&refused).contains("condensat XML-DSig invalide"),
        "{}",
        text(&refused)
    );

    // Chiffrement XML-Enc : le backend déchiffre le Body avant de lire l'opération.
    let options = "  security:\n    encryption:\n      certificate: certs/server.crt\n      algorithm: aes-256-gcm\n";
    let answer = fixture.send(&fixture.request("1.1", "GetProduct", options));
    assert_eq!(answer.meta.status, 200, "{}", text(&answer));
    assert!(
        text(&answer).contains("<c:id>1</c:id>"),
        "{}",
        text(&answer)
    );
    let raw = fixture.request("1.1", "GetProduct", "");
    let encrypted = uf_soap::wssec::encrypt_body(
        &raw.envelope,
        SERVER_CERT_PEM,
        uf_soap::wssec::EncryptionAlgorithm::Aes256Gcm,
    )
    .unwrap();
    assert!(!encrypted.contains("GetProductRequest"));
    let accepted = send_raw(&fixture, raw.clone(), encrypted.clone());
    assert_eq!(accepted.meta.status, 200, "{}", text(&accepted));
    let start = encrypted.rfind("<xenc:CipherValue>").unwrap() + "<xenc:CipherValue>".len();
    let mut bytes = encrypted.clone().into_bytes();
    bytes[start] = if bytes[start] == b'A' { b'B' } else { b'A' };
    let tampered = String::from_utf8(bytes).unwrap();
    let refused = send_raw(&fixture, raw, tampered);
    assert_eq!(refused.meta.status, 500, "{}", text(&refused));
    assert!(text(&refused).contains("AES-GCM"), "{}", text(&refused));

    // SAML 2.0 : assertion acceptée, audience étrangère refusée, assertion signée acceptée.
    let recipient = format!("{}/soap", fixture.server.url());
    let saml_options = |audience: &str, sign: bool| {
        format!(
            "  security:\n    saml:\n      issuer: https://client.example/idp\n      audience: {audience}\n      subject: demo\n      recipient: \"{recipient}\"\n      sign: {sign}\n      attributes:\n        - name: role\n          value: admin\n"
        )
    };
    let accepted =
        fixture.send(&fixture.request("1.1", "GetProduct", &saml_options("urn:catalog", false)));
    assert_eq!(accepted.meta.status, 200, "{}", text(&accepted));
    assert!(
        text(&accepted).contains("<c:id>1</c:id>"),
        "{}",
        text(&accepted)
    );
    let wrong =
        fixture.send(&fixture.request("1.1", "GetProduct", &saml_options("urn:autre", false)));
    assert_eq!(wrong.meta.status, 500, "{}", text(&wrong));
    assert!(
        text(&wrong).contains("audience SAML refusée"),
        "{}",
        text(&wrong)
    );
    let signed_options = format!(
        "  security:\n    signature:\n      privateKey: certs/client.key\n      certificate: certs/client.crt\n    saml:\n      issuer: https://client.example/idp\n      audience: urn:catalog\n      subject: demo\n      recipient: \"{recipient}\"\n      sign: true\n"
    );
    let signed = fixture.send(&fixture.request("1.1", "GetProduct", &signed_options));
    assert_eq!(signed.meta.status, 200, "{}", text(&signed));
    assert!(
        text(&signed).contains("<c:id>1</c:id>"),
        "{}",
        text(&signed)
    );

    // Les trois couches ensemble, en SOAP 1.2 : chiffrement, signature, SAML signée.
    let options = format!(
        "  security:\n    timestamp: true\n    signature:\n      privateKey: certs/client.key\n      certificate: certs/client.crt\n    encryption:\n      certificate: certs/server.crt\n    saml:\n      issuer: https://client.example/idp\n      audience: urn:catalog\n      subject: demo\n      recipient: \"{recipient}\"\n      sign: true\n"
    );
    let answer = fixture.send(&fixture.request("1.2", "GetProduct", &options));
    assert_eq!(answer.meta.status, 200, "{}", text(&answer));
    assert!(
        text(&answer).contains("<c:id>1</c:id>"),
        "{}",
        text(&answer)
    );

    // Chiffrement puis signature directs, en SOAP 1.2 : la signature couvre le Body chiffré.
    let raw = fixture.request("1.2", "GetProduct", "");
    let block = uf_soap::security::security_block(
        uf_soap::wsdl::Version::V12,
        Some(("2026-01-15T09:30:00Z", "2026-01-15T09:35:00Z")),
        None,
        "",
    );
    let seeded = uf_soap::envelope::add_headers(&raw.envelope, &block).unwrap();
    let encrypted = uf_soap::wssec::encrypt_body(
        &seeded,
        SERVER_CERT_PEM,
        uf_soap::wssec::EncryptionAlgorithm::Aes256Gcm,
    )
    .unwrap();
    let signed = uf_soap::wssec::sign_envelope(
        &encrypted,
        &signing_key(uf_soap::wssec::SignatureAlgorithm::RsaSha256),
        true,
    )
    .unwrap();
    let accepted = send_raw(&fixture, raw, signed);
    assert_eq!(accepted.meta.status, 200, "{}", text(&accepted));
    assert!(
        text(&accepted).contains("<c:id>1</c:id>"),
        "{}",
        text(&accepted)
    );
}
