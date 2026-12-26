//! NTLM et Negotiate contre un vrai domaine : le conteneur Samba de
//! `tests/samba`, que `cargo xtask e2e` démarre avant de lancer ces tests.

use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use uf_exec::auth::{CurlAuthKind, DigestAuth};
use uf_exec::{ExecEvent, HttpEngine, RequestBody, ResolvedRequest};
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;

/// Envoie `body` en POST ; rend le statut et la réponse du serveur.
fn post(path: &str, kind: CurlAuthKind, username: &str, password: &str) -> (u16, Value) {
    let base = std::env::var("UFETCH_SAMBA_URL").expect("à lancer par `cargo xtask e2e`");
    let (tx, rx) = mpsc::channel();
    let engine = HttpEngine::start();
    let id = engine.send(
        ResolvedRequest {
            method: "POST".into(),
            url: format!("{base}{path}"),
            headers: Vec::new(),
            body: RequestBody::Bytes(b"bonjour".to_vec()),
            settings: RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap(),
            ca_files: Vec::new(),
            digest: Some(DigestAuth {
                username: username.into(),
                password: password.into(),
                kind,
            }),
            client_cert: None,
            proxy: None,
            graphql: None,
            decode: None,
            inspect: None,
            llm: None,
            reception: uf_exec::Reception::default(),
        },
        move |event| {
            let _ = tx.send(event);
        },
    );
    let meta = loop {
        match rx.recv_timeout(Duration::from_secs(30)).expect("réponse") {
            ExecEvent::Done { meta } => break meta,
            ExecEvent::Failed { error } => panic!("{error:?}"),
            _ => {}
        }
    };
    let body = engine
        .store()
        .read(id, 0, u64::MAX)
        .expect("corps")
        .unwrap();
    (meta.status, serde_json::from_slice(&body).unwrap())
}

#[test]
#[ignore = "exige le conteneur Samba : `cargo xtask e2e`"]
fn ntlm_logs_in_to_the_domain() {
    let (status, value) = post("/ntlm", CurlAuthKind::Ntlm, r"UFETCH\ada", "Passw0rd");
    assert_eq!(status, 200, "{value}");
    let expected = json!({ "user": r"UFETCH\ada", "mechanism": "ntlm", "body": "bonjour" });
    assert_eq!(value, expected);
    let (status, value) = post("/ntlm", CurlAuthKind::Ntlm, r"UFETCH\ada", "autre");
    assert_eq!(status, 401, "{value}");
}

/// Sans nom ni mot de passe : l'identité vient du cache de tickets Kerberos.
/// Linux seulement : libcurl refuse NTLM dans Negotiate, et Windows n'obtient de
/// ticket Kerberos que sur une machine reliée au domaine.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "exige le conteneur Samba : `cargo xtask e2e`"]
fn negotiate_uses_the_kerberos_ticket() {
    let (status, value) = post("/negotiate", CurlAuthKind::Negotiate, "", "");
    assert_eq!(status, 200, "{value}");
    let expected = json!({ "user": r"UFETCH\ada", "mechanism": "kerberos", "body": "bonjour" });
    assert_eq!(value, expected);
}
