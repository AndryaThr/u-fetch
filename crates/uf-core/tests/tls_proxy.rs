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
        ca_files: Vec::new(),
        digest: None,
        client_cert: None,
        proxy: None,
        graphql: None,
        decode: None,
        inspect: None,
        llm: None,
        reception: uf_core::exec::Reception::default(),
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

fn pem(cert: &str, key: &str, passphrase: Option<&str>) -> ClientCert {
    ClientCert {
        cert: Some(cert_dir().join(cert)),
        key: Some(cert_dir().join(key)),
        pfx: None,
        passphrase: passphrase.map(str::to_owned),
    }
}

fn pfx(passphrase: &str) -> ClientCert {
    ClientCert {
        pfx: Some(cert_dir().join("client.p12")),
        passphrase: Some(passphrase.into()),
        ..Default::default()
    }
}

#[test]
fn mtls_works_with_pem_and_pfx_and_fails_without_a_client_certificate() {
    let server = TestServer::start_tls_suite().unwrap();
    let engine = HttpEngine::start();
    let send = |cert: Option<ClientCert>| {
        let mut request = base(&format!("{}/anything", server.mtls_url().unwrap()));
        request.ca_files = vec![ca_cert()];
        request.client_cert = cert;
        try_send(&engine, request).map(|(meta, _)| meta.status)
    };
    for cert in [
        pem("client.crt", "client.key", None),
        pem("client.crt", "client-pkcs1.key", None),
        pem("client.crt", "client-encrypted.key", Some("clientpass")),
        pem("client-ec.crt", "client-ec.key", None),
        pfx("clientpass"),
    ] {
        assert_eq!(send(Some(cert.clone())), Ok(200), "{cert:?}");
    }
    let error = send(Some(pfx("autre"))).unwrap_err();
    assert!(error.code.starts_with("tls-client-cert"), "{error:?}");
    // En TLS 1.3, le serveur coupe après la poignée de main, sans dire pourquoi.
    let error = send(None).unwrap_err();
    assert!(
        matches!(
            error.code.as_str(),
            "tls-client-cert" | "http-tls" | "http-failed"
        ),
        "{error:?}"
    );
    #[cfg(windows)]
    no_identity_left();
}

/// Les magasins créés dans Windows pour Schannel disparaissent après l'envoi.
#[cfg(windows)]
fn no_identity_left() {
    let ours = format!("u-fetch-{}-", std::process::id());
    for _ in 0..50 {
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\SystemCertificates",
                "/f",
                &ours,
                "/k",
            ])
            .output()
            .unwrap();
        if !String::from_utf8_lossy(&out.stdout).contains(&ours) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("magasin {ours} encore présent");
}

/// Réglages d'une collection : secrets lus par leur nom, choix selon l'hôte.
#[test]
fn network_settings_follow_the_host_and_read_their_secrets() {
    use uf_core::request::Network;
    use uf_model::settings::{CaCertificate, ClientCertificate};
    let ca = |path: &str, hosts: &[&str]| CaCertificate {
        path: path.into(),
        hosts: hosts.iter().map(|h| (*h).to_owned()).collect(),
        extra: Default::default(),
    };
    let mut proxy = proxy("http://proxy.test:3128", vec!["*.internal.test"]);
    let auth = proxy.auth.as_mut().unwrap();
    (auth.password_secret, auth.password) = ("proxyPass".into(), None);
    let mut network = Network {
        ca_certificates: vec![
            ca("certs/a.pem", &[]),
            ca("certs/b.pem", &["*.bank.test"]),
            ca("certs/c.pem", &["autre.test"]),
        ],
        client_certificates: vec![ClientCertificate {
            hosts: vec!["*.bank.test".into()],
            cert: None,
            key: None,
            pfx: Some("certs/client.p12".into()),
            passphrase_secret: Some("clientPass".into()),
            passphrase: None,
            extra: Default::default(),
        }],
        proxy: Some(proxy),
    };
    let root = PathBuf::from("racine");
    let apply = |network: &Network, url: &str| {
        let mut request = base(url);
        network.apply(&mut request, &root).map(|()| request)
    };
    let error = apply(&network, "https://api.bank.test/").unwrap_err();
    assert_eq!(error.code, "network-secret-missing");

    let scope = uf_vars::Scope::new(uf_vars::ScopeKind::Environment, "dev")
        .with_secret("clientPass", "s1")
        .with_secret("proxyPass", "s2");
    network.read_secrets(&uf_core::variables::LoadedVariables {
        resolver: uf_vars::Resolver::new(vec![scope]),
        active_environment: None,
        active_environment_id: None,
        missing_secrets: Vec::new(),
    });
    let bank = apply(&network, "https://api.bank.test/").unwrap();
    assert_eq!(
        bank.ca_files,
        [root.join("certs/a.pem"), root.join("certs/b.pem")]
    );
    let cert = bank.client_cert.unwrap();
    assert_eq!(cert.pfx, Some(root.join("certs/client.p12")));
    assert_eq!(cert.passphrase.as_deref(), Some("s1"));
    let password = bank.proxy.unwrap().auth.unwrap().password;
    assert_eq!(password.as_deref(), Some("s2"));

    // Un autre hôte ne reçoit pas le certificat ; `none` dans la requête l'emporte.
    let mut other = base("https://example.test/");
    other.settings.proxy = Some("none".into());
    network.apply(&mut other, &root).unwrap();
    assert_eq!((other.client_cert, other.proxy), (None, None));
}

#[test]
fn expired_and_self_signed_certificates_are_classified() {
    let server = TestServer::start_tls_suite().unwrap();
    let engine = HttpEngine::start();
    let mut expired = base(&format!("{}/anything", server.expired_url().unwrap()));
    expired.ca_files = vec![ca_cert()];
    let error = try_send(&engine, expired).unwrap_err();
    assert_eq!(error.code, "tls-expired", "{error:?}");

    let mut selfsigned = base(&format!("{}/anything", server.selfsigned_url().unwrap()));
    selfsigned.ca_files = vec![ca_cert()];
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
    request.ca_files = vec![ca_cert()];
    request.proxy = Some(proxy(&proxied, Vec::new()));
    request.headers.push(Header::new("X-Test-Proxy", "yes"));
    assert_eq!(try_send(&engine, request).unwrap().0.status, 200);
    let log: serde_json::Value =
        serde_json::from_str(&server.admin("GET", "/proxy-log", None).unwrap().body).unwrap();
    assert_eq!(log["entries"].as_array().unwrap().len(), 1, "{log}");
    assert_eq!(log["entries"][0]["host"], "127.0.0.1");

    server.admin("DELETE", "/proxy-log", None).unwrap();
    let mut direct = base(&target);
    direct.ca_files = vec![ca_cert()];
    direct.proxy = Some(proxy(&proxied, vec!["127.0.0.1"]));
    assert_eq!(try_send(&engine, direct).unwrap().0.status, 200);
    let log: serde_json::Value =
        serde_json::from_str(&server.admin("GET", "/proxy-log", None).unwrap().body).unwrap();
    assert!(
        log["entries"].as_array().unwrap().is_empty(),
        "hôte exclu passé par le proxy : {log}"
    );
}
