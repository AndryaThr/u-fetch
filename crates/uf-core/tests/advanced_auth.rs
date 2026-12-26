//! Authentifications avancées de bout en bout contre le backend de test (plan 28).

use std::time::Duration;

use uf_auth::oauth2::{OAuth2Config, code_challenge, code_verifier, parse_tokens, state};
use uf_core::exec::auth::{AuthContext, apply_auth};
use uf_core::exec::{ExecEvent, Header, HttpEngine, RequestBody, ResolvedRequest};
use uf_model::auth::AuthConfig;
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode};
use uf_model::settings::RequestDefaults;
use uf_testkit::TestServer;

fn request(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        headers: Vec::new(),
        body: RequestBody::None,
        settings: RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap(),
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

fn send(engine: &HttpEngine, request: ResolvedRequest) -> (uf_core::exec::ResponseMeta, Vec<u8>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let id = engine.send(request, move |event| {
        let _ = tx.send(event);
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            ExecEvent::Done { meta } => {
                let body = engine.store().read(id, 0, u64::MAX).unwrap().unwrap();
                return (meta, body);
            }
            ExecEvent::Failed { error } => panic!("{error}"),
            _ => {}
        }
    }
}

fn form(pairs: &[(String, String)]) -> RequestBody {
    let text = pairs
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                uf_auth::oauth1::encode(key),
                uf_auth::oauth1::encode(value)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    RequestBody::Bytes(text.into_bytes())
}

fn post_form(engine: &HttpEngine, url: &str, pairs: Vec<(String, String)>) -> (u16, Vec<u8>) {
    let mut req = request("POST", url);
    req.headers.push(Header::new(
        "Content-Type",
        "application/x-www-form-urlencoded",
    ));
    req.body = form(&pairs);
    let (meta, body) = send(engine, req);
    (meta.status, body)
}

fn map(entries: &[(&str, &str)]) -> Map {
    Map(entries
        .iter()
        .map(|(key, value)| ((*key).to_owned(), Node::string((*value).to_owned())))
        .collect())
}

fn oauth2(entries: &[(&str, &str)]) -> OAuth2Config {
    let mut all = entries.to_vec();
    all.push(("type", "oauth2"));
    OAuth2Config::from_map(&map(&all)).unwrap()
}

fn header(meta: &uf_core::exec::ResponseMeta, name: &str) -> String {
    meta.headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case(name))
        .map(|header| header.value.clone())
        .unwrap_or_default()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn userinfo(engine: &HttpEngine, base: &str, token: &str) -> u16 {
    let mut req = request("GET", &format!("{base}/oauth/userinfo"));
    req.headers
        .push(Header::new("Authorization", format!("Bearer {token}")));
    send(engine, req).0.status
}

#[test]
fn every_oauth2_flow_works_end_to_end_and_refresh_rotates_tokens() {
    let server = TestServer::start().unwrap();
    let engine = HttpEngine::start();
    let base = server.url();
    let redirect = "http://127.0.0.1:9/callback";
    let config = oauth2(&[
        ("grant", "authorization_code"),
        ("authUrl", &format!("{base}/oauth/authorize")),
        ("tokenUrl", &format!("{base}/oauth/token")),
        ("clientId", "public-client"),
        ("pkce", "true"),
        ("redirectUri", redirect),
        ("scope", "read"),
    ]);
    let verifier = code_verifier().unwrap();
    let challenge = code_challenge(&verifier);
    let wanted_state = state().unwrap();
    let url = config
        .authorize_url(&wanted_state, Some(&challenge), redirect)
        .unwrap();
    let mut browser = request("GET", &url);
    browser.settings.follow_redirects = Some(false);
    let (redirect_meta, _) = send(&engine, browser);
    assert_eq!(redirect_meta.status, 302);
    let location = url::Url::parse(&header(&redirect_meta, "location")).unwrap();
    let query: std::collections::HashMap<_, _> = location.query_pairs().into_owned().collect();
    assert_eq!(
        query.get("state").map(String::as_str),
        Some(wanted_state.as_str())
    );
    let code = query.get("code").unwrap().clone();
    let (status, body) = post_form(
        &engine,
        &format!("{base}/oauth/token"),
        config
            .token_form(Some(&code), Some(&verifier), None, None)
            .unwrap(),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let tokens = parse_tokens(&body, now_ms()).unwrap();
    assert_eq!(userinfo(&engine, base, &tokens.access_token), 200);
    let refresh = tokens.refresh_token.clone().unwrap();
    let (status, body) = post_form(
        &engine,
        &format!("{base}/oauth/token"),
        config.refresh_form(&refresh),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let refreshed = parse_tokens(&body, now_ms()).unwrap();
    assert_ne!(refreshed.access_token, tokens.access_token);
    assert_ne!(refreshed.refresh_token.as_deref(), Some(refresh.as_str()));
    assert_eq!(userinfo(&engine, base, &refreshed.access_token), 200);
    // L'ancien refresh token est révoqué.
    let (status, _) = post_form(
        &engine,
        &format!("{base}/oauth/token"),
        config.refresh_form(&refresh),
    );
    assert_eq!(status, 400);

    // Flux client_credentials.
    let config = oauth2(&[
        ("grant", "client_credentials"),
        ("tokenUrl", &format!("{base}/oauth/token")),
        ("clientId", "demo-client"),
        ("clientSecret", "demo-secret"),
        ("scope", "api"),
    ]);
    let (status, body) = post_form(
        &engine,
        &format!("{base}/oauth/token"),
        config.token_form(None, None, None, None).unwrap(),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let tokens = parse_tokens(&body, now_ms()).unwrap();
    assert_eq!(userinfo(&engine, base, &tokens.access_token), 200);

    // Flux password.
    let config = oauth2(&[
        ("grant", "password"),
        ("tokenUrl", &format!("{base}/oauth/token")),
        ("clientId", "demo-client"),
        ("clientSecret", "demo-secret"),
        ("username", "ada"),
        ("password", "lovelace"),
    ]);
    let (status, body) = post_form(
        &engine,
        &format!("{base}/oauth/token"),
        config.token_form(None, None, None, None).unwrap(),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let tokens = parse_tokens(&body, now_ms()).unwrap();
    assert_eq!(userinfo(&engine, base, &tokens.access_token), 200);

    // Flux device_code et polling.
    let config = oauth2(&[
        ("grant", "device_code"),
        ("tokenUrl", &format!("{base}/oauth/token")),
        ("deviceUrl", &format!("{base}/oauth/device/code")),
        ("clientId", "public-client"),
        ("scope", "read"),
    ]);
    let (status, body) = post_form(
        &engine,
        &format!("{base}/oauth/device/code"),
        config.device_form(),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let device: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let device_code = device["device_code"].as_str().unwrap().to_owned();
    let (status, body) = post_form(
        &engine,
        &format!("{base}/oauth/token"),
        config
            .token_form(None, None, None, Some(&device_code))
            .unwrap(),
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let tokens = parse_tokens(&body, now_ms()).unwrap();
    assert!(tokens.refresh_token.is_some());

    // Flux implicite : jeton dans le fragment de la redirection.
    let config = oauth2(&[
        ("grant", "implicit"),
        ("authUrl", &format!("{base}/oauth/authorize")),
        ("clientId", "public-client"),
        ("redirectUri", redirect),
        ("scope", "read"),
    ]);
    let url = config
        .authorize_url("implicit-state", None, redirect)
        .unwrap();
    let mut browser = request("GET", &url);
    browser.settings.follow_redirects = Some(false);
    let (meta, _) = send(&engine, browser);
    assert_eq!(meta.status, 302);
    let location = url::Url::parse(&header(&meta, "location")).unwrap();
    let fragment: std::collections::HashMap<_, _> =
        url::form_urlencoded::parse(location.fragment().unwrap().as_bytes())
            .into_owned()
            .collect();
    assert_eq!(
        fragment.get("state").map(String::as_str),
        Some("implicit-state")
    );
    let token = fragment.get("access_token").unwrap();
    assert_eq!(userinfo(&engine, base, token), 200);
}

fn signed(mut req: ResolvedRequest, auth: AuthConfig) -> (u16, Vec<u8>) {
    apply_auth(&mut req, &auth, &AuthContext::default()).unwrap();
    let engine = HttpEngine::start();
    let (meta, body) = send(&engine, req);
    (meta.status, body)
}

#[test]
fn each_signature_passes_backend_verification() {
    let server = TestServer::start().unwrap();
    let base = server.url();

    let oauth1 = AuthConfig::OAuth1(map(&[
        ("consumerKey", "ufetch-key"),
        ("consumerSecret", "ufetch-secret"),
        ("token", "ufetch-token"),
        ("tokenSecret", "ufetch-token-secret"),
        ("signatureMethod", "HMAC-SHA1"),
    ]));
    let (status, body) = signed(
        request("GET", &format!("{base}/verify/oauth1?a=1&b=two")),
        oauth1,
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));

    let aws = AuthConfig::AwsV4(map(&[
        ("accessKey", "AKIDEXAMPLE"),
        ("secretKey", "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY"),
        ("region", "us-east-1"),
        ("service", "execute-api"),
    ]));
    let (status, body) = signed(
        request("GET", &format!("{base}/verify/sigv4?z=last&a=first")),
        aws,
    );
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));

    let hawk = AuthConfig::Hawk(map(&[
        ("id", "ufetch"),
        ("key", "ufetch-hawk-key"),
        ("algorithm", "sha256"),
    ]));
    let mut hawk_req = request("POST", &format!("{base}/verify/hawk?x=1"));
    hawk_req
        .headers
        .push(Header::new("Content-Type", "application/json"));
    hawk_req.body = RequestBody::Bytes(br#"{"hello":"world"}"#.to_vec());
    let (status, body) = signed(hawk_req, hawk);
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));

    let edge = AuthConfig::EdgeGrid(map(&[
        ("clientToken", "ufetch-client"),
        ("clientSecret", "dWZldGNoLWVkZ2VncmlkLXNlY3JldA=="),
        ("accessToken", "ufetch-access"),
        ("headersToSign", "x-test"),
    ]));
    let mut edge_req = request("GET", &format!("{base}/verify/edgegrid?x=1"));
    edge_req.headers.push(Header::new("X-Test", "Hello  World"));
    let (status, body) = signed(edge_req, edge);
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));

    let jwt = AuthConfig::Jwt(map(&[
        ("algorithm", "HS256"),
        ("secret", "ufetch-jwt-secret"),
        ("payload", r#"{"sub":"ada","role":"admin"}"#),
    ]));
    let (status, body) = signed(request("GET", &format!("{base}/verify/jwt")), jwt);
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
}

#[test]
fn advanced_auth_configs_roundtrip_as_typed_variants() {
    let node = uf_store::yaml::parse("type: oauth2\ngrant: authorization_code\nclientId: demo\n")
        .unwrap()
        .root;
    let auth = AuthConfig::from_node(node, "auth").unwrap();
    assert_eq!(auth.kind_code(), "oauth2");
    assert!(matches!(auth, AuthConfig::OAuth2(_)));
    let Node::Map(map) = auth.to_node() else {
        panic!("mapping attendu")
    };
    assert!(map.get("type").is_some());
}

#[test]
fn ntlm_answers_the_server_challenge() {
    let server = TestServer::start().unwrap();
    let url = format!("{}/verify/ntlm", server.url());
    let login = |password: &str| {
        let auth = AuthConfig::Ntlm(map(&[
            ("username", "ada"),
            ("password", password),
            ("domain", "UFETCH"),
        ]));
        signed(request("GET", &url), auth)
    };
    let (status, body) = login("Passw0rd");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    assert_eq!(login("autre").0, 401);
}
