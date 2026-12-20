//! Spike libcurl : build statique, HTTP/2 sur TLS, timings et callback de debug.

use std::path::Path;
use std::time::Duration;

use curl::easy::{Easy2, Handler, HttpVersion, InfoType, SslOpt, WriteError};

/// Résultat d'un envoi.
#[derive(Debug, Default)]
pub struct Report {
    pub status: u32,
    /// Ligne de statut brute (`HTTP/2 200`).
    pub status_line: String,
    pub body: Vec<u8>,
    /// Événements de la callback de debug (texte, en-têtes, TLS…), pour la vue brute.
    pub debug: Vec<(String, String)>,
    pub dns: Duration,
    pub tcp: Duration,
    pub tls: Duration,
    pub ttfb: Duration,
    pub total: Duration,
}

#[derive(Default)]
struct Collector {
    body: Vec<u8>,
    status_line: Option<String>,
    debug: Vec<(String, String)>,
}

impl Handler for Collector {
    fn write(&mut self, data: &[u8]) -> Result<usize, WriteError> {
        self.body.extend_from_slice(data);
        Ok(data.len())
    }

    fn header(&mut self, data: &[u8]) -> bool {
        let line = String::from_utf8_lossy(data);
        if line.starts_with("HTTP/") {
            self.status_line = Some(line.trim_end().to_owned());
        }
        true
    }

    fn debug(&mut self, kind: InfoType, data: &[u8]) {
        let kind = match kind {
            InfoType::Text => "text",
            InfoType::HeaderIn => "header-in",
            InfoType::HeaderOut => "header-out",
            InfoType::DataIn => "data-in",
            InfoType::DataOut => "data-out",
            InfoType::SslDataIn => "ssl-in",
            InfoType::SslDataOut => "ssl-out",
            _ => "other",
        };
        let text = if kind.starts_with("ssl") {
            format!("{} octets", data.len())
        } else {
            String::from_utf8_lossy(data).into_owned()
        };
        self.debug.push((kind.to_owned(), text));
    }
}

/// GET avec HTTP/2 négocié par ALPN, en faisant confiance à la CA `ca` (PEM).
pub fn get(url: &str, ca: Option<&Path>) -> Result<Report, curl::Error> {
    let mut easy = Easy2::new(Collector::default());
    easy.url(url)?;
    easy.http_version(HttpVersion::V2TLS)?;
    easy.verbose(true)?;
    if let Some(ca) = ca {
        easy.cainfo(ca)?;
        // CA locale sans liste de révocation (Schannel la vérifie par défaut).
        easy.ssl_options(SslOpt::new().no_revoke(true))?;
    }
    easy.perform()?;
    let report = Report {
        status: easy.response_code()?,
        dns: easy.namelookup_time()?,
        tcp: easy.connect_time()?,
        tls: easy.appconnect_time()?,
        ttfb: easy.starttransfer_time()?,
        total: easy.total_time()?,
        ..Report::default()
    };
    let collector = easy.get_mut();
    Ok(Report {
        status_line: collector.status_line.take().unwrap_or_default(),
        body: std::mem::take(&mut collector.body),
        debug: std::mem::take(&mut collector.debug),
        ..report
    })
}

/// Version de libcurl et options de build (TLS, nghttp2…).
pub fn version() -> String {
    let v = curl::Version::get();
    format!(
        "libcurl {} ; TLS {} ; nghttp2 {} ; http2 {} ; ntlm {}",
        v.version(),
        v.ssl_version().unwrap_or("aucun"),
        v.nghttp2_version().unwrap_or("absent"),
        v.feature_http2(),
        v.feature_ntlm()
    )
}
