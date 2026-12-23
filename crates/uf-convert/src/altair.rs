//! Altair GraphQL Client (plan 45), import seul : une collection (`.agx`) ou une
//! fenêtre (`.agq`).

use serde_json::Value;
use uf_model::CoreError;
use uf_model::collection::{AuthConfig, GraphqlTransport, KeyValue};
use uf_model::protocol::Any;

use crate::common::{
    AuthRule, graphql_request, list, other_auth, read_auth, rule, str_of, text_of,
};
use crate::ir::{Format, Ids, Import, ImportItem, Input, Note, folder, invalid, json_to_node, kv};

const FORMAT: &str = "altair";

const AUTHS: &[AuthRule] = &[
    rule(
        "basic",
        "basic",
        &[("username", "username", &[]), ("password", "password", &[])],
    ),
    rule("bearer", "bearer", &[("token", "token", &[])]),
    rule(
        "api-key",
        "apikey",
        &[("headerName", "key", &[]), ("headerValue", "value", &[])],
    ),
];

pub fn detect(value: &Value) -> bool {
    match value.get("type").and_then(Value::as_str) {
        Some("collection") => value.get("queries").is_some_and(Value::is_array),
        Some("window") => value.get("query").is_some() && value.get("apiUrl").is_some(),
        _ => false,
    }
}

fn auth(value: &Value, location: &str, import: &mut Import) -> Option<AuthConfig> {
    let kind = text_of(value, "authorizationType").filter(|kind| kind != "inherit")?;
    if kind == "none" {
        return None;
    }
    let settings = value.get("authorizationData").cloned().unwrap_or_default();
    read_auth(AUTHS, &kind, &settings)
        .or_else(|| Some(other_auth(FORMAT, &kind, &settings, location, import)))
}

fn window(value: &Value, path: &str, ids: Ids<'_>, import: &mut Import) -> ImportItem {
    import.report.imported += 1;
    let name = text_of(value, "windowName").unwrap_or_else(|| "Untitled".to_owned());
    let location = format!("{path}/{name}");
    let query = str_of(value, "query").unwrap_or_default();
    // `subscription` en tête d'une opération, hors commentaires.
    let subscription = query
        .lines()
        .any(|line| line.trim_start().starts_with("subscription"));
    let mut out = graphql_request(
        ids(),
        name,
        &str_of(value, "httpVerb").unwrap_or_default(),
        str_of(value, "apiUrl").unwrap_or_default(),
        query,
        text_of(value, "variables").filter(|text| text.trim() != "{}"),
    );
    out.operation_name = text_of(value, "selectedOperation");
    out.headers = list(value, "headers")
        .map(|header| KeyValue {
            enabled: header.get("enabled").and_then(Value::as_bool) != Some(false),
            ..kv(
                str_of(header, "key").unwrap_or_default(),
                str_of(header, "value").unwrap_or_default(),
            )
        })
        .filter(|header| !header.name.is_empty())
        .collect();
    out.auth = auth(value, &location, import);
    if subscription {
        out.transport = GraphqlTransport::Ws;
        if let Some(url) = text_of(value, "subscriptionUrl") {
            out.url = url;
        }
        out.graphql.connection_init = text_of(value, "subscriptionConnectionParams")
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(|init| init.as_object().is_some_and(|init| !init.is_empty()))
            .map(|init| Any(json_to_node(&init)));
    }
    if ["preRequestScript", "postRequestScript"]
        .iter()
        .any(|key| text_of(value, key).is_some())
    {
        // Ils appellent `altair.helpers`, qui n'a pas d'équivalent.
        import
            .report
            .ignored
            .push(Note::new(location, "altair-scripts"));
    }
    ImportItem::Graphql(out)
}

fn build(
    value: &Value,
    path: &str,
    depth: usize,
    ids: Ids<'_>,
    import: &mut Import,
) -> Vec<ImportItem> {
    const MAX_DEPTH: usize = 64;
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    let mut out: Vec<ImportItem> = Vec::new();
    for query in list(value, "queries") {
        out.push(window(query, path, ids, import));
    }
    for child in list(value, "collections") {
        let name = text_of(child, "title").unwrap_or_else(|| "Untitled".to_owned());
        let id = ids();
        let children = build(child, &format!("{path}/{name}"), depth + 1, ids, import);
        out.push(ImportItem::Folder {
            folder: folder(id, Some(name)),
            children,
        });
    }
    out
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let value: Value =
        serde_json::from_slice(&input.bytes).map_err(|e| invalid(FORMAT, e.to_string()))?;
    let name = text_of(&value, "title")
        .or_else(|| text_of(&value, "windowName"))
        .unwrap_or_else(|| "Altair".to_owned());
    let mut import = Import::new(Format::Altair, name, ids());
    import.items = if value["type"] == "window" {
        vec![window(&value, "", ids, &mut import)]
    } else {
        build(&value, "", 0, ids, &mut import)
    };
    Ok(import)
}
