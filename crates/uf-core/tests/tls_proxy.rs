//! Certificats client, CA, erreurs TLS et proxy authentifié (plan 29).

use std::path::PathBuf;
use std::time::Duration;

use uf_core::exec::{
    ClientCert, ExecEvent, Header, HttpEngine, RequestBody, ResolvedRequest, ResponseMeta,
};
use uf_model::node::Node;
use uf_model::record::FromNode;
use uf_model::settings::{ProxyAuth, ProxyConfig, RequestDefaults};
use uf_testkit::{TestServer, ca_cert, server_dir};

fn base(url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url: url.into(),
        headers: Vec::new(),
        body: RequestBody::None,
        settings: RequestDefaults::from_node(Node::Map(Default::default()), "").unwrap(),
        ca_file: None,
        digest: None,
        client_cert: None,
        proxy: None,
    }
}

fn try_send(
    engine: &HttpEngine,
    request: ResolvedRequest,
) -> Result<(ResponseMeta, Vec<u8>), uf_model::CoreError> {
    let (tx, rx) = std::sync::mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            ExecEvent::Done { meta } => {
                let body = engine.store().read(id, 0, u64::MAX).unwrap().unwrap();
                return Ok((meta, body));
            }
            ExecEvent::Failed { error } => return Err(error),
            _ => {}
        }
    }
}

fn cert_dir() -> PathBuf {
    server_dir().join("certs")
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Schannel mTLS : SEC_E_INTERNAL_ERROR dans cet environnement ; à revalider"
)]
fn mtls_works_with_pem_and_pfx_and_fails_without_a_client_certificate() {
    let server = TestServer::start_tls_suite().unwrap();
    let engine = HttpEngine::start();
    let target = format!("{}/anything", server.mtls_url().unwrap());

    let mut pem = base(&target);
    pem.ca_file = Some(ca_cert());
    pem.client_cert = Some(ClientCert {
        cert: Some(cert_dir().join("client.crt")),
        key: Some(cert_dir().join("client.key")),
        pfx: None,
        passphrase: None,
    });
    assert_eq!(try_send(&engine, pem).unwrap().0.status, 200);

    let mut pfx = base(&target);
    pfx.ca_file = Some(ca_cert());
    pfx.client_cert = Some(ClientCert {
        cert: None,
        key: None,
        pfx: Some(cert_dir().join("client.p12")),
        passphrase: Some("clientpass".into()),
    });
    assert_eq!(try_send(&engine, pfx).unwrap().0.status, 200);

    let mut none = base(&target);
    none.ca_file = Some(ca_cert());
    let error = try_send(&engine, none).unwrap_err();
    assert!(
        matches!(
            error.code.as_str(),
            "tls-client-cert" | "http-tls" | "http-failed" | "http-connect"
        ),
        "code inattendu : {}",
        error.code
    );
}

#[test]
fn expired_and_self_signed_certificates_are_classified() {
    let server = TestServer::start_tls_suite().unwrap();
    let engine = HttpEngine::start();
    let mut expired = base(&format!("{}/anything", server.expired_url().unwrap()));
    expired.ca_file = Some(ca_cert());
    let error = try_send(&engine, expired).unwrap_err();
    assert_eq!(error.code, "tls-expired", "{error:?}");

    let mut selfsigned = base(&format!("{}/anything", server.selfsigned_url().unwrap()));
    selfsigned.ca_file = Some(ca_cert());
    let error = try_send(&engine, selfsigned).unwrap_err();
    assert_eq!(error.code, "tls-self-signed", "{error:?}");
}

fn proxy(url: &str, exclude: Vec<&str>) -> ProxyConfig {
    ProxyConfig {
        mode: "custom".into(),
        url: Some(url.into()),
        auth: Some(ProxyAuth {
            username: "proxy".into(),
            password_secret: "proxy".into(),
            password: Some("proxy".into()),
            extra: Default::default(),
        }),
        exclude: exclude.into_iter().map(str::to_owned).collect(),
        extra: Default::default(),
    }
}

#[test]
fn authenticated_proxy_carries_requests_and_excluded_hosts_do_not_use_it() {
    let server = TestServer::start_tls_suite().unwrap();
    let engine = HttpEngine::start();
    let proxied = server.proxy_url().unwrap().to_owned();
    let target = format!("{}/anything", server.https_url().unwrap());

    let mut request = base(&target);
    request.ca_file = Some(ca_cert());
    request.proxy = Some(proxy(&proxied, Vec::new()));
    request.headers.push(Header::new("X-Test-Proxy", "yes"));
    assert_eq!(try_send(&engine, request).unwrap().0.status, 200);
    let log: serde_json::Value =
        serde_json::from_str(&server.admin("GET", "/proxy-log", None).unwrap().body).unwrap();
    assert_eq!(log["entries"].as_array().unwrap().len(), 1, "{log}");
    assert_eq!(log["entries"][0]["host"], "127.0.0.1");

    server.admin("DELETE", "/proxy-log", None).unwrap();
    let mut direct = base(&target);
    direct.ca_file = Some(ca_cert());
    direct.proxy = Some(proxy(&proxied, vec!["127.0.0.1"]));
    assert_eq!(try_send(&engine, direct).unwrap().0.status, 200);
    let log: serde_json::Value =
        serde_json::from_str(&server.admin("GET", "/proxy-log", None).unwrap().body).unwrap();
    assert!(
        log["entries"].as_array().unwrap().is_empty(),
        "hôte exclu passé par le proxy : {log}"
    );
}
