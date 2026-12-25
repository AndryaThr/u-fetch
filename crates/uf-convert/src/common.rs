//! Outils partagés par les formats (plan 35) : clés inconnues conservées pour un
//! retour sans perte, tables d'authentification, URL et corps communs.

use serde_json::{Map as JsonMap, Value, json};
use uf_model::collection::{
    AuthConfig, Body, BodyType, Folder, FormField, GraphqlBody, GraphqlRequest, GraphqlTransport,
    KeyValue, Request, SoapRequest, SoapVersion,
};
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode};
use uf_model::settings::RequestDefaults;

use crate::ir::{
    Import, ImportItem, Note, Report, get_ext, kv, node_to_json, put_ext, request, text_body,
};

/// Fichiers produits par un export (le premier est le principal) et ce que le
/// format cible ne sait pas dire.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Export {
    pub files: Vec<(String, String)>,
    pub report: Report,
}

/// Signale une perte à l'export (`convert-lost-<what>`).
pub fn lost(report: &mut Report, location: &str, what: &str) {
    report
        .ignored
        .push(Note::new(location, &format!("lost-{what}")));
}

/// Signale une donnée gardée pour l'export mais sans effet dans u-fetch.
pub fn kept(import: &mut Import, location: &str, name: &str) {
    import
        .report
        .approximations
        .push(Note::new(location, "kept").arg("name", name.to_owned()));
}

pub fn str_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Chaîne non vide.
pub fn text_of(value: &Value, key: &str) -> Option<String> {
    str_of(value, key).filter(|s| !s.is_empty())
}

pub fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// Valeur en texte : une chaîne telle quelle, le reste en JSON.
pub fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn dir_name(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Objet JSON sans ses entrées `null`.
pub fn compact(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .collect::<JsonMap<_, _>>(),
        ),
        other => other,
    }
}

/// Clé des restes d'un objet que le modèle représente en partie.
const PARTIAL: &str = "$in";

/// Un champ vide ne dit rien : il n'est pas conservé.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// Ce que `original` contient et que `base` (sa réécriture depuis l'IR) n'a pas.
pub fn leftover(original: &Value, base: &Value) -> Value {
    let (Value::Object(original), Value::Object(base)) = (original, base) else {
        return Value::Null;
    };
    let mut out = JsonMap::new();
    let mut partial = JsonMap::new();
    for (key, value) in original {
        match base.get(key) {
            None if !is_empty(value) => {
                out.insert(key.clone(), value.clone());
            }
            Some(current) => {
                let rest = leftover(value, current);
                if !rest.is_null() {
                    partial.insert(key.clone(), rest);
                }
            }
            None => {}
        }
    }
    if !partial.is_empty() {
        out.insert(PARTIAL.into(), Value::Object(partial));
    }
    if out.is_empty() {
        Value::Null
    } else {
        Value::Object(out)
    }
}

/// Remet les restes de [`leftover`] : ce que l'IR a depuis réécrit l'emporte.
pub fn restore(base: &mut Value, rest: &Value) {
    let (Value::Object(base), Value::Object(rest)) = (base, rest) else {
        return;
    };
    for (key, value) in rest {
        if key == PARTIAL {
            for (key, value) in value.as_object().into_iter().flatten() {
                if let Some(current) = base.get_mut(key) {
                    restore(current, value);
                }
            }
        } else if !base.contains_key(key) {
            base.insert(key.clone(), value.clone());
        }
    }
}

/// Range sous `ext.<format>` ce que `base` ne redit pas de `original`.
pub fn keep_rest(extra: &mut Map, format: &str, original: &Value, base: &Value) {
    put_ext(extra, format, leftover(original, base));
}

/// Réciproque de [`keep_rest`].
pub fn give_back(extra: &Map, format: &str, base: &mut Value) {
    if let Some(rest) = get_ext(extra, format) {
        restore(base, &rest);
    }
}

/// Applique `f` à toutes les chaînes (hors clés de `skip`).
pub fn map_strings(value: &mut Value, skip: &[&str], f: &dyn Fn(&str) -> String) {
    match value {
        Value::String(s) => *s = f(s),
        Value::Array(items) => items.iter_mut().for_each(|v| map_strings(v, skip, f)),
        Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                if !skip.contains(&key.as_str()) {
                    map_strings(value, skip, f);
                }
            }
        }
        _ => {}
    }
}

/// Remplace chaque `open…close` par `f(contenu)` ; `None` : laissé tel quel.
pub fn replace_tags(
    text: &str,
    open: &str,
    close: &str,
    f: &dyn Fn(&str) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(close) else {
            break;
        };
        match f(&after[..end]) {
            Some(new) => {
                out.push_str(&rest[..start]);
                out.push_str(&new);
                rest = &after[end + close.len()..];
            }
            None => {
                // Un seul caractère est sauté : une balise peut commencer juste après.
                let keep = start + open.chars().next().map_or(1, char::len_utf8);
                out.push_str(&rest[..keep]);
                rest = &rest[keep..];
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------- authentification

/// Champ d'auth : chemin chez eux (`a.b`), nom chez nous, valeurs traduites.
pub type Field = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// Correspondance d'un type d'auth. `when` : `(chemin, valeur, clé, valeur)`, un
/// cas particulier du même type (flux OAuth 2).
#[derive(Debug)]
pub struct AuthRule {
    pub theirs: &'static str,
    pub ours: &'static str,
    pub when: Option<(&'static str, &'static str, &'static str, &'static str)>,
    pub fields: &'static [Field],
}

pub const fn rule(theirs: &'static str, ours: &'static str, fields: &'static [Field]) -> AuthRule {
    AuthRule {
        theirs,
        ours,
        when: None,
        fields,
    }
}

fn at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(value, |v, key| v.get(key))
}

fn set(value: &mut Value, path: &str, new: Value) {
    let mut current = value;
    let mut keys = path.split('.').peekable();
    while let Some(key) = keys.next() {
        let Value::Object(map) = current else { return };
        if keys.peek().is_none() {
            map.insert(key.to_owned(), new);
            return;
        }
        current = map.entry(key.to_owned()).or_insert_with(|| json!({}));
    }
}

/// Lit une auth selon la table ; `None` si le type n'y est pas.
pub fn read_auth(rules: &[AuthRule], kind: &str, value: &Value) -> Option<AuthConfig> {
    let rule = rules.iter().find(|r| {
        r.theirs == kind
            && r.when.is_none_or(|(path, wanted, ..)| {
                at(value, path).and_then(Value::as_str) == Some(wanted)
            })
    })?;
    let mut map = Map::new();
    map.push("type", Node::string(rule.ours));
    if let Some((_, _, key, text)) = rule.when {
        map.push(key, Node::string(text));
    }
    let simple = matches!(rule.ours, "basic" | "digest" | "bearer" | "apikey");
    for (path, ours, values) in rule.fields {
        if map.get(ours).is_some() {
            continue;
        }
        match at(value, path) {
            Some(Value::Bool(b)) if values.is_empty() => {
                map.push(*ours, Node::plain(b.to_string()))
            }
            found => {
                let text = found.map(scalar_text).unwrap_or_default();
                let text = values
                    .iter()
                    .find(|(theirs, _)| *theirs == text)
                    .map_or(text, |(_, ours)| (*ours).to_owned());
                let required = simple && !matches!(*ours, "prefix" | "in");
                if required || !text.is_empty() {
                    map.push(*ours, Node::string(text));
                }
            }
        }
    }
    AuthConfig::from_node(Node::Map(map), "auth").ok()
}

/// Écrit une auth selon la table (sans le type) ; `None` si elle n'y est pas. Un
/// champ que la cible n'a pas est signalé.
pub fn write_auth(
    rules: &[AuthRule],
    auth: &AuthConfig,
    location: &str,
    report: &mut Report,
) -> Option<(&'static str, Value)> {
    let Node::Map(map) = auth.to_node() else {
        return None;
    };
    let text = |key: &str| match map.get(key) {
        Some(Node::Scalar(s)) => Some(s.text.as_str()),
        _ => None,
    };
    let kind = auth.kind_code();
    // Sans `grant`, u-fetch applique le flux « code d'autorisation ».
    let rule = rules.iter().find(|r| {
        r.ours == kind
            && r.when.is_none_or(|(_, _, key, wanted)| {
                text(key).unwrap_or("authorization_code") == wanted
            })
    })?;
    let mut out = json!({});
    if let Some((path, value, ..)) = rule.when {
        set(&mut out, path, json!(value));
    }
    for (path, ours, values) in rule.fields {
        let Some(Node::Scalar(scalar)) = map.get(ours) else {
            continue;
        };
        if at(&out, path).is_some() {
            continue;
        }
        let new = if values.is_empty() && scalar.plain && matches!(&*scalar.text, "true" | "false")
        {
            json!(scalar.text == "true")
        } else {
            json!(
                values
                    .iter()
                    .find(|(_, ours)| *ours == scalar.text)
                    .map_or(scalar.text.as_str(), |(theirs, _)| *theirs)
            )
        };
        set(&mut out, path, new);
    }
    for (name, value) in &map.0 {
        let known = matches!(name.as_str(), "type" | "ext")
            || rule.when.is_some_and(|(_, _, key, _)| key == name)
            || rule.fields.iter().any(|(_, ours, _)| ours == name);
        if !known && matches!(value, Node::Scalar(s) if !s.text.is_empty()) {
            report.ignored.push(
                Note::new(location, "lost-auth-field")
                    .arg("type", kind.to_owned())
                    .arg("name", name.clone()),
            );
        }
    }
    Some((rule.theirs, out))
}

/// Auth sans équivalent : type et objet d'origine conservés, note au rapport.
pub fn other_auth(
    format: &str,
    kind: &str,
    value: &Value,
    location: &str,
    import: &mut Import,
) -> AuthConfig {
    import
        .report
        .approximations
        .push(Note::new(location, "auth-unsupported").arg("type", kind.to_owned()));
    let mut map = Map::new();
    map.push("type", Node::string(kind));
    put_ext(&mut map, format, value.clone());
    AuthConfig::Other(map)
}

/// Objet d'origine d'une auth [`other_auth`] du même format ; sinon une note.
pub fn original_auth(
    format: &str,
    auth: &AuthConfig,
    location: &str,
    report: &mut Report,
) -> Option<Value> {
    if let AuthConfig::Other(map) = auth
        && let Some(original) = get_ext(map, format)
    {
        return Some(original);
    }
    report
        .ignored
        .push(Note::new(location, "lost-auth").arg("type", auth.kind_code().to_owned()));
    None
}

// ---------------------------------------------------------------- requêtes

/// Encode ce qui couperait une chaîne de requête, hors variables `{{nom}}`.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{")
            && let Some(end) = rest.find("}}")
        {
            out.push_str(&rest[..end + 2]);
            rest = &rest[end + 2..];
            continue;
        }
        match c {
            '&' | '#' | '+' | '%' | ' ' | '=' | '?' => out.push_str(&format!("%{:02X}", c as u32)),
            c => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// URL complète : les paramètres actifs qui n'y figurent pas encore y sont ajoutés,
/// comme à l'envoi.
pub fn full_url(url: &str, params: &[KeyValue]) -> String {
    let inline = query_params(url);
    let query: Vec<String> = params
        .iter()
        .filter(|p| p.enabled && !p.name.is_empty() && !has_param(&inline, &p.name))
        .map(|p| match &p.value {
            Some(value) => format!("{}={}", encode(&p.name), encode(value)),
            None => encode(&p.name),
        })
        .collect();
    if query.is_empty() {
        return url.to_owned();
    }
    let (base, hash) = split_fragment(url);
    let mark = match base.split_once('?') {
        None => "?",
        Some((_, "")) => "",
        Some(_) => "&",
    };
    format!("{base}{mark}{}{hash}", query.join("&"))
}

fn has_param(params: &[KeyValue], name: &str) -> bool {
    params
        .iter()
        .any(|p| p.enabled && (p.name == name || p.name == encode(name)))
}

/// Paramètres envoyés ou désactivés, pour un format qui les range hors de l'URL :
/// ceux que seule l'URL porte passent devant.
pub fn listed_params(url: &str, params: &[KeyValue]) -> Vec<KeyValue> {
    let mut out = query_params(url);
    out.retain(|inline| {
        !params
            .iter()
            .any(|p| p.enabled && (p.name == inline.name || encode(&p.name) == inline.name))
    });
    out.extend(params.iter().cloned());
    out
}

/// [`listed_params`], ou rien quand tout est dans l'URL ([`bare_url`] l'y laisse).
pub fn separate_params(url: &str, params: &[KeyValue]) -> Vec<KeyValue> {
    if params.is_empty() {
        return Vec::new();
    }
    listed_params(url, params)
}

/// URL dont la chaîne de requête suit `params`, pour un format où la liste fait
/// foi. Une URL déjà d'accord n'est pas réécrite.
pub fn url_following(url: &str, params: &[KeyValue]) -> String {
    let same = |written: &str, listed: &str| written == listed || written == encode(listed);
    let inline = query_params(url);
    let listed: Vec<&KeyValue> = params
        .iter()
        .filter(|p| p.enabled && !p.name.is_empty())
        .collect();
    let agree = inline.len() == listed.len()
        && inline.iter().zip(&listed).all(|(written, p)| {
            same(&written.name, &p.name)
                && match (&written.value, &p.value) {
                    (Some(written), Some(value)) => same(written, value),
                    (written, value) => written.is_none() && value.is_none(),
                }
        });
    if agree {
        return url.to_owned();
    }
    let (base, hash) = split_fragment(url);
    let base = base.split('?').next().unwrap_or(base);
    full_url(&format!("{base}{hash}"), params)
}

/// URL sans sa chaîne de requête, quand les paramètres sont listés à part.
pub fn bare_url(url: &str, params: &[KeyValue]) -> String {
    if params.is_empty() {
        url.to_owned()
    } else {
        url.split(['?', '#']).next().unwrap_or(url).to_owned()
    }
}

/// `text` dont l'intérieur des `{{…}}` est neutralisé, à longueur égale : un `#` ou un
/// `&` dans un nom de variable n'y sépare rien.
fn masked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        let Some(end) = after.find("}}") else {
            break;
        };
        out.push_str(before);
        out.push_str(&"_".repeat(end + 4));
        rest = &after[end + 2..];
    }
    out + rest
}

/// URL et son fragment, `#` compris.
fn split_fragment(url: &str) -> (&str, &str) {
    url.split_at(masked(url).find('#').unwrap_or(url.len()))
}

/// Paramètres lus dans la chaîne de requête d'une URL.
pub fn query_params(url: &str) -> Vec<KeyValue> {
    let Some((_, query)) = split_fragment(url).0.split_once('?') else {
        return Vec::new();
    };
    let ends = masked(query);
    let mut start = 0;
    ends.split('&')
        .map(|part| {
            let pair = &query[start..start + part.len()];
            start += part.len() + 1;
            pair
        })
        .filter(|p| !p.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => kv(name, value),
            None => KeyValue {
                value: None,
                ..kv(pair, "")
            },
        })
        .collect()
}

/// Paramètres de chemin `:nom` remplacés par leur valeur dans l'URL.
pub fn inline_path_params(url: &str, params: &[KeyValue]) -> String {
    let (path, rest) = match url.find(['?', '#']) {
        Some(at) => url.split_at(at),
        None => (url, ""),
    };
    let path: Vec<&str> = path
        .split('/')
        .map(|part| {
            part.strip_prefix(':')
                .and_then(|name| params.iter().find(|p| p.enabled && p.name == name))
                .and_then(|p| p.value.as_deref())
                .unwrap_or(part)
        })
        .collect();
    path.join("/") + rest
}

pub fn header<'a>(headers: &'a [KeyValue], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|h| h.enabled && h.name.eq_ignore_ascii_case(name))
        .and_then(|h| h.value.as_deref())
}

pub fn fields_body(kind: BodyType, fields: Vec<FormField>) -> Body {
    Body {
        kind,
        content: None,
        src: None,
        fields,
        extra: Map::new(),
    }
}

pub fn file_body(src: Option<String>) -> Body {
    Body {
        kind: BodyType::Binary,
        content: None,
        src,
        fields: Vec::new(),
        extra: Map::new(),
    }
}

/// Content-Type d'un body texte.
pub fn mime_of(kind: BodyType) -> &'static str {
    match kind {
        BodyType::Json => "application/json",
        BodyType::Xml => "application/xml",
        BodyType::Html => "text/html",
        BodyType::Javascript => "application/javascript",
        BodyType::Urlencoded => "application/x-www-form-urlencoded",
        BodyType::Form => "multipart/form-data",
        BodyType::Binary => "application/octet-stream",
        BodyType::Text | BodyType::None => "text/plain",
    }
}

/// Réglages de requête depuis des paires `(clé, valeur nue)` ; `None` si vide.
pub fn settings(pairs: &[(&str, Option<String>)]) -> Option<RequestDefaults> {
    let mut map = Map::new();
    for (key, value) in pairs {
        if let Some(value) = value {
            map.push(*key, Node::plain(value.clone()));
        }
    }
    if map.is_empty() {
        return None;
    }
    RequestDefaults::from_node(Node::Map(map), "settings").ok()
}

pub fn graphql_request(
    id: String,
    name: String,
    method: &str,
    url: String,
    query: String,
    variables: Option<String>,
) -> GraphqlRequest {
    GraphqlRequest {
        format: uf_model::collection::FORMAT,
        id,
        name,
        order: None,
        url,
        schema: None,
        transport: if method.eq_ignore_ascii_case("GET") {
            GraphqlTransport::Get
        } else {
            GraphqlTransport::Post
        },
        operation_name: None,
        graphql: GraphqlBody::new(query, variables.filter(|v| !v.trim().is_empty())),
        headers: Vec::new(),
        auth: None,
        scripts: None,
        settings: None,
        expect: None,
        docs: None,
        extra: Map::new(),
    }
}

/// Requête SOAP écrite en requête HTTP ordinaire (enveloppe et `SOAPAction`).
pub fn soap_to_request(soap: &SoapRequest) -> Request {
    let mut out = request(soap.id.clone(), soap.name.clone(), "POST", soap.url.clone());
    out.headers = soap.headers.clone();
    out.auth = soap.auth.clone();
    out.scripts = soap.scripts.clone();
    match soap.soap_version {
        SoapVersion::V11 => {
            out.headers
                .push(kv("Content-Type", "text/xml; charset=utf-8"));
            out.headers.push(kv(
                "SOAPAction",
                format!("\"{}\"", soap.action.clone().unwrap_or_default()),
            ));
        }
        SoapVersion::V12 => out.headers.push(kv(
            "Content-Type",
            match &soap.action {
                Some(action) => format!("application/soap+xml; charset=utf-8; action=\"{action}\""),
                None => "application/soap+xml; charset=utf-8".to_owned(),
            },
        )),
    }
    out.body = Some(text_body(BodyType::Xml, soap.envelope.clone()));
    out.settings = soap.settings.clone();
    out.expect = soap.expect.clone();
    out.docs = soap.docs.clone();
    out.extra = soap.extra.clone();
    out
}

const SOAP11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";

/// La requête SOAP que porte cette requête HTTP, si c'en est une.
pub fn as_soap(request: &Request) -> Option<ImportItem> {
    let (version, action) = soap_of(&request.method, &request.headers, request.body.as_ref())?;
    Some(soap_item(request.clone(), version, action))
}

/// La requête GraphQL que porte cette requête HTTP : un body JSON avec `query`.
/// Un lot d'opérations, ou une clé de plus (`extensions`), reste en HTTP.
pub fn as_graphql(request: &Request) -> Option<ImportItem> {
    let body = request.body.as_ref().filter(|b| b.kind == BodyType::Json)?;
    let value: Value = serde_json::from_str(body.content.as_deref()?).ok()?;
    let fields = value.as_object()?;
    if fields
        .keys()
        .any(|key| !matches!(key.as_str(), "query" | "variables" | "operationName"))
    {
        return None;
    }
    let mut out = graphql_request(
        request.id.clone(),
        request.name.clone(),
        &request.method,
        request.url.clone(),
        str_of(&value, "query")?,
        value
            .get("variables")
            .filter(|v| !v.is_null())
            .and_then(|v| serde_json::to_string_pretty(v).ok()),
    );
    out.operation_name = str_of(&value, "operationName");
    out.headers = request
        .headers
        .iter()
        .filter(|h| !h.name.eq_ignore_ascii_case("content-type"))
        .cloned()
        .collect();
    Some(ImportItem::Graphql(out))
}

/// Version et action SOAP d'une requête HTTP qui porte une enveloppe.
fn soap_of(
    method: &str,
    headers: &[KeyValue],
    body: Option<&Body>,
) -> Option<(SoapVersion, Option<String>)> {
    if method != "POST" || body.is_none_or(|b| b.kind != BodyType::Xml && b.kind != BodyType::Text)
    {
        return None;
    }
    if !body
        .and_then(|b| b.content.as_deref())
        .unwrap_or("")
        .contains("Envelope")
    {
        return None;
    }
    let unquote = |text: &str| text.trim().trim_matches('"').to_owned();
    let content_type = header(headers, "content-type").unwrap_or("");
    let action = header(headers, "soapaction").map(unquote).or_else(|| {
        content_type
            .split(';')
            .find_map(|p| p.trim().strip_prefix("action="))
            .map(unquote)
    });
    if content_type.contains("application/soap+xml") {
        Some((SoapVersion::V12, action))
    } else if header(headers, "soapaction").is_some()
        || body
            .and_then(|b| b.content.as_deref())
            .is_some_and(|text| text.contains(SOAP11_NS))
    {
        Some((SoapVersion::V11, action))
    } else {
        None
    }
}

/// Reconnaît les requêtes SOAP d'un import à leur enveloppe. Une requête SOAP n'a
/// ni paramètres d'URL à part ni exemples : celle qui en a reste une requête HTTP.
pub fn classify(import: &mut Import) {
    classify_items(&mut import.items);
}

fn classify_items(items: &mut [ImportItem]) {
    for item in items {
        match item {
            ImportItem::Folder { children, .. } => classify_items(children),
            ImportItem::Request { request, examples } => {
                let plain = request.params.is_empty() && examples.is_empty();
                let soap = soap_of(&request.method, &request.headers, request.body.as_ref());
                if let Some((version, action)) = soap.filter(|_| plain) {
                    *item = soap_item(request.clone(), version, action);
                }
            }
            ImportItem::Graphql(_) | ImportItem::Soap(_) | ImportItem::Live(_) => {}
        }
    }
}

fn soap_item(request: Request, soap_version: SoapVersion, action: Option<String>) -> ImportItem {
    let envelope = request.body.and_then(|b| b.content).unwrap_or_default();
    ImportItem::Soap(SoapRequest {
        action: action.filter(|a| !a.is_empty()),
        headers: request
            .headers
            .into_iter()
            .filter(|h| {
                !h.name.eq_ignore_ascii_case("soapaction")
                    && !h.name.eq_ignore_ascii_case("content-type")
            })
            .collect(),
        auth: request.auth,
        scripts: request.scripts,
        settings: request.settings,
        expect: request.expect,
        docs: request.docs,
        extra: request.extra,
        ..SoapRequest::new(
            request.id,
            request.name,
            request.url,
            soap_version,
            envelope,
        )
    })
}

/// Un exemple, une attente ou un réglage n'existent pas dans tous les formats.
pub fn note_request_losses(
    request: &Request,
    examples: usize,
    location: &str,
    report: &mut Report,
) {
    if examples > 0 {
        lost(report, location, "examples");
    }
    if request.docs.is_some() {
        lost(report, location, "docs");
    }
    if request.expect.as_ref().is_some_and(|e| !e.is_empty()) {
        lost(report, location, "expect");
    }
}

/// En-têtes, auth et variables d'un dossier qui n'a pas d'équivalent.
pub fn note_folder_losses(folder: &Folder, location: &str, report: &mut Report) {
    if !folder.headers.is_empty() || !folder.variables.is_empty() || folder.scripts.is_some() {
        lost(report, location, "folder");
    }
}

/// JSON → texte YAML (sous-ensemble de `uf-store`), ordre des clés gardé.
pub fn to_yaml(value: &Value) -> String {
    fn node(value: &Value) -> Node {
        match value {
            Value::Object(map) => {
                Node::Map(Map(map.iter().map(|(k, v)| (k.clone(), node(v))).collect()))
            }
            Value::Array(items) => Node::Seq(items.iter().map(node).collect()),
            other => crate::ir::json_to_node(other),
        }
    }
    uf_store::yaml::emit(&uf_store::yaml::Document {
        header: String::new(),
        root: node(value),
    })
}

/// Nœud du modèle en JSON (réglages, attentes).
pub fn model_json(value: &impl ToNode) -> Value {
    node_to_json(&value.to_node())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftovers_come_back_without_overriding_edits() {
        let original = json!({"a": 1, "b": {"c": 2, "d": 3}, "e": {"f": 4}});
        let base = json!({"a": 1, "b": {"c": 2}});
        let rest = leftover(&original, &base);
        let mut back = base.clone();
        restore(&mut back, &rest);
        assert_eq!(back, original);
        // `b` supprimé dans u-fetch : son reste ne le fait pas revenir.
        let mut removed = json!({"a": 9});
        restore(&mut removed, &rest);
        assert_eq!(removed, json!({"a": 9, "e": {"f": 4}}));
        assert!(leftover(&original, &original).is_null());
    }

    #[test]
    fn urls_and_tags() {
        let params = [
            kv("a", "1"),
            KeyValue {
                enabled: false,
                ..kv("b", "2")
            },
        ];
        assert_eq!(full_url("http://h/p#x", &params), "http://h/p?a=1#x");
        assert_eq!(full_url("http://h/p?z=1", &params), "http://h/p?z=1&a=1");
        assert_eq!(full_url("http://h/p?a=2", &params), "http://h/p?a=2");
        let names =
            |list: Vec<KeyValue>| -> Vec<String> { list.into_iter().map(|p| p.name).collect() };
        assert_eq!(names(listed_params("http://h/p?z=1", &params))[0], "z");
        let mut off = kv("z", "1");
        off.enabled = false;
        let list = [off, kv("a", "2 3")];
        assert_eq!(
            url_following("http://h/p?z=1&a=2#x", &list),
            "http://h/p?a=2%203#x"
        );
        assert_eq!(url_following("http://h/p?a=2 3", &list), "http://h/p?a=2 3");
        assert_eq!(
            inline_path_params("http://h/:id/:x?q=:id", &[kv("id", "7")]),
            "http://h/7/:x?q=:id"
        );
        let swap = |t: &str| {
            replace_tags(t, "<<", ">>", &|name| {
                (!name.contains(['<', ' '])).then(|| format!("{{{{{name}}}}}"))
            })
        };
        assert_eq!(swap("a <<b>> << c>> <<<d>>"), "a {{b}} << c>> <{{d}}");
    }
}
