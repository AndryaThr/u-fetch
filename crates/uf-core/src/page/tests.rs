use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::*;

/// Serveur d'essai : chemin → en-têtes et corps. Garde ce qu'il a reçu.
struct Site {
    url: Url,
    seen: Arc<Mutex<Vec<String>>>,
}

fn site(files: &[(&str, &str, &[u8])]) -> Site {
    let files: HashMap<String, (String, Vec<u8>)> = files
        .iter()
        .map(|(path, head, body)| ((*path).into(), ((*head).into(), body.to_vec())))
        .collect();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let files = Arc::new(files);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (files, log) = (files.clone(), log.clone());
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let mut request = String::new();
                while let Some(Ok(line)) = lines.next() {
                    if line.is_empty() {
                        break;
                    }
                    request.push_str(&line);
                    request.push('\n');
                }
                let path = request.split(' ').nth(1).unwrap_or("").to_owned();
                log.lock().unwrap().push(request);
                let (status, head, body) = match files.get(&path) {
                    Some((head, body)) if head.starts_with("Location") => {
                        ("302 Found", head.clone(), body.clone())
                    }
                    Some((head, body)) => ("200 OK", format!("Content-Type: {head}"), body.clone()),
                    None => ("404 Not Found", "Content-Type: text/plain".into(), vec![]),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\n{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            });
        }
    });
    Site {
        url: Url::parse(&url).unwrap(),
        seen,
    }
}

fn direct(url: &Url) -> Result<ResolvedRequest, CoreError> {
    let mut request = crate::send::plain("GET", url.as_str())?;
    request.settings.proxy = Some("none".into());
    request.settings.follow_redirects = Some(false);
    Ok(request)
}

#[test]
fn a_page_receives_its_images_styles_and_fonts() {
    let site = site(&[
        ("/site/a.png", "image/png", b"PNG"),
        (
            "/site/css/main.css",
            "text/css",
            b"@import 'more.css' print;\nbody{background:url(../a.png)}\n@font-face{src:url(\"f.woff2?x\")}",
        ),
        ("/site/css/more.css", "text/css", b"p{color:red}"),
        ("/site/css/f.woff2?x", "font/woff2", b"FONT"),
        ("/old.png", "Location: /site/a.png", b""),
    ]);
    let html = r##"<base href="/site/"><link rel=stylesheet href="css/main.css">
<img src="a.png" srcset="b.png 2x"><img src="/old.png"><img src="/absent.png?a=1&amp;b=2">
<div style="background:url(a.png)"></div><style>i{background:url('a.png')}</style>
<svg><use href="#x"></use></svg><script src="app.js"></script>"##;
    let page = Page {
        html,
        url: &site.url,
    };
    let preview = load(&page, &direct).unwrap();
    let image = "data:image/png;base64,UE5H";
    assert_eq!(preview.html.matches(image).count(), 5, "{}", preview.html);
    assert!(preview.html.contains("@media print{p{color:red}"));
    assert!(
        preview
            .html
            .contains("url(\"data:font/woff2;base64,Rk9OVA==\")")
    );
    assert!(!preview.html.contains("srcset"));
    let failed: Vec<_> = preview
        .resources
        .iter()
        .filter(|one| one.error.is_some())
        .collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].status, Some(404));
    assert!(failed[0].url.ends_with("/absent.png?a=1&b=2"));

    let seen = site.seen.lock().unwrap().join("\n").to_ascii_lowercase();
    assert!(!seen.contains("app.js"), "un script n'est jamais demandé");
    assert!(!seen.contains("cookie:") && !seen.contains("authorization:"));
}

#[test]
fn a_public_page_reaches_nothing_local() {
    let local = site(&[("/a.png", "image/png", b"PNG")]);
    let port = local.url.port().unwrap();
    let html = format!(
        "<img src=http://127.0.0.1:{port}/a.png><img src=http://localhost:{port}/a.png>\
         <img src=http://[::ffff:127.0.0.1]:{port}/a.png><img src=http://cdn.test:{port}/a.png>\
         <img src=file:///etc/passwd>"
    );
    let page = Page {
        html: &html,
        url: &Url::parse("http://203.0.113.5/").unwrap(),
    };
    // Un nom public qui désigne cette machine.
    let request = |url: &Url| {
        let mut request = direct(url)?;
        request.settings.dns_overrides = vec![DnsOverride {
            host: "cdn.test".into(),
            address: "127.0.0.1".into(),
            extra: Default::default(),
        }];
        Ok(request)
    };
    let preview = load(&page, &request).unwrap();
    let codes: Vec<_> = preview
        .resources
        .iter()
        .map(|one| one.error.as_ref().map(|error| error.code.as_str()))
        .collect();
    assert_eq!(codes, vec![Some("page-address-local"); 4]);
    assert!(local.seen.lock().unwrap().is_empty(), "rien n'est parti");
}

#[test]
fn addresses_are_ranked_from_near_to_far() {
    for (text, expected) in [
        ("127.0.0.1", Reach::Machine),
        ("0.0.0.0", Reach::Machine),
        ("::1", Reach::Machine),
        ("::ffff:127.0.0.1", Reach::Machine),
        ("64:ff9b::7f00:1", Reach::Machine),
        ("10.1.2.3", Reach::Network),
        ("169.254.169.254", Reach::Network),
        ("100.64.0.1", Reach::Network),
        ("fe80::1", Reach::Network),
        ("fd00::1", Reach::Network),
        ("2002:c0a8:0101::1", Reach::Network),
        ("8.8.8.8", Reach::Public),
        ("2606:4700::1111", Reach::Public),
    ] {
        assert_eq!(reach(text.parse().unwrap()), expected, "{text}");
    }
    assert!(local_name("routeur") && local_name("nas.local") && !local_name("example.com"));
}

#[test]
fn a_hostile_sheet_cannot_leave_its_place() {
    let base = Url::parse("http://a.test/").unwrap();
    let html = "<link rel=stylesheet href=x.css><p style='background:url(b.png)'>";
    let out = html::complete(html, &base, &mut |_, kind| {
        Some(match kind {
            ResourceKind::Style => "</style><script>alert(1)</script>".into(),
            _ => "data:image/png;base64,AA==".into(),
        })
    })
    .unwrap();
    assert!(!out.contains("</style><script>"), "{out}");
    assert!(out.contains(r#"style="background:url(&quot;data:image/png;base64,AA==&quot;)""#));

    // Feuilles mal fermées ou coupées au milieu d'un caractère : jamais de panique.
    for text in [
        "url(",
        "@import",
        "@import url(",
        "\"é",
        "a\\",
        "a\\é",
        "/*",
        "url('é",
        "@import \"x\" layer(",
    ] {
        css::rewrite(text, &base, &mut |_, _| None);
    }
}

#[test]
fn an_import_loop_stops() {
    let site = site(&[("/a.css", "text/css", b"@import '/a.css';b{color:red}")]);
    let page = Page {
        html: "<link rel=stylesheet href=/a.css>",
        url: &site.url,
    };
    let preview = load(&page, &direct).unwrap();
    assert_eq!(preview.resources.len(), 1);
    assert!(preview.html.contains("b{color:red}"));
}

#[test]
fn text_follows_its_declared_encoding() {
    assert_eq!(decode("text/html; charset=iso-8859-1", b"\xe9t\xe9"), "été");
    assert_eq!(
        decode("text/html", b"<meta charset=\"windows-1252\">\xe9"),
        "<meta charset=\"windows-1252\">é"
    );
    assert_eq!(decode("text/html", "é".as_bytes()), "é");
}
