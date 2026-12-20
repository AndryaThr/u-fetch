//! Le curl généré, exécuté contre le backend de test, émet la même requête.

use std::process::Command;

use uf_convert::codegen::{self, CodegenBody, CodegenHeader, CodegenOptions, CodegenRequest};
use uf_testkit::TestServer;

#[test]
fn generated_curl_runs_against_the_test_server() {
    let server = TestServer::start().unwrap();
    let request = CodegenRequest {
        method: "POST".into(),
        url: format!("{}/post?x=1", server.url()),
        headers: vec![
            CodegenHeader {
                name: "Content-Type".into(),
                value: "application/json".into(),
            },
            CodegenHeader {
                name: "X-Test".into(),
                value: "bonjour".into(),
            },
        ],
        body: CodegenBody::Text("{\"a\":1,\"b\":\"é\"}".into()),
    };
    let executable = if cfg!(windows) { "curl.exe" } else { "curl" };
    let output = Command::new(executable)
        .args(codegen::curl_args(&request))
        .output()
        .expect("curl doit être installé pour ce test");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let log = server.admin("GET", "/log", None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&log.body).unwrap();
    let entry = &value["entries"][0];
    assert_eq!(entry["method"], "POST");
    assert_eq!(entry["path"], "/post");
    assert_eq!(entry["query"]["x"], "1");
    assert_eq!(entry["headers"]["content-type"], "application/json");
    assert_eq!(entry["headers"]["x-test"], "bonjour");
    assert_eq!(entry["body"], "{\"a\":1,\"b\":\"é\"}");
    assert!(
        !codegen::generate("curl", &request, &CodegenOptions::default())
            .unwrap()
            .contains("s3cr3t")
    );
}
