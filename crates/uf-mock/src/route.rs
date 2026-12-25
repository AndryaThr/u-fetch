//! Routes compilées et envoi des réponses de mock (plan 55).

use std::collections::HashMap;
use std::time::Duration;

use serde_json::{Value, json};
use serde_json_path::JsonPath;
use uf_model::collection::KeyValue;
use uf_model::mock::{MockProtocol, MockRealtime, MockRespond};
use uf_soap::wsdl::{Operation, Version, Wsdl};
use uf_vars::dynamic::Rng;

use crate::State;
use crate::chaos::{Chaos, Roll};
use crate::graphql::GraphqlMock;
use crate::path::PathPattern;
use crate::template::Request;

/// Une réponse nommée d'une route (exemple d'une collection ou de la spec).
#[derive(Debug, Clone)]
pub struct Variant {
    pub name: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// Paramètres de requête attendus (surcharge `request` d'un exemple).
    pub query: Vec<(String, String)>,
    /// En-têtes attendus (surcharge `request` d'un exemple).
    pub header_constraints: Vec<(String, String)>,
}

/// Générateur d'une route sans exemple figé.
#[derive(Debug)]
pub enum Generator {
    Graphql(Box<GraphqlMock>),
    Soap(Box<SoapMock>),
}

/// WSDL et opérations d'un port SOAP à simuler.
#[derive(Debug)]
pub struct SoapMock {
    pub wsdl: Wsdl,
    pub version: Version,
    pub operations: Vec<Operation>,
}

/// Route HTTP précompilée.
#[derive(Debug)]
pub struct Route {
    pub method: String,
    pub pattern: PathPattern,
    pub variants: Vec<Variant>,
    pub generator: Option<Generator>,
    /// Fichier de requête à l'origine de la route (`collection/users/get.req.yaml`).
    pub request_path: Option<String>,
    /// Origine affichée dans le journal (`example:…`, `openapi:…`, `soap:…`).
    pub source: String,
    pub index: usize,
}

/// Règle HTTP compilée.
#[derive(Debug)]
pub struct Rule {
    pub id: String,
    pub method: Option<String>,
    pub pattern: Option<PathPattern>,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Option<JsonPath>,
    pub respond: Option<MockRespond>,
    pub chaos: Chaos,
}

/// Serveur temps réel déclaré par une règle.
#[derive(Debug, Clone)]
pub struct RealtimeRoute {
    pub protocol: MockProtocol,
    pub pattern: PathPattern,
    pub config: MockRealtime,
}

/// Réponse construite, avant chaos.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub source: String,
    /// Couper la connexion sans réponse complète.
    pub drop: bool,
}

impl Reply {
    fn json(status: u16, body: impl ToString, source: impl Into<String>) -> Self {
        let body = body.to_string().into_bytes();
        let mut reply = Self {
            status,
            headers: Vec::new(),
            body,
            source: source.into(),
            drop: false,
        };
        reply
            .headers
            .push(("content-type".to_owned(), "application/json".to_owned()));
        reply
    }
}

/// Paires actives d'une liste nom/valeur du modèle.
pub fn pairs(list: &[KeyValue]) -> Vec<(String, String)> {
    list.iter()
        .filter(|kv| kv.enabled)
        .map(|kv| (kv.name.clone(), kv.value.clone().unwrap_or_default()))
        .collect()
}

fn is_falsy(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

impl Rule {
    /// Paramètres de chemin si la règle correspond à la requête.
    pub fn matches(&self, req: &Request<'_>) -> Option<HashMap<String, String>> {
        if let Some(method) = &self.method
            && !method.eq_ignore_ascii_case(req.method)
        {
            return None;
        }
        let params = match &self.pattern {
            Some(pattern) => pattern.matches(req.path)?,
            None => HashMap::new(),
        };
        for (name, expected) in &self.query {
            let found = req
                .query
                .iter()
                .any(|(key, value)| key == name && (expected.is_empty() || value == expected));
            if !found {
                return None;
            }
        }
        for (name, expected) in &self.headers {
            let name = name.to_ascii_lowercase();
            let found = req
                .headers
                .iter()
                .any(|(key, value)| *key == name && (expected.is_empty() || value == expected));
            if !found {
                return None;
            }
        }
        if let Some(path) = &self.body {
            let json = req.json?;
            let values = path.query(json).all();
            if values.is_empty() || values.iter().all(|value| is_falsy(value)) {
                return None;
            }
        }
        Some(params)
    }
}

/// Variante dont le nom (ou le statut) correspond à `wanted`.
pub fn find_variant<'a>(variants: &'a [Variant], wanted: &str) -> Option<&'a Variant> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return None;
    }
    let slug = |text: &str| {
        text.trim()
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
    };
    variants.iter().find(|variant| {
        variant.name.eq_ignore_ascii_case(wanted)
            || slug(&variant.name) == slug(wanted)
            || variant.status.to_string() == wanted
    })
}

fn constraints_match(variant: &Variant, req: &Request<'_>) -> bool {
    variant.query.iter().all(|(name, expected)| {
        req.query.iter().any(|(key, value)| {
            key == name && (expected.is_empty() || value == expected || expected.contains("{{"))
        })
    }) && variant.header_constraints.iter().all(|(name, expected)| {
        let name = name.to_ascii_lowercase();
        req.headers.iter().any(|(key, value)| {
            *key == name && (expected.is_empty() || value == expected || expected.contains("{{"))
        })
    })
}

/// Exemple par défaut : le plus contraint qui correspond, sinon le premier 2xx.
pub fn pick_variant<'a>(variants: &'a [Variant], req: &Request<'_>) -> Option<&'a Variant> {
    let matching: Vec<&Variant> = variants
        .iter()
        .filter(|variant| constraints_match(variant, req))
        .collect();
    let mut best: Option<&Variant> = None;
    for variant in matching {
        let weight = variant.query.len() + variant.header_constraints.len();
        if best.is_none_or(|known| weight > known.query.len() + known.header_constraints.len()) {
            best = Some(variant);
        }
    }
    if let Some(best) = best {
        return Some(best);
    }
    variants
        .iter()
        .find(|variant| (200..300).contains(&variant.status))
        .or_else(|| variants.first())
}

/// Répond à une requête : règles, puis route (exemples, spec, générateur).
pub async fn dispatch(state: &State, req: &Request<'_>) -> Reply {
    let route_match = find_route(state, req.method, req.path);
    let rule_match = state
        .rules
        .iter()
        .find_map(|rule| rule.matches(req).map(|params| (rule, params)));
    let chaos = rule_match
        .as_ref()
        .map(|(rule, _)| rule.chaos.clone())
        .unwrap_or_default();

    let mut base: Option<Reply> = None;
    if let Some((rule, params)) = &rule_match
        && let Some(respond) = &rule.respond
    {
        base = Some(rule_reply(
            state,
            rule,
            respond,
            route_match.as_ref().map(|(route, _)| *route),
            params,
            req,
        ));
    }
    if base.is_none()
        && let Some((route, params)) = &route_match
    {
        base = Some(route_reply(route, params, req));
    }
    let Some(mut reply) = base else {
        return Reply::json(
            404,
            json!({ "error": "mock-not-found", "method": req.method, "path": req.path }),
            "mock",
        );
    };

    if !chaos.is_empty() {
        let mut rng = Rng::new(uf_vars::dynamic::seed());
        let delay = chaos.delay(&mut rng);
        if !delay.is_zero() && delay <= Duration::from_secs(60) {
            tokio::time::sleep(delay).await;
        }
        match chaos.roll(&mut rng) {
            Roll::Drop => reply.drop = true,
            Roll::Error => {
                reply = Reply::json(
                    chaos.error_status,
                    json!({ "error": "mock-chaos" }),
                    reply.source,
                );
                reply.drop = false;
            }
            Roll::Pass => {}
        }
    }
    reply
}

pub(crate) fn find_route<'a>(
    state: &'a State,
    method: &str,
    path: &str,
) -> Option<(&'a Route, HashMap<String, String>)> {
    let candidates = state.routes_by_method.get(&method.to_ascii_uppercase())?;
    for index in candidates {
        let route = &state.routes[*index];
        if let Some(params) = route.pattern.matches(path) {
            return Some((route, params));
        }
    }
    None
}

fn variant_reply(
    route: &Route,
    variant: &Variant,
    params: &HashMap<String, String>,
    req: &Request<'_>,
) -> Reply {
    let mut rng = Rng::new(uf_vars::dynamic::seed() ^ u64::from(variant.status));
    let with_params = Request {
        method: req.method,
        path: req.path,
        query: req.query,
        headers: req.headers,
        json: req.json,
        body: req.body,
        params,
    };
    let body = variant
        .body
        .as_deref()
        .map(|text| with_params.render(text, &mut rng))
        .unwrap_or_default();
    let mut headers: Vec<(String, String)> = variant
        .headers
        .iter()
        .map(|(name, value)| (name.clone(), with_params.render(value, &mut rng)))
        .collect();
    let reply = Reply {
        status: variant.status,
        headers: Vec::new(),
        body: body.into_bytes(),
        source: format!("{}#{}", route.source, variant.name),
        drop: false,
    };
    ensure_content_type(&mut headers, &reply.body);
    Reply { headers, ..reply }
}

fn ensure_content_type(headers: &mut Vec<(String, String)>, body: &[u8]) {
    if headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        || body.is_empty()
    {
        return;
    }
    let json = serde_json::from_slice::<Value>(body).is_ok();
    headers.push((
        "content-type".to_owned(),
        if json {
            "application/json"
        } else {
            "text/plain; charset=utf-8"
        }
        .to_owned(),
    ));
}

fn route_reply(route: &Route, params: &HashMap<String, String>, req: &Request<'_>) -> Reply {
    if let Some(wanted) = req.header_value("X-Mock-Example") {
        if let Some(variant) = find_variant(&route.variants, wanted) {
            return variant_reply(route, variant, params, req);
        }
        return Reply::json(
            404,
            json!({ "error": "mock-example-unknown", "example": wanted }),
            route.source.clone(),
        );
    }
    if let Some(generator) = &route.generator {
        return generator_reply(generator, route, req);
    }
    if let Some(variant) = pick_variant(&route.variants, req) {
        return variant_reply(route, variant, params, req);
    }
    Reply::json(200, "{}", route.source.clone())
}

/// Statut, en-têtes et body d'une réponse avant chaos.
type BaseReply = (u16, Vec<(String, String)>, Option<String>);

fn rule_reply(
    state: &State,
    rule: &Rule,
    respond: &MockRespond,
    route: Option<&Route>,
    params: &HashMap<String, String>,
    req: &Request<'_>,
) -> Reply {
    let mut base: Option<BaseReply> = None;
    if let Some(name) = &respond.example {
        let variant = route
            .and_then(|route| find_variant(&route.variants, name))
            .or_else(|| {
                state
                    .routes
                    .iter()
                    .find_map(|route| find_variant(&route.variants, name))
            });
        if let Some(variant) = variant {
            base = Some((
                variant.status,
                variant.headers.clone(),
                variant.body.clone(),
            ));
        }
    }
    let status = respond
        .status
        .or(base.as_ref().map(|(status, _, _)| *status))
        .unwrap_or(200);
    let mut headers = base
        .as_ref()
        .map(|(_, headers, _)| headers.clone())
        .unwrap_or_default();
    for (name, value) in pairs(&respond.headers) {
        if let Some(slot) = headers
            .iter_mut()
            .find(|(known, _)| known.eq_ignore_ascii_case(&name))
        {
            slot.1 = value;
        } else {
            headers.push((name, value));
        }
    }
    let body_template = respond
        .body
        .clone()
        .or_else(|| base.and_then(|(_, _, body)| body))
        .unwrap_or_default();
    let mut rng = Rng::new(uf_vars::dynamic::seed());
    let with_params = Request {
        method: req.method,
        path: req.path,
        query: req.query,
        headers: req.headers,
        json: req.json,
        body: req.body,
        params,
    };
    let body = with_params.render(&body_template, &mut rng).into_bytes();
    for (_, value) in &mut headers {
        *value = with_params.render(value, &mut rng);
    }
    ensure_content_type(&mut headers, &body);
    Reply {
        status,
        headers,
        body,
        source: format!("rule:{}", rule.id),
        drop: false,
    }
}

fn generator_reply(generator: &Generator, route: &Route, req: &Request<'_>) -> Reply {
    match generator {
        Generator::Graphql(graphql) => {
            let (query, operation) = match req.json {
                Some(json) => (
                    json.get("query")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    json.get("operationName")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                ),
                None => (
                    req.query_value("query").unwrap_or_default().to_owned(),
                    req.query_value("operationName").map(str::to_owned),
                ),
            };
            if query.trim().is_empty() {
                return Reply::json(
                    400,
                    json!({ "errors": [ { "message": "a GraphQL query is required" } ] }),
                    route.source.clone(),
                );
            }
            let data = graphql.execute(&query, operation.as_deref(), &Value::Null);
            Reply::json(200, data, route.source.clone())
        }
        Generator::Soap(soap) => {
            let fail = req.header_value("x-mock-fault").is_some_and(|value| {
                !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
            });
            if fail {
                let fault = soap_fault(soap.version);
                return Reply {
                    status: 500,
                    headers: vec![(
                        "content-type".to_owned(),
                        soap_content_type(soap.version).to_owned(),
                    )],
                    body: fault.into_bytes(),
                    source: route.source.clone(),
                    drop: false,
                };
            }
            let body = std::str::from_utf8(req.body).unwrap_or_default();
            let action = req
                .header_value("soapaction")
                .map(|value| value.trim_matches('"').trim().to_owned());
            let operation = action
                .as_deref()
                .and_then(|action| {
                    soap.operations
                        .iter()
                        .find(|operation| operation.action == action)
                })
                .or_else(|| soap_operation(body, &soap.operations))
                .or_else(|| (soap.operations.len() == 1).then(|| &soap.operations[0]));
            let Some(operation) = operation else {
                return Reply::json(
                    400,
                    json!({ "error": "mock-soap-operation-unknown" }),
                    route.source.clone(),
                );
            };
            let envelope =
                uf_soap::envelope::generate_response(&soap.wsdl, soap.version, operation);
            Reply {
                status: 200,
                headers: vec![(
                    "content-type".to_owned(),
                    soap_content_type(soap.version).to_owned(),
                )],
                body: envelope.into_bytes(),
                source: route.source.clone(),
                drop: false,
            }
        }
    }
}

fn soap_content_type(version: Version) -> &'static str {
    match version {
        Version::V11 => "text/xml; charset=utf-8",
        Version::V12 => "application/soap+xml; charset=utf-8",
    }
}

fn soap_fault(version: Version) -> String {
    match version {
        Version::V11 => concat!(
            "<soap:Envelope xmlns:soap=\"http://schemas.xmlsoap.org/soap/envelope/\">",
            "<soap:Body><soap:Fault><faultcode>soap:Server</faultcode>",
            "<faultstring>Mock fault</faultstring></soap:Fault></soap:Body></soap:Envelope>"
        )
        .to_owned(),
        Version::V12 => concat!(
            "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\">",
            "<soap:Body><soap:Fault><soap:Code><soap:Value>soap:Receiver</soap:Value></soap:Code>",
            "<soap:Reason><soap:Text xml:lang=\"en\">Mock fault</soap:Text></soap:Reason>",
            "</soap:Fault></soap:Body></soap:Envelope>"
        )
        .to_owned(),
    }
}

/// Opération SOAP dont l'élément ouvre le `Body` de l'enveloppe.
fn soap_operation<'a>(body: &str, operations: &'a [Operation]) -> Option<&'a Operation> {
    let mut rest = body;
    let mut seen_body = false;
    loop {
        let lt = rest.find('<')?;
        let after = &rest[lt + 1..];
        if after.starts_with('/') || after.starts_with('!') || after.starts_with('?') {
            rest = after;
            continue;
        }
        let end = after.find(|c: char| c.is_whitespace() || c == '>' || c == '/')?;
        let qname = &after[..end];
        let local = qname.rsplit(':').next().unwrap_or(qname);
        if seen_body {
            return operations.iter().find(|operation| operation.name == local);
        }
        if local.eq_ignore_ascii_case("body") {
            seen_body = true;
        }
        let gt = after.find('>')?;
        rest = &after[gt + 1..];
    }
}
