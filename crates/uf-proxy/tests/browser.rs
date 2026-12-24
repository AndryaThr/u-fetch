//! Un vrai navigateur, sans fenêtre, à travers le proxy : chaque appel de la page
//! est capturé, puis importé avec le bon protocole. L'autorité n'est admise que
//! par ce navigateur ; aucun magasin de certificats n'est modifié.

use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine as _;
use hudsucker::rcgen::{KeyPair, PublicKeyData as _};
use sha2::{Digest as _, Sha256};
use uf_convert::{ImportItem, Input, import};
use uf_core::secrets::SecretStore;
use uf_model::CoreError;
use uf_proxy::{
    Capture, CaptureKind, CaptureProxy, CaptureQuery, CaptureState, Journal, MachineCa, Options,
};
use uf_testkit::{TestServer, ca_cert, server_dir};

#[derive(Debug, Default)]
struct Keychain(Mutex<HashMap<String, String>>);

impl SecretStore for Keychain {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), CoreError> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

/// Empreinte de la clé publique de l'autorité, telle que Chromium la compare.
fn fingerprint(keychain: &Keychain) -> String {
    let key = KeyPair::from_pem(&keychain.get("proxy/ca/key").unwrap()).unwrap();
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(key.subject_public_key_info()))
}

/// Les échanges, du plus ancien au plus récent, une fois tous terminés.
fn finished(journal: &Journal) -> Vec<Capture> {
    let started = Instant::now();
    loop {
        let mut all = journal
            .captures(&CaptureQuery::default(), None)
            .unwrap()
            .captures;
        all.reverse();
        let open = all.iter().any(|c| c.state == CaptureState::Open);
        if !open || started.elapsed() > Duration::from_secs(5) {
            return all;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn browse(scheme: &str, version: &str) {
    let server = TestServer::start_https().unwrap();
    let origin = if scheme == "https" {
        server.https_url().unwrap()
    } else {
        server.url()
    }
    .to_owned();
    let keychain = Keychain::default();
    let ca = MachineCa::load_or_create(&keychain).unwrap();
    let journal = Journal::new().unwrap();
    let options = Options {
        port: 0,
        extra_roots: vec![std::fs::read(ca_cert()).unwrap()],
        ..Options::default()
    };
    let proxy = CaptureProxy::start(options, &ca, journal.clone()).unwrap();

    let output = Command::new("node")
        .arg("tools/browse.js")
        .args([
            &proxy.url(),
            &fingerprint(&keychain),
            &format!("{origin}/pages/calls"),
        ])
        .current_dir(server_dir())
        .output()
        .unwrap();
    if output.status.code() == Some(3) {
        assert!(
            std::env::var_os("CI").is_none(),
            "un navigateur est attendu en CI"
        );
        eprintln!("test ignoré : aucun navigateur installé");
        return;
    }
    let title = String::from_utf8_lossy(&output.stdout);
    let captures = finished(&journal);
    assert_eq!(
        title.trim(),
        "fini",
        "{}\n{captures:#?}",
        String::from_utf8_lossy(&output.stderr)
    );

    let ours: Vec<&Capture> = captures
        .iter()
        .filter(|c| c.url.contains(origin.split_once("://").unwrap().1))
        .collect();
    let find = |path: &str| {
        let found: Vec<_> = ours.iter().filter(|c| c.url.contains(path)).collect();
        assert_eq!(found.len(), 1, "{path} : {captures:#?}");
        *found[0]
    };
    for (path, kind, status) in [
        ("/pages/calls", CaptureKind::Http, 200),
        ("/anything/xhr?page=2", CaptureKind::Http, 200),
        ("/gzip", CaptureKind::Http, 200),
        ("/anything/orders", CaptureKind::Http, 200),
        ("/graphql", CaptureKind::Graphql, 200),
        ("/soap", CaptureKind::Soap, 200),
        ("/ws/echo", CaptureKind::Websocket, 101),
        ("/sse?count=3", CaptureKind::Sse, 200),
    ] {
        let capture = find(path);
        assert_eq!(
            (capture.kind, capture.status),
            (kind, Some(status)),
            "{path}"
        );
    }
    assert_eq!(find("/gzip").http_version, version, "version négociée");
    let detail = |path: &str| journal.detail(find(path).id).unwrap();
    assert!(
        detail("/gzip")
            .response_body
            .unwrap()
            .content
            .contains("items")
    );
    let messages: Vec<_> = detail("/ws/echo")
        .messages
        .iter()
        .map(|m| (m.sent, m.content.clone()))
        .collect();
    assert_eq!(
        messages,
        [(true, "chat.v2".into()), (false, "chat.v2".into())]
    );
    assert_eq!(detail("/sse?count=3").messages.len(), 4);

    let ids: Vec<u32> = ours.iter().map(|c| c.id).collect();
    let har = journal.har_to_import(&ids, "1.0").unwrap();
    let mut n = 0;
    let mut next = || {
        n += 1;
        format!("id{n}")
    };
    let imported = import(&Input::new("capture.har", har.as_str()), &mut next).unwrap();
    let count = |keep: fn(&ImportItem) -> bool| count_items(&imported.items, keep);
    assert_eq!(count(|i| matches!(i, ImportItem::Graphql(_))), 1);
    assert_eq!(count(|i| matches!(i, ImportItem::Soap(_))), 1);
    assert_eq!(count(|i| matches!(i, ImportItem::Live(_))), 2);
    assert_eq!(count(|i| matches!(i, ImportItem::Request { .. })), 4);
    let files = format!("{:?}", imported.items);
    assert!(!files.contains("secret-du-navigateur"), "{files}");
}

fn count_items(items: &[ImportItem], keep: fn(&ImportItem) -> bool) -> usize {
    items
        .iter()
        .map(|item| match item {
            ImportItem::Folder { children, .. } => count_items(children, keep),
            other => usize::from(keep(other)),
        })
        .sum()
}

#[test]
fn every_call_of_an_https_page_is_captured_and_imported() {
    browse("https", "HTTP/2.0");
}

#[test]
fn every_call_of_a_plain_page_is_captured_and_imported() {
    browse("http", "HTTP/1.1");
}
