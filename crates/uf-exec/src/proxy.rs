//! Proxy d'un envoi : exclusions par motif et réglages du système.
//!
//! libcurl ne connaît du « système » que les variables `*_PROXY`. Sous Windows,
//! le proxy et le script PAC des paramètres réseau sont donc lus ici.

/// `text` correspond à `pattern`, où `*` vaut n'importe quelle suite.
fn glob(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((start, rest)) => text.strip_prefix(start).is_some_and(|tail| {
            (0..=tail.len()).any(|i| tail.is_char_boundary(i) && glob(rest, &tail[i..]))
        }),
    }
}

/// Valeur de `CURLOPT_NOPROXY`. libcurl n'y admet pas `*` : `*.x` devient `.x`
/// (valable aussi après une redirection), et l'hôte demandé est ajouté tel quel
/// si un autre motif le désigne.
pub(crate) fn exclusions<'a>(patterns: impl IntoIterator<Item = &'a str>, url: &str) -> String {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let mut out = Vec::new();
    let mut excluded = false;
    for pattern in patterns {
        let pattern = pattern.trim().to_ascii_lowercase();
        match pattern.strip_prefix("*.") {
            _ if pattern.is_empty() => {}
            _ if pattern == "*" => return pattern,
            // Windows : noms sans point.
            _ if pattern == "<local>" => excluded |= !host.contains(['.', ':']),
            Some(suffix) if !suffix.contains('*') => out.push(format!(".{suffix}")),
            _ if pattern.contains('*') => excluded |= glob(&pattern, host),
            _ => out.push(pattern),
        }
    }
    if excluded {
        out.push(host.to_owned());
    }
    out.join(",")
}

/// Proxy du système pour une URL, et ses exclusions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SystemProxy {
    pub url: String,
    pub exclude: Vec<String>,
}

/// `None` : aucun proxy, ou variables `*_PROXY` que libcurl lit lui-même.
#[cfg(not(windows))]
pub(crate) fn system(_url: &str) -> Option<SystemProxy> {
    None
}

#[cfg(windows)]
pub(crate) use windows::system;

/// Choisit dans une liste Windows (`hôte:port`, ou `http=…;https=…;socks=…`).
#[cfg_attr(not(windows), allow(dead_code))]
fn pick(list: &str, scheme: &str) -> Option<String> {
    let entries = || {
        list.split([';', ' '])
            .map(str::trim)
            .filter(|e| !e.is_empty())
    };
    let named = |name: &str| {
        entries().find_map(|entry| {
            let (key, value) = entry.split_once('=')?;
            key.eq_ignore_ascii_case(name).then(|| value.to_owned())
        })
    };
    named(scheme)
        .or_else(|| entries().find(|e| !e.contains('=')).map(str::to_owned))
        // Windows ne parle que SOCKS 4 ; la résolution du nom reste au proxy.
        .or_else(|| named("socks").map(|value| format!("socks4a://{value}")))
}

#[cfg(windows)]
mod windows {
    #![allow(unsafe_code)]

    use std::ptr::null;

    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_AUTOPROXY_CONFIG_URL, WINHTTP_AUTOPROXY_OPTIONS,
        WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_PROXY_INFO, WinHttpCloseHandle,
        WinHttpGetIEProxyConfigForCurrentUser, WinHttpGetProxyForUrl, WinHttpOpen,
        WinHttpSetTimeouts,
    };

    use super::{SystemProxy, pick};

    pub(crate) fn system(url: &str) -> Option<SystemProxy> {
        const VARIABLES: [&str; 3] = ["http_proxy", "https_proxy", "all_proxy"];
        // Sous Windows, le nom d'une variable ne distingue pas la casse.
        if VARIABLES
            .iter()
            .any(|name| std::env::var_os(name).is_some())
        {
            return None;
        }
        let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        // SAFETY: `config` est valide ; ses chaînes sont copiées et libérées par `take`.
        let (script, proxy, bypass) = unsafe {
            if WinHttpGetIEProxyConfigForCurrentUser(&mut config) == 0 {
                return None;
            }
            (
                take(config.lpszAutoConfigUrl),
                take(config.lpszProxy),
                take(config.lpszProxyBypass),
            )
        };
        // Un script illisible n'empêche pas l'envoi, comme dans les navigateurs.
        if let Some(answer) = script.and_then(|script| script_proxy(&script, url)) {
            return answer;
        }
        found(&proxy?, bypass.as_deref(), url)
    }

    fn found(list: &str, bypass: Option<&str>, url: &str) -> Option<SystemProxy> {
        let scheme = url.split_once("://")?.0.to_ascii_lowercase();
        // Windows n'envoie jamais la machine locale au proxy.
        let mut exclude: Vec<String> = ["localhost", "127.0.0.0/8", "::1"]
            .map(str::to_owned)
            .into();
        exclude.extend(
            bypass
                .unwrap_or_default()
                .split([';', ' '])
                .map(str::to_owned),
        );
        Some(SystemProxy {
            url: pick(list, &scheme)?,
            exclude,
        })
    }

    /// Réponse du script PAC pour `url` : `Some(None)` demande une connexion
    /// directe, `None` dit que le script n'a pas répondu.
    pub(super) fn script_proxy(script: &str, url: &str) -> Option<Option<SystemProxy>> {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (script, target) = (wide(script), wide(url));
        let mut options = WINHTTP_AUTOPROXY_OPTIONS {
            dwFlags: WINHTTP_AUTOPROXY_CONFIG_URL,
            lpszAutoConfigUrl: script.as_ptr(),
            fAutoLogonIfChallenged: 1,
            ..Default::default()
        };
        let mut info = WINHTTP_PROXY_INFO::default();
        // SAFETY: les chaînes finissent par zéro et vivent jusqu'à la fin des
        // appels ; la session est vérifiée puis fermée ; `take` libère les réponses.
        let (list, bypass) = unsafe {
            let session = WinHttpOpen(null(), WINHTTP_ACCESS_TYPE_NO_PROXY, null(), null(), 0);
            if session.is_null() {
                return None;
            }
            WinHttpSetTimeouts(session, 5_000, 5_000, 5_000, 5_000);
            let answered =
                WinHttpGetProxyForUrl(session, target.as_ptr(), &mut options, &mut info) != 0;
            WinHttpCloseHandle(session);
            if !answered {
                return None;
            }
            (take(info.lpszProxy), take(info.lpszProxyBypass))
        };
        Some(list.and_then(|list| found(&list, bypass.as_deref(), url)))
    }

    /// Copie une chaîne allouée par WinHTTP, puis la libère.
    unsafe fn take(text: *mut u16) -> Option<String> {
        if text.is_null() {
            return None;
        }
        // SAFETY: l'appelant fournit une chaîne finie par zéro, allouée par
        // `GlobalAlloc`, dont il ne se sert plus.
        unsafe {
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            GlobalFree(text.cast());
            (!out.is_empty()).then_some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusions_become_a_curl_list() {
        let list = ["localhost", "*.internal", "10.1.*", "<local>"];
        assert_eq!(
            exclusions(list, "https://a.example/"),
            "localhost,.internal"
        );
        assert_eq!(
            exclusions(list, "http://10.1.2.3:80/"),
            "localhost,.internal,10.1.2.3"
        );
        assert_eq!(
            exclusions(list, "http://intranet/"),
            "localhost,.internal,intranet"
        );
        assert_eq!(exclusions(["a", "*"], "http://b.c/"), "*");
    }

    #[test]
    fn windows_lists_are_read_per_scheme() {
        assert_eq!(pick("proxy:3128", "https").as_deref(), Some("proxy:3128"));
        let list = "http=a:1;https=b:2;socks=c:3";
        assert_eq!(pick(list, "https").as_deref(), Some("b:2"));
        assert_eq!(
            pick("ftp=a:1;socks=c:3", "http").as_deref(),
            Some("socks4a://c:3")
        );
        assert_eq!(pick("ftp=a:1", "http"), None);
    }

    /// Script servi par un petit serveur local : les réglages du poste ne sont ni
    /// lus ni modifiés.
    #[cfg(windows)]
    #[test]
    fn a_pac_script_chooses_the_proxy_of_each_host() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let script = format!(
            "http://127.0.0.1:{}/proxy.pac",
            listener.local_addr().unwrap().port()
        );
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let body = "function FindProxyForURL(url, host) { \
                    return host == 'direct.test' ? 'DIRECT' : 'PROXY proxy.test:3128'; }";
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ns-proxy-autoconfig\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let through = windows::script_proxy(&script, "http://api.test/").unwrap();
        assert_eq!(through.unwrap().url, "proxy.test:3128");
        let direct = windows::script_proxy(&script, "http://direct.test/");
        assert_eq!(direct, Some(None));
    }
}
