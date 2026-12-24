//! Thunder Client (plan 35), import seul : collection et environnement exportés
//! depuis l'extension VS Code.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::collection::{
    AuthConfig, Body, BodyType, Environment, FieldType, FormField, KeyValue, Variable,
};
use uf_model::expect::Expect;
use uf_model::node::Map;
use uf_model::record::Named;

use crate::common::{
    AuthRule, fields_body, file_body, flag, full_url, graphql_request, header, kept, list,
    other_auth, read_auth, rule, scalar_text, str_of, text_of,
};
use crate::ir::{
    Format, Ids, Import, ImportItem, Input, Note, body_type_for, folder, invalid, kv, request,
    text_body,
};

const FORMAT: &str = "thunder-client";

const AUTHS: &[AuthRule] = &[
    rule(
        "basic",
        "basic",
        &[
            ("basic.username", "username", &[]),
            ("basic.password", "password", &[]),
        ],
    ),
    rule(
        "digest",
        "digest",
        &[
            ("digest.username", "username", &[]),
            ("digest.password", "password", &[]),
        ],
    ),
    rule(
        "ntlm",
        "ntlm",
        &[
            ("ntlm.username", "username", &[]),
            ("ntlm.password", "password", &[]),
        ],
    ),
    rule(
        "bearer",
        "bearer",
        &[
            ("bearer", "token", &[]),
            ("bearerPrefix", "prefix", &[("Bearer", "")]),
        ],
    ),
    rule(
        "oauth2",
        "oauth2",
        &[
            ("oauth2.grantType", "grant", &[]),
            ("oauth2.authUrl", "authUrl", &[]),
            ("oauth2.tokenUrl", "tokenUrl", &[]),
            ("oauth2.clientId", "clientId", &[]),
            ("oauth2.clientSecret", "clientSecret", &[]),
            ("oauth2.scope", "scope", &[]),
            ("oauth2.username", "username", &[]),
            ("oauth2.password", "password", &[]),
            ("oauth2.redirectUri", "redirectUri", &[]),
            ("oauth2.audience", "audience", &[]),
        ],
    ),
    rule(
        "aws",
        "awsv4",
        &[
            ("aws.accessKeyId", "accessKey", &[]),
            ("aws.secretKey", "secretKey", &[]),
            ("aws.token", "sessionToken", &[]),
            ("aws.region", "region", &[]),
            ("aws.service", "service", &[]),
        ],
    ),
];

pub fn detect(value: &Value) -> bool {
    ["clientName", "client"]
        .iter()
        .any(|key| str_of(value, key).as_deref() == Some("Thunder Client"))
}

fn pair(value: &Value) -> KeyValue {
    KeyValue {
        enabled: !flag(value, "isDisabled"),
        ..kv(
            str_of(value, "name").unwrap_or_default(),
            value.get("value").map(scalar_text).unwrap_or_default(),
        )
    }
}

fn auth(value: Option<&Value>, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let value = value.filter(|v| v.is_object())?;
    let kind = text_of(value, "type")?;
    match kind.as_str() {
        "none" => Some(AuthConfig::None),
        "inherit" => None,
        _ => read_auth(AUTHS, &kind, value)
            .or_else(|| Some(other_auth(FORMAT, &kind, value, location, import))),
    }
}

fn body(value: &Value, headers: &[KeyValue]) -> Option<Body> {
    let raw = str_of(value, "raw").unwrap_or_default();
    let field = |v: &Value, kind: Option<FieldType>| {
        let file = kind == Some(FieldType::File);
        let pair = pair(v);
        FormField {
            name: pair.name,
            kind,
            value: if file { None } else { pair.value.clone() },
            src: if file { pair.value } else { None },
            content_type: None,
            enabled: pair.enabled,
            extra: Map::new(),
        }
    };
    Some(match str_of(value, "type")?.as_str() {
        "json" => text_body(BodyType::Json, raw),
        "xml" => text_body(BodyType::Xml, raw),
        "text" => text_body(
            header(headers, "content-type").map_or(BodyType::Text, body_type_for),
            raw,
        ),
        "formencoded" => fields_body(
            BodyType::Urlencoded,
            list(value, "form").map(|f| field(f, None)).collect(),
        ),
        "formdata" => fields_body(
            BodyType::Form,
            list(value, "form")
                .map(|f| field(f, Some(FieldType::Text)))
                .chain(list(value, "files").map(|f| field(f, Some(FieldType::File))))
                .collect(),
        ),
        "binary" => {
            file_body(text_of(value, "binary").or_else(|| Some(raw).filter(|r| !r.is_empty())))
        }
        _ => return None,
    })
}

/// Tests graphiques : seul « code = N » a un équivalent sans script.
fn expect(value: &Value, location: &str, import: &mut Import) -> Option<Expect> {
    let mut status = Vec::new();
    let mut others = false;
    for test in list(value, "tests") {
        let code = test
            .get("value")
            .map(scalar_text)
            .and_then(|v| v.parse::<u16>().ok());
        match (
            str_of(test, "type").as_deref(),
            str_of(test, "action").as_deref(),
            code,
        ) {
            (Some("res-code"), Some("equal"), Some(code)) => status.push(code),
            _ => others = true,
        }
    }
    if others {
        import
            .report
            .ignored
            .push(Note::new(location, "thunder-tests"));
    }
    (!status.is_empty()).then(|| Expect {
        status,
        headers: Named::default(),
        max_time_ms: None,
        schema: None,
        extra: Map::new(),
    })
}

fn sort(value: &Value) -> f64 {
    value.get("sortNum").and_then(Value::as_f64).unwrap_or(0.0)
}

fn read_request(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> ImportItem {
    import.report.imported += 1;
    let name = text_of(value, "name").unwrap_or_else(|| "Untitled".to_owned());
    let location = format!("{path}/{name}");
    let headers: Vec<KeyValue> = list(value, "headers")
        .map(pair)
        .filter(|h| !h.name.is_empty())
        .collect();
    let url = str_of(value, "url").unwrap_or_default();
    let method = text_of(value, "method").unwrap_or_else(|| "GET".to_owned());
    let auth = auth(value.get("auth"), &location, import);
    let expect = expect(value, &location, import);
    if ["preReq", "postReq"].iter().any(|key| {
        value
            .get(key)
            .is_some_and(|v| v.as_object().is_some_and(|m| !m.is_empty()))
    }) {
        import
            .report
            .ignored
            .push(Note::new(&location, "thunder-hooks"));
    }
    let docs = text_of(value, "docs");
    let empty = json!({});
    let content = value.get("body").unwrap_or(&empty);
    if str_of(content, "type").as_deref() == Some("graphql") {
        let gql = content.get("graphql").unwrap_or(&empty);
        let mut out = graphql_request(
            ids(),
            name,
            &method,
            url,
            str_of(gql, "query").unwrap_or_default(),
            str_of(gql, "variables"),
        );
        out.headers = headers;
        out.auth = auth;
        out.expect = expect;
        out.docs = docs;
        return ImportItem::Graphql(out);
    }
    let mut out = request(ids(), name, &method.to_uppercase(), url);
    for param in list(value, "params") {
        let list = if flag(param, "isPath") {
            &mut out.path_params
        } else {
            &mut out.params
        };
        list.push(pair(param));
    }
    out.url = full_url(&out.url, &out.params);
    // `{id}` dans l'URL de Thunder Client, `:id` chez nous.
    for param in &out.path_params {
        out.url = out.url.replace(
            &format!("/{{{}}}", param.name),
            &format!("/:{}", param.name),
        );
    }
    out.body = body(content, &headers);
    out.headers = headers;
    out.auth = auth;
    out.expect = expect;
    out.docs = docs;
    ImportItem::Request {
        request: out,
        examples: Vec::new(),
    }
}

struct Tree<'a> {
    folders: BTreeMap<String, Vec<&'a Value>>,
    requests: BTreeMap<String, Vec<&'a Value>>,
}

fn build(
    parent: &str,
    path: &str,
    tree: &mut Tree<'_>,
    ids: Ids<'_>,
    import: &mut Import,
) -> Vec<ImportItem> {
    // Retirés du registre : un cycle entre dossiers ne boucle pas.
    let mut out: Vec<ImportItem> = tree
        .folders
        .remove(parent)
        .unwrap_or_default()
        .into_iter()
        .map(|value| {
            let name = text_of(value, "name").unwrap_or_else(|| "Untitled".to_owned());
            let location = format!("{path}/{name}");
            let mut f = folder(ids(), Some(name));
            read_settings(&mut f, value.get("settings"), &location, import);
            let id = str_of(value, "_id").unwrap_or_default();
            let children = build(&id, &location, tree, ids, import);
            ImportItem::Folder {
                folder: f,
                children,
            }
        })
        .collect();
    for value in tree.requests.remove(parent).unwrap_or_default() {
        out.push(read_request(value, path, ids, import));
    }
    out
}

fn read_settings(
    folder: &mut uf_model::collection::Folder,
    settings: Option<&Value>,
    location: &str,
    import: &mut Import,
) {
    let Some(settings) = settings else { return };
    folder.headers = list(settings, "headers").map(pair).collect();
    folder.auth = auth(settings.get("auth"), location, import);
    if list(settings, "tests").next().is_some() {
        import
            .report
            .ignored
            .push(Note::new(location, "thunder-tests"));
    }
    if settings.get("envId").is_some() {
        kept(import, location, "envId");
    }
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let value: Value =
        serde_json::from_str(&input.text()).map_err(|e| invalid(FORMAT, e.to_string()))?;
    if !detect(&value) {
        return Err(crate::ir::unknown_format(input));
    }
    if let Some(name) = text_of(&value, "environmentName") {
        let mut out = Import::new(Format::Thunder, name.clone(), ids());
        let source = if value.get("variables").is_some() {
            "variables"
        } else {
            "data"
        };
        let variables = list(&value, source)
            .map(|v| {
                let pair = pair(v);
                Variable {
                    name: pair.name,
                    value: pair.value,
                    description: None,
                    secret: flag(v, "isSecret"),
                    enabled: pair.enabled,
                    extra: Map::new(),
                }
            })
            .collect();
        out.push_environment(
            Environment {
                format: uf_model::collection::FORMAT,
                id: ids(),
                name: name.clone(),
                color: None,
                protected: false,
                variables,
                extra: Map::new(),
            },
            &name,
        );
        return Ok(out);
    }
    let name = text_of(&value, "collectionName")
        .or_else(|| text_of(&value, "colName"))
        .unwrap_or_else(|| "Thunder Client".to_owned());
    let mut out = Import::new(Format::Thunder, name, ids());
    let mut root = out.root.clone();
    read_settings(&mut root, value.get("settings"), "", &mut out);
    out.root = root;
    let grouped = |key: &str| {
        let mut items: Vec<&Value> = list(&value, key).collect();
        items.sort_by(|a, b| sort(a).total_cmp(&sort(b)));
        let known: Vec<String> = list(&value, "folders")
            .filter_map(|f| str_of(f, "_id"))
            .collect();
        let mut map: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
        for item in items {
            // Un parent inconnu est la collection elle-même.
            let parent = str_of(item, "containerId")
                .filter(|p| known.contains(p))
                .unwrap_or_default();
            map.entry(parent).or_default().push(item);
        }
        map
    };
    let mut tree = Tree {
        folders: grouped("folders"),
        requests: grouped("requests"),
    };
    out.items = build("", "", &mut tree, ids, &mut out);
    Ok(out)
}
