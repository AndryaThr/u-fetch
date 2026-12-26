//! L'application envoie un feedback au vrai serveur, par son vrai moteur HTTP.

use std::net::SocketAddr;

use u_fetch_api::config::Config;
use u_fetch_api::server;
use u_fetch_api::state::Site;
use uf_core::feedback::send_to;
use uf_model::feedback::{FeedbackDraft, FeedbackKind};

fn draft(title: &str) -> FeedbackDraft {
    FeedbackDraft {
        kind: FeedbackKind::Bug,
        title: title.into(),
        message: "Accents, « guillemets » et \u{1f600}".into(),
        steps: "1. Ouvrir".into(),
        expected: String::new(),
        actual: String::new(),
        email: "a@example.com".into(),
        technical: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_application_and_the_server_understand_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open(Config {
        origin: "https://u-fetch.example".into(),
        data: dir.path().into(),
        addr: "127.0.0.1:0".parse().unwrap(),
        secret: "0123456789abcdefghijklmnopqrstuv".into(),
        versions: dir.path().join("versions.json"),
        max_bytes: 10_000_000,
    })
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    let app = server::router(site.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let running = tokio::spawn(async move { axum::serve(listener, app).await });

    let send = |title: &'static str, email: &'static str, server: String| {
        tokio::task::spawn_blocking(move || {
            let engine = uf_exec::HttpEngine::start();
            let draft = FeedbackDraft {
                email: email.into(),
                ..draft(title)
            };
            send_to(&engine, &server, draft, 5_000)
        })
    };
    let receipt = send("Un", "a@example.com", server.clone())
        .await
        .unwrap()
        .unwrap();
    let ticket = receipt.ticket.clone();
    let (message, source, version): (String, String, String) = site
        .db(move |conn| {
            Ok(conn.query_row(
                "SELECT message, source, version FROM feedback WHERE ticket = ?1",
                [ticket],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?)
        })
        .await
        .unwrap();
    assert_eq!(message, "Accents, « guillemets » et \u{1f600}");
    assert_eq!((source.as_str(), version.as_str()), ("desktop", ""));

    for (title, email, code) in [
        ("Un", "", "feedback-already-received"),
        ("Deux", "faux", "feedback-email"),
    ] {
        let error = send(title, email, server.clone())
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(error.code, code);
    }
    for title in ["Trois", "Quatre"] {
        send(title, "", server.clone()).await.unwrap().unwrap();
    }
    let error = send("Cinq", "", server.clone()).await.unwrap().unwrap_err();
    assert_eq!(error.code, "feedback-wait");
    running.abort();
    let _ = running.await;
    let gone = send("Six", "", "http://127.0.0.1:9".into()).await.unwrap();
    assert_eq!(gone.unwrap_err().code, "feedback-unreachable");
}
