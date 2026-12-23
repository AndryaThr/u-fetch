//! Instantanés des générateurs de code (plan 23) sur des requêtes types.
//!
//! Un instantané par générateur contient les cinq cas : GET, POST JSON avec
//! valeurs piégées, multipart (indenté à quatre espaces), fichier et GraphQL.

use uf_convert::codegen::{
    self, CodegenBody, CodegenHeader, CodegenOptions, CodegenPart, CodegenRequest,
};

fn header(name: &str, value: &str) -> CodegenHeader {
    CodegenHeader {
        name: name.into(),
        value: value.into(),
    }
}

fn get() -> CodegenRequest {
    CodegenRequest {
        method: "GET".into(),
        url: "https://example.test/items?q=a%20b&lang=fr".into(),
        headers: vec![
            header("Accept", "application/json"),
            header("X-Trace", "abc"),
        ],
        body: CodegenBody::None,
    }
}

fn json() -> CodegenRequest {
    CodegenRequest {
        method: "POST".into(),
        url: "https://example.test/echo?x=1".into(),
        headers: vec![
            header("Content-Type", "application/json"),
            header("X-Qute", "it's a \"quote\" $HOME\nligne 2 — café ☕ ’"),
        ],
        body: CodegenBody::Text(
            "{\"a\": \"é\", \"b\": \"ligne\\nsuivante\", \"c\": \"$HOME \\u{2019}\"}".into(),
        ),
    }
}

fn form() -> CodegenRequest {
    CodegenRequest {
        method: "POST".into(),
        url: "https://example.test/upload".into(),
        headers: vec![header("X-Trace", "abc")],
        body: CodegenBody::Form(vec![
            CodegenPart {
                name: "champ".into(),
                value: Some("valeur avec espaces".into()),
                file: None,
                content_type: None,
            },
            CodegenPart {
                name: "fichier".into(),
                value: None,
                file: Some("/tmp/ufetch-demo.txt".into()),
                content_type: Some("text/plain".into()),
            },
        ]),
    }
}

fn file() -> CodegenRequest {
    CodegenRequest {
        method: "PUT".into(),
        url: "https://example.test/file".into(),
        headers: vec![header("Content-Type", "application/octet-stream")],
        body: CodegenBody::File("/tmp/ufetch-demo.bin".into()),
    }
}

fn graphql() -> CodegenRequest {
    CodegenRequest {
        method: "POST".into(),
        url: "https://example.test/graphql".into(),
        headers: vec![header("Content-Type", "application/json")],
        body: CodegenBody::Text(
            "{\"query\":\"query Q($id: ID!) {\\n  node(id: $id) {\\n    id\\n    name\\n  }\\n}\",\"variables\":{\"id\":\"a\\\"b\\\\c\"},\"operationName\":\"Q\"}"
                .into(),
        ),
    }
}

fn soap() -> CodegenRequest {
    CodegenRequest {
        method: "POST".into(),
        url: "https://example.test/soap".into(),
        headers: vec![
            header("Content-Type", "text/xml; charset=utf-8"),
            header("SOAPAction", "\"urn:a#Get\""),
            header("X-Qute", "it's $HOME"),
        ],
        body: CodegenBody::Text(
            "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\">\n  <s:Body><n>l'été $x</n></s:Body>\n</s:Envelope>".into(),
        ),
    }
}

fn cases() -> Vec<(&'static str, CodegenRequest, CodegenOptions)> {
    let default = CodegenOptions::default();
    let four = CodegenOptions {
        indent: 4,
        ..CodegenOptions::default()
    };
    vec![
        ("GET", get(), default.clone()),
        ("POST JSON (valeurs piégées)", json(), default.clone()),
        ("multipart (indentation 4)", form(), four),
        ("fichier", file(), default.clone()),
        ("GraphQL", graphql(), default),
    ]
}

fn snapshot_for(generator: &dyn codegen::CodeGen) -> String {
    let mut out = String::new();
    let mut cases = cases();
    if generator.id().starts_with("soap-") {
        cases.push(("SOAP", soap(), CodegenOptions::default()));
    }
    for (name, request, options) in cases {
        out.push_str(&format!("===== {name} =====\n"));
        out.push_str(&generator.generate(&request, &options));
        out.push('\n');
    }
    out
}

#[test]
fn generators_match_snapshots() {
    for generator in codegen::all() {
        let name = generator.id().replace('-', "_");
        insta::assert_snapshot!(name, snapshot_for(generator.as_ref()));
    }
}

#[test]
fn indentation_option_changes_generated_code() {
    let two = codegen::generate("fetch", &get(), &CodegenOptions::default()).unwrap();
    let four = codegen::generate(
        "fetch",
        &get(),
        &CodegenOptions {
            indent: 4,
            ..CodegenOptions::default()
        },
    )
    .unwrap();
    assert!(two.contains("\n  method:"));
    assert!(four.contains("\n    method:"));
    assert_ne!(two, four);
}
