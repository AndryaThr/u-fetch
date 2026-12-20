use uf_testkit::TestServer;

#[test]
fn starts_resets_and_stops_an_instance_per_test() {
    let server = TestServer::start_with_env(&[("PRODUCT_COUNT", "42")]).expect("démarrage");
    assert!(server.url().starts_with("http://127.0.0.1:"));

    let config = server.admin("GET", "/config", None).unwrap();
    assert_eq!(config.status, 200);
    assert!(
        config.body.contains("\"productCount\": 42"),
        "{}",
        config.body
    );

    let patched = server
        .admin("PATCH", "/config", Some(r#"{"latencyMs":5}"#))
        .unwrap();
    assert_eq!(patched.status, 200);
    server.reset().unwrap();
    let config = server.admin("GET", "/config", None).unwrap();
    assert!(config.body.contains("\"latencyMs\": 0"));

    let addr = server.url().trim_start_matches("http://").to_owned();
    drop(server);
    assert!(
        std::net::TcpStream::connect(addr).is_err(),
        "instance arrêtée"
    );
}

#[test]
fn instances_use_distinct_free_ports() {
    let a = TestServer::start().unwrap();
    let b = TestServer::start().unwrap();
    assert_ne!(a.url(), b.url());
}

#[test]
fn serves_https_with_the_test_ca() {
    let server = TestServer::start_https().unwrap();
    let url = server.https_url().expect("URL https");
    assert!(url.starts_with("https://127.0.0.1:"));
    assert!(uf_testkit::ca_cert().exists());
}
