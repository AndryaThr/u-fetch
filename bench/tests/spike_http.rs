//! Spike libcurl (plan 02) : GET HTTPS en HTTP/2, timings et callback de debug.

use uf_bench::spikes::http;
use uf_testkit::{TestServer, ca_cert};

#[test]
fn https_get_negotiates_http2_with_timings_and_debug() {
    println!("{}", http::version());
    let server = TestServer::start_https().unwrap();
    let url = format!("{}/anything/spike?x=1", server.https_url().unwrap());
    let report = http::get(&url, Some(&ca_cert())).unwrap();

    assert_eq!(report.status, 200);
    assert!(
        report.status_line.starts_with("HTTP/2"),
        "{}",
        report.status_line
    );
    assert!(String::from_utf8_lossy(&report.body).contains("\"path\": \"/anything/spike\""));
    // Timings ordonnés : DNS ≤ TCP ≤ TLS ≤ TTFB ≤ total.
    assert!(report.dns <= report.tcp && report.tcp <= report.tls);
    assert!(report.tls <= report.ttfb && report.ttfb <= report.total);
    assert!(
        report.tls > report.tcp,
        "la poignée de main TLS prend du temps"
    );
    // La callback de debug voit la négociation ALPN et les en-têtes envoyés.
    assert!(
        report
            .debug
            .iter()
            .any(|(k, t)| k == "text" && t.contains("ALPN"))
    );
    assert!(
        report
            .debug
            .iter()
            .any(|(k, t)| k == "header-out" && t.contains(":path")
                || k == "header-out" && t.starts_with("GET /anything/spike"))
    );
    println!(
        "dns {:?} tcp {:?} tls {:?} ttfb {:?} total {:?}",
        report.dns, report.tcp, report.tls, report.ttfb, report.total
    );
}

#[test]
fn rejects_an_untrusted_certificate() {
    let server = TestServer::start_https().unwrap();
    let url = format!("{}/health", server.https_url().unwrap());
    assert!(
        http::get(&url, None).is_err(),
        "la CA de test n'est pas de confiance par défaut"
    );
}
