//! Requête effective : fusion défauts → collection → dossiers → requête, puis
//! conversion en [`ResolvedRequest`] pour le moteur HTTP.
//!
//! Ordre d'un envoi : fusion (ici), scripts pre-request (plan 26), templates
//! (plan 14), auth (plan 16), transfert.

use std::path::{Component, Path};

use serde::Serialize;
use uf_exec::{FormPart, Header, PartValue, RequestBody, ResolvedRequest};
use uf_model::CoreError;
use uf_model::collection::{Auth, Body, BodyType, FieldType, KeyValue, SoapVersion};
use uf_model::node::{Map, Node};
use uf_model::record::ToNode;
use uf_model::settings::RequestDefaults;
use uf_store::collection::read_file;
use uf_store::file::{Item, Kind};
use uf_store::index::ROOT_DIR;
use uf_store::storage::Storage;

use crate::settings::{self, Layer, SettingsStore};

/// Requête après fusion des dossiers et des réglages, avant variables et auth.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveRequest {
    pub method: String,
    /// URL avec les paramètres de chemin (`:id`) remplacés.
    pub url: String,
    /// Headers actifs ; un nom repris par une couche plus proche remplace l'ancien.
    pub headers: Vec<KeyValue>,
    pub body: Option<Body>,
    /// Auth la plus proche qui n'est pas `inherit`.
    pub auth: Option<Auth>,
    pub settings: RequestDefaults,
}

/// Header ajouté à l'envoi sans figurer dans la requête (grisé dans l'éditeur).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImplicitHeader {
    pub name: String,
    /// `None` : calculé au moment de l'envoi (boundary, taille d'un fichier).
    pub value: Option<String>,
}

/// Contenu d'un fichier de requête d'après un brouillon JSON de l'UI.
pub fn item_from_json(path: &str, value: &serde_json::Value) -> Result<Item, CoreError> {
    let kind = Kind::of(path)
        .filter(|k| matches!(k, Kind::Request | Kind::Soap))
        .ok_or_else(|| CoreError::new("item-unknown").arg("path", path))?;
    Item::from_node(kind, settings::from_json(value))
}

/// Brouillon JSON d'un fichier de requête.
pub fn item_to_json(item: &Item) -> serde_json::Value {
    settings::to_json(&item.to_node())
}

/// Dossiers `_folder.yaml` de la racine jusqu'au dossier de `path`.
fn folders(
    storage: &dyn Storage,
    path: &str,
) -> Result<Vec<uf_model::collection::Folder>, CoreError> {
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    let mut out = Vec::new();
    let mut current = String::new();
    for segment in dir.split('/').filter(|s| !s.is_empty()) {
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(segment);
        if !current.starts_with(ROOT_DIR) {
            continue;
        }
        let file = format!("{current}/_folder.yaml");
        if storage.exists(&file)
            && let Item::Folder(folder) = read_file(storage, &file)?.item
        {
            out.push(folder);
        }
    }
    Ok(out)
}

/// Ajoute les headers actifs de `layer` ; un nom déjà présent est remplacé.
fn merge_headers(into: &mut Vec<KeyValue>, layer: &[KeyValue]) {
    for header in layer.iter().filter(|h| h.enabled) {
        into.retain(|h| !h.name.eq_ignore_ascii_case(&header.name));
        into.push(header.clone());
    }
}

fn has_header(headers: &[KeyValue], name: &str) -> bool {
    headers.iter().any(|h| h.name.eq_ignore_ascii_case(name))
}

fn header(name: &str, value: impl Into<String>) -> KeyValue {
    KeyValue {
        name: name.to_owned(),
        value: Some(value.into()),
        enabled: true,
        description: None,
        extra: Map::new(),
    }
}

/// Remplace les segments `:nom` du chemin par la valeur du paramètre actif.
pub fn apply_path_params(url: &str, params: &[KeyValue]) -> String {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let (path, rest) = url.split_at(end);
    let start = path.find("://").map_or(0, |i| {
        path[i + 3..].find('/').map_or(path.len(), |j| i + 3 + j)
    });
    let (origin, path) = path.split_at(start);
    let replaced: Vec<String> = path
        .split('/')
        .map(|segment| {
            let value = segment.strip_prefix(':').and_then(|name| {
                params
                    .iter()
                    .find(|p| p.enabled && p.name == name)
                    .and_then(|p| p.value.clone())
                    .filter(|v| !v.is_empty())
            });
            value.unwrap_or_else(|| segment.to_owned())
        })
        .collect();
    format!("{origin}{}{rest}", replaced.join("/"))
}

/// Requête effective du fichier `path`, d'après son contenu `item` (le fichier
/// ou un brouillon). `settings` fournit les couches installation → CLI.
pub fn effective(
    storage: &dyn Storage,
    root: &Path,
    path: &str,
    item: &Item,
    settings: &SettingsStore,
) -> Result<EffectiveRequest, CoreError> {
    let folders = folders(storage, path)?;
    let wrap = |defaults: &RequestDefaults| {
        let mut map = Map::new();
        map.push("requestDefaults", defaults.to_node());
        Node::Map(map)
    };
    let mut layers: Vec<(Layer, Node)> = folders
        .iter()
        .filter_map(|f| f.settings.as_ref().map(|s| (Layer::Folder, wrap(s))))
        .collect();
    let own = match item {
        Item::Request(r) => r.settings.as_ref(),
        Item::Soap(r) => r.settings.as_ref(),
        _ => return Err(CoreError::new("item-unknown").arg("path", path)),
    };
    layers.extend(own.map(|s| (Layer::Request, wrap(s))));
    let resolved = settings.resolve_for(root, layers);
    let defaults = resolved
        .settings
        .request_defaults
        .clone()
        .ok_or_else(|| CoreError::new("settings-invalid"))?;

    let mut headers = Vec::new();
    merge_headers(&mut headers, &defaults.default_headers);
    for folder in &folders {
        merge_headers(&mut headers, &folder.headers);
    }
    let inherited = || {
        folders
            .iter()
            .rev()
            .filter_map(|f| f.auth.clone())
            .find(|a| a.kind != "inherit")
    };
    let pick_auth = |own: &Option<Auth>| match own {
        Some(a) if a.kind != "inherit" => Some(a.clone()),
        _ => inherited(),
    };

    Ok(match item {
        Item::Request(r) => {
            merge_headers(&mut headers, &r.headers);
            EffectiveRequest {
                method: r.method.trim().to_owned(),
                url: apply_path_params(r.url.trim(), &r.path_params),
                headers,
                body: r.body.clone().filter(|b| b.kind != BodyType::None),
                auth: pick_auth(&r.auth),
                settings: defaults,
            }
        }
        Item::Soap(r) => {
            merge_headers(&mut headers, &r.headers);
            let action = r.action.clone().unwrap_or_default();
            if !has_header(&headers, "content-type") {
                headers.push(header(
                    "Content-Type",
                    match r.soap_version {
                        SoapVersion::V11 => "text/xml; charset=utf-8".to_owned(),
                        SoapVersion::V12 => {
                            format!("application/soap+xml; charset=utf-8; action=\"{action}\"")
                        }
                    },
                ));
            }
            if r.soap_version == SoapVersion::V11 && !has_header(&headers, "soapaction") {
                headers.push(header("SOAPAction", format!("\"{action}\"")));
            }
            EffectiveRequest {
                method: "POST".to_owned(),
                url: r.url.trim().to_owned(),
                headers,
                body: Some(Body {
                    kind: BodyType::Xml,
                    content: Some(r.envelope.clone()),
                    src: None,
                    fields: Vec::new(),
                    extra: Map::new(),
                }),
                auth: None,
                settings: defaults,
            }
        }
        _ => unreachable!("vérifié plus haut"),
    })
}

/// Content-Type d'un body selon son type ; `None` pour form-data (boundary de libcurl).
fn content_type(kind: BodyType) -> Option<&'static str> {
    Some(match kind {
        BodyType::Json => "application/json",
        BodyType::Xml => "application/xml",
        BodyType::Text => "text/plain",
        BodyType::Html => "text/html",
        BodyType::Javascript => "application/javascript",
        BodyType::Urlencoded => "application/x-www-form-urlencoded",
        BodyType::Binary => "application/octet-stream",
        BodyType::Form | BodyType::None => return None,
    })
}

/// Encode une composante `application/x-www-form-urlencoded`.
fn form_encode(text: &str, out: &mut String) {
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
}

/// Body urlencoded des champs actifs.
fn urlencoded(fields: &[uf_model::collection::FormField]) -> String {
    let mut out = String::new();
    for f in fields.iter().filter(|f| f.enabled) {
        if !out.is_empty() {
            out.push('&');
        }
        form_encode(&f.name, &mut out);
        out.push('=');
        form_encode(f.value.as_deref().unwrap_or_default(), &mut out);
    }
    out
}

/// Encode les caractères qui ne peuvent pas figurer tels quels dans une URL
/// (espaces, non-ASCII…) ; les `%XX` existants sont gardés.
pub fn encode_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for byte in url.bytes() {
        if byte.is_ascii_graphic()
            && !matches!(
                byte,
                b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}'
            )
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn host_of(url: &str) -> Option<&str> {
    let rest = &url[url.find("://")? + 3..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    (!host.is_empty()).then_some(host)
}

/// Headers que l'envoi ajoute lui-même, s'ils ne sont pas déjà définis.
pub fn implicit_headers(request: &EffectiveRequest) -> Vec<ImplicitHeader> {
    let mut out = Vec::new();
    let mut add = |name: &str, value: Option<String>| {
        if !has_header(&request.headers, name) {
            out.push(ImplicitHeader {
                name: name.to_owned(),
                value,
            });
        }
    };
    if let Some(host) = host_of(&request.url) {
        add("Host", Some(host.to_owned()));
    }
    if let Some(agent) = request
        .settings
        .user_agent
        .clone()
        .filter(|a| !a.is_empty())
    {
        add("User-Agent", Some(agent));
    }
    add("Accept", Some("*/*".to_owned()));
    if request.settings.decompress.unwrap_or(true) {
        add("Accept-Encoding", Some(ACCEPT_ENCODING.to_owned()));
    }
    if let Some(body) = &request.body {
        match body.kind {
            BodyType::Form => add("Content-Type", None),
            kind => add("Content-Type", content_type(kind).map(str::to_owned)),
        }
        let length = match body.kind {
            BodyType::Urlencoded => Some(urlencoded(&body.fields).len()),
            BodyType::Form | BodyType::Binary => None,
            _ if body.src.is_some() => None,
            _ => Some(body.content.as_deref().unwrap_or_default().len()),
        };
        add("Content-Length", length.map(|n| n.to_string()));
    }
    out
}

/// `Accept-Encoding` envoyé par libcurl quand la décompression est active.
pub const ACCEPT_ENCODING: &str = "deflate, gzip";

/// Fichier référencé par la collection (`./collection/…`), qui doit y rester.
fn collection_file(root: &Path, src: &str) -> Result<std::path::PathBuf, CoreError> {
    let relative = Path::new(src);
    let mut depth = 0i32;
    for component in relative.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => depth -= 1,
            Component::RootDir | Component::Prefix(_) => depth = -1,
        }
        if depth < 0 {
            return Err(CoreError::new("http-body-outside").arg("path", src));
        }
    }
    Ok(root.join(relative))
}

/// Requête prête pour le moteur HTTP : URL encodée, headers implicites utiles
/// (User-Agent, Content-Type), body lu ou référencé.
pub fn resolve(request: &EffectiveRequest, root: &Path) -> Result<ResolvedRequest, CoreError> {
    if request.url.is_empty() {
        return Err(CoreError::new("http-url-missing"));
    }
    let mut headers: Vec<Header> = request
        .headers
        .iter()
        .map(|h| Header::new(&h.name, h.value.clone().unwrap_or_default()))
        .collect();
    for implicit in implicit_headers(request) {
        if matches!(implicit.name.as_str(), "User-Agent" | "Content-Type")
            && let Some(value) = implicit.value
        {
            headers.push(Header::new(implicit.name, value));
        }
    }
    let body = match &request.body {
        None => RequestBody::None,
        Some(b) => match b.kind {
            BodyType::None => RequestBody::None,
            BodyType::Urlencoded => RequestBody::Bytes(urlencoded(&b.fields).into_bytes()),
            BodyType::Form => RequestBody::Form(
                b.fields
                    .iter()
                    .filter(|f| f.enabled)
                    .map(|f| {
                        let value = match (f.kind, &f.src) {
                            (Some(FieldType::File), Some(src)) => {
                                PartValue::File(collection_file(root, src)?)
                            }
                            _ => PartValue::Text(f.value.clone().unwrap_or_default()),
                        };
                        Ok(FormPart {
                            name: f.name.clone(),
                            value,
                            content_type: f.content_type.clone(),
                        })
                    })
                    .collect::<Result<_, CoreError>>()?,
            ),
            _ => match (&b.src, &b.content) {
                (Some(src), _) => RequestBody::File(collection_file(root, src)?),
                (None, content) => {
                    RequestBody::Bytes(content.clone().unwrap_or_default().into_bytes())
                }
            },
        },
    };
    let url = if request.settings.encode_url.unwrap_or(true) {
        encode_url(&request.url)
    } else {
        request.url.clone()
    };
    Ok(ResolvedRequest {
        method: request.method.clone(),
        url,
        headers,
        body,
        settings: request.settings.clone(),
        ca_file: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_store::storage::MemStorage;

    fn store() -> (MemStorage, SettingsStore) {
        let s = MemStorage::default();
        let files = |p: &str, t: &str| s.write(p, t.as_bytes()).unwrap();
        files(
            "collection/_folder.yaml",
            "format: 1\nid: R\nheaders:\n  - name: X-Root\n    value: r\n  - name: X-Shared\n    value: root\nauth:\n  type: bearer\nsettings:\n  timeoutMs: 1000\n  followRedirects: false\n",
        );
        files(
            "collection/users/_folder.yaml",
            "format: 1\nid: U\nheaders:\n  - name: x-shared\n    value: users\n  - name: X-Off\n    value: o\n    enabled: false\nauth:\n  type: inherit\nsettings:\n  timeoutMs: 2000\n",
        );
        files(
            "collection/users/get.req.yaml",
            "format: 1\nid: G\nname: Get\nmethod: GET\nurl: http://h:8080/users/:id/posts/:missing?q=1\npathParams:\n  - name: id\n    value: \"42\"\nheaders:\n  - name: X-Req\n    value: q\nsettings:\n  timeoutMs: 3000\n",
        );
        let dir = std::env::temp_dir().join("uf-core-request-tests");
        let settings = SettingsStore::new(crate::settings::SettingsFiles {
            install: None,
            user: dir.join("absent.yaml"),
        });
        (s, settings)
    }

    fn eff(s: &MemStorage, settings: &SettingsStore, path: &str) -> EffectiveRequest {
        let item = read_file(s, path).unwrap().item;
        effective(s, Path::new("absent-root"), path, &item, settings).unwrap()
    }

    #[test]
    fn merges_folders_then_request() {
        let (s, settings) = store();
        let e = eff(&s, &settings, "collection/users/get.req.yaml");
        assert_eq!(e.url, "http://h:8080/users/42/posts/:missing?q=1");
        let names: Vec<_> = e
            .headers
            .iter()
            .map(|h| format!("{}={}", h.name, h.value.clone().unwrap_or_default()))
            .collect();
        assert_eq!(names, ["X-Root=r", "x-shared=users", "X-Req=q"]);
        assert_eq!(e.auth.unwrap().kind, "bearer");
        assert_eq!(e.settings.timeout_ms, Some(3000));
        assert_eq!(e.settings.follow_redirects, Some(false));
        // Défaut intégré non surchargé.
        assert_eq!(e.settings.max_redirects, Some(10));
    }

    #[test]
    fn a_draft_replaces_the_file() {
        let (s, settings) = store();
        let path = "collection/users/get.req.yaml";
        let mut json = item_to_json(&read_file(&s, path).unwrap().item);
        json["method"] = "PURGE".into();
        json["settings"] = serde_json::json!({});
        let item = item_from_json(path, &json).unwrap();
        let e = effective(&s, Path::new("absent-root"), path, &item, &settings).unwrap();
        assert_eq!(e.method, "PURGE");
        assert_eq!(e.settings.timeout_ms, Some(2000));
        assert_eq!(
            item_from_json(path, &serde_json::json!({"format": 1}))
                .unwrap_err()
                .code,
            "format-missing-field"
        );
    }

    #[test]
    fn soap_requests_become_post_with_soap_headers() {
        let (s, settings) = store();
        s.write(
            "collection/add.soap.yaml",
            b"format: 1\nid: S\nname: Add\nurl: http://h/soap\nsoapVersion: \"1.1\"\naction: urn:Add\nenvelope: <e/>\n",
        )
        .unwrap();
        let e = eff(&s, &settings, "collection/add.soap.yaml");
        assert_eq!(e.method, "POST");
        let h = |n: &str| {
            e.headers
                .iter()
                .find(|h| h.name == n)
                .and_then(|h| h.value.clone())
        };
        assert_eq!(h("SOAPAction").as_deref(), Some("\"urn:Add\""));
        assert_eq!(
            h("Content-Type").as_deref(),
            Some("text/xml; charset=utf-8")
        );
        assert_eq!(e.body.unwrap().content.as_deref(), Some("<e/>"));
    }

    #[test]
    fn implicit_headers_skip_explicit_ones() {
        let (s, settings) = store();
        let mut e = eff(&s, &settings, "collection/users/get.req.yaml");
        e.body = Some(Body {
            kind: BodyType::Urlencoded,
            content: None,
            src: None,
            fields: vec![uf_model::collection::FormField {
                name: "a b".into(),
                kind: None,
                value: Some("é&".into()),
                src: None,
                content_type: None,
                enabled: true,
                extra: Map::new(),
            }],
            extra: Map::new(),
        });
        e.headers.push(header("accept", "text/plain"));
        let implicit = implicit_headers(&e);
        let pairs: Vec<_> = implicit
            .iter()
            .map(|h| (h.name.as_str(), h.value.as_deref().unwrap_or("?")))
            .collect();
        assert_eq!(pairs[0], ("Host", "h:8080"));
        assert!(pairs[1].1.starts_with("u-fetch/"));
        assert!(!pairs.iter().any(|(n, _)| *n == "Accept"));
        assert!(pairs.contains(&("Content-Type", "application/x-www-form-urlencoded")));
        assert!(pairs.contains(&("Content-Length", "13")));
        let resolved = resolve(&e, Path::new("root")).unwrap();
        assert_eq!(resolved.body, RequestBody::Bytes(b"a+b=%C3%A9%26".to_vec()));
        assert!(resolved.headers.iter().any(|h| h.name == "User-Agent"));
        assert!(!resolved.headers.iter().any(|h| h.name == "Host"));
    }

    #[test]
    fn body_files_must_stay_in_the_collection() {
        let root = Path::new("root");
        assert!(collection_file(root, "./collection/a.bin").is_ok());
        assert!(collection_file(root, "collection/../a.bin").is_ok());
        for bad in ["../secret", "collection/../../x", "/etc/passwd"] {
            assert_eq!(
                collection_file(root, bad).unwrap_err().code,
                "http-body-outside",
                "{bad}"
            );
        }
    }

    #[test]
    fn urls_are_encoded_unless_disabled() {
        assert_eq!(
            encode_url("http://h/a b?q=é&x=%20"),
            "http://h/a%20b?q=%C3%A9&x=%20"
        );
        assert_eq!(apply_path_params("/:a/:b", &[]), "/:a/:b");
        assert_eq!(
            apply_path_params("https://h/:a?x=:a", &[header("a", "1")]),
            "https://h/1?x=:a"
        );
    }
}
