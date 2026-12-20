//! De bout en bout : fichier de collection → requête effective → moteur HTTP.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use uf_core::exec::{ExecEvent, HttpEngine};
use uf_core::request::{ACCEPT_ENCODING, effective, resolve};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_store::collection::read_file;
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

fn send(engine: &HttpEngine, root: &Path, path: &str) -> (u16, String) {
    let storage = FsStorage::new(root);
    let settings = SettingsStore::new(SettingsFiles {
        install: None,
        user: root.join("absent.yaml"),
    });
    let item = read_file(&storage, path).unwrap().item;
    let request = effective(&storage, root, path, &item, &settings).unwrap();
    let resolved = resolve(&request, root).unwrap();
    let (tx, rx) = mpsc::channel();
    let id = engine.send(resolved, move |e| {
        let _ = tx.send(e);
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            ExecEvent::Done { meta } => {
                let body = engine.store().read(id, 0, u64::MAX).unwrap().unwrap();
                return (meta.status, String::from_utf8(body).unwrap());
            }
            ExecEvent::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
}

#[test]
fn hand_written_soap_and_http_files_execute() {
    let server = TestServer::start().unwrap();
    let root = std::env::temp_dir().join(format!("uf-core-send-{}", std::process::id()));
    let storage = FsStorage::new(&root);
    let write = |p: &str, t: String| storage.write(p, t.as_bytes()).unwrap();
    let url = server.url();
    write(
        "collection/add.soap.yaml",
        format!(
            "format: 1\nid: S\nname: Add\nurl: {url}/soap/raw\nsoapVersion: \"1.2\"\naction: urn:Add\nenvelope: |\n  <soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\"><soap:Body/></soap:Envelope>\n"
        ),
    );
    write(
        "collection/files/upload.req.yaml",
        format!(
            "format: 1\nid: U\nname: Upload\nmethod: POST\nurl: {url}/post\nbody:\n  type: form\n  fields:\n    - name: file\n      type: file\n      src: ./collection/files/data.bin\n      contentType: application/x-test\n"
        ),
    );
    storage
        .write("collection/files/data.bin", &[1, 2, 3, 0, 255])
        .unwrap();
    write(
        "collection/echo.req.yaml",
        format!("format: 1\nid: E\nname: Echo\nmethod: GET\nurl: {url}/headers\n"),
    );
    let engine = HttpEngine::start();

    let (status, body) = send(&engine, &root, "collection/add.soap.yaml");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("<action>urn:Add</action>"));

    let (status, body) = send(&engine, &root, "collection/files/upload.req.yaml");
    assert_eq!(status, 200, "{body}");
    assert!(
        body.contains("\"contentType\": \"application/x-test\""),
        "{body}"
    );
    assert!(body.contains("\"size\": 5"), "{body}");

    // Les headers implicites affichés sont bien ceux que libcurl envoie.
    let (_, body) = send(&engine, &root, "collection/echo.req.yaml");
    assert!(
        body.contains(&format!("\"accept-encoding\": \"{ACCEPT_ENCODING}\"")),
        "{body}"
    );
    assert!(body.contains("\"user-agent\": \"u-fetch/"), "{body}");
    drop(engine);
    std::fs::remove_dir_all(&root).unwrap();
}
fn hex_sha256(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}

/// Chaque type de body traverse le vrai moteur et arrive à l'echo du backend de test.
#[test]
fn every_body_type_arrives_intact() {
    let server = TestServer::start().unwrap();
    let url = server.url();
    let root = std::env::temp_dir().join(format!("uf-core-bodies-{}", std::process::id()));
    let storage = FsStorage::new(&root);
    let write = |p: &str, t: String| storage.write(p, t.as_bytes()).unwrap();
    let head = |name: &str| {
        format!("format: 1\nid: {name}\nname: {name}\nmethod: POST\nurl: {url}/post\n")
    };
    let raw = |name: &str, kind: &str, content: &str| {
        write(
            &format!("collection/{name}.req.yaml"),
            format!(
                "{}body:\n  type: {kind}\n  content: |-\n    {content}\n",
                head(name)
            ),
        );
    };

    raw("json", "json", r#"{"a":[1,2]}"#);
    let xml = "<a>é</a>";
    raw("xml", "xml", xml);
    let text = "bonjour é";
    raw("text", "text", text);
    let html = "<b>é</b>";
    raw("html", "html", html);
    let javascript = "1 + 1";
    raw("javascript", "javascript", javascript);

    let data: Vec<u8> = vec![0, 1, 2, 255, 13, 10];
    storage.write("collection/data.bin", &data).unwrap();
    write(
        "collection/urlencoded.req.yaml",
        format!(
            "{}body:\n  type: urlencoded\n  fields:\n    - name: a b\n      value: \"é&\"\n    - name: off\n      value: x\n      enabled: false\n",
            head("urlencoded")
        ),
    );
    write(
        "collection/form.req.yaml",
        format!(
            "{}body:\n  type: form\n  fields:\n    - name: label\n      value: profil\n    - name: file\n      type: file\n      src: ./collection/data.bin\n      contentType: application/x-test\n",
            head("form")
        ),
    );
    write(
        "collection/binary.req.yaml",
        format!(
            "{}body:\n  type: binary\n  src: ./collection/data.bin\n",
            head("binary")
        ),
    );
    write("collection/none.req.yaml", head("none"));

    let engine = HttpEngine::start();
    let post = |name: &str| -> serde_json::Value {
        let (status, body) = send(&engine, &root, &format!("collection/{name}.req.yaml"));
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    };

    let echo = post("json");
    assert_eq!(echo["content"]["kind"], "json");
    assert_eq!(echo["content"]["json"]["a"][1], 2);
    for (name, payload) in [
        ("xml", xml),
        ("text", text),
        ("html", html),
        ("javascript", javascript),
    ] {
        let echo = post(name);
        assert_eq!(echo["content"]["kind"], "raw", "{name}");
        assert_eq!(
            echo["content"]["sha256"],
            hex_sha256(payload.as_bytes()),
            "{name}"
        );
    }
    let echo = post("urlencoded");
    assert_eq!(echo["content"]["kind"], "urlencoded");
    assert_eq!(echo["content"]["fields"][0]["name"], "a b");
    assert_eq!(echo["content"]["fields"][0]["value"], "é&");
    assert_eq!(echo["content"]["fields"].as_array().unwrap().len(), 1);
    let echo = post("form");
    assert_eq!(echo["content"]["kind"], "multipart");
    assert_eq!(echo["content"]["fields"][0]["value"], "profil");
    assert_eq!(echo["content"]["fields"][1]["sha256"], hex_sha256(&data));
    assert_eq!(
        echo["content"]["fields"][1]["contentType"],
        "application/x-test"
    );
    let echo = post("binary");
    assert_eq!(echo["content"]["kind"], "raw");
    assert_eq!(echo["content"]["size"], data.len());
    assert_eq!(echo["content"]["sha256"], hex_sha256(&data));
    assert!(post("none")["content"].is_null());

    drop(engine);
    std::fs::remove_dir_all(&root).unwrap();
}
