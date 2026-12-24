//! Structure des documents OpenAPI 3.x et AsyncAPI 2.x/3.x, en tables : la
//! validation et la complétion de l'éditeur lisent les mêmes (plan 53).

/// Forme d'une valeur.
#[derive(Debug, Clone, Copy)]
pub enum Shape {
    Any,
    Text,
    Flag,
    /// Une des valeurs données.
    OneOf(&'static [&'static str]),
    Texts,
    Object(&'static Def),
    /// Objet à clés libres.
    Map(&'static Def),
    List(&'static Def),
}

/// Quand un champ est exigé : version mineure à partir de laquelle il ne l'est plus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    No,
    Always,
    Until(u8),
}

/// Champ : nom, forme, exigence, version mineure qui l'apporte.
#[derive(Debug, Clone, Copy)]
pub struct Field(pub &'static str, pub Shape, pub Need, pub u8);

/// Objet décrit par une spécification.
#[derive(Debug)]
pub struct Def {
    pub fields: &'static [Field],
    /// Forme des autres clés ; `None` : elles sont inconnues (hors `x-…`).
    pub rest: Option<Shape>,
}

use Need::{Always, No, Until};
use Shape::{Any, Flag, List, Map, Object, OneOf, Text, Texts};

const fn f(name: &'static str, shape: Shape) -> Field {
    Field(name, shape, No, 0)
}
const fn req(name: &'static str, shape: Shape) -> Field {
    Field(name, shape, Always, 0)
}
const fn since(minor: u8, name: &'static str, shape: Shape) -> Field {
    Field(name, shape, No, minor)
}

static FREE: Def = Def {
    fields: &[],
    rest: Some(Any),
};
static CONTACT: Def = Def {
    fields: &[f("name", Text), f("url", Text), f("email", Text)],
    rest: None,
};
static LICENSE: Def = Def {
    fields: &[
        req("name", Text),
        f("url", Text),
        since(1, "identifier", Text),
    ],
    rest: None,
};
static DOCS: Def = Def {
    fields: &[f("description", Text), req("url", Text)],
    rest: None,
};
static VARIABLE: Def = Def {
    fields: &[
        f("enum", Texts),
        f("default", Any),
        f("description", Text),
        f("examples", Texts),
    ],
    rest: None,
};
static SERVER: Def = Def {
    fields: &[
        req("url", Text),
        f("description", Text),
        f("variables", Map(&VARIABLE)),
        since(2, "name", Text),
    ],
    rest: None,
};
static TAG: Def = Def {
    fields: &[
        req("name", Text),
        f("description", Text),
        f("externalDocs", Object(&DOCS)),
        since(2, "summary", Text),
        since(2, "parent", Text),
        since(2, "kind", Text),
    ],
    rest: None,
};
static INFO: Def = Def {
    fields: &[
        req("title", Text),
        req("version", Any),
        since(1, "summary", Text),
        f("description", Text),
        f("termsOfService", Text),
        f("contact", Object(&CONTACT)),
        f("license", Object(&LICENSE)),
    ],
    rest: None,
};
/// Schéma JSON : les mots-clés inconnus y sont permis.
pub static SCHEMA: Def = Def {
    fields: &[
        f("type", Any),
        f("title", Text),
        f("description", Text),
        f("format", Text),
        f("properties", Map(&SCHEMA)),
        f("required", Texts),
        f("items", Object(&SCHEMA)),
        f("prefixItems", List(&SCHEMA)),
        f("additionalProperties", Object(&SCHEMA)),
        f("patternProperties", Map(&SCHEMA)),
        f("enum", Any),
        f("const", Any),
        f("default", Any),
        f("example", Any),
        f("examples", Any),
        f("allOf", List(&SCHEMA)),
        f("oneOf", List(&SCHEMA)),
        f("anyOf", List(&SCHEMA)),
        f("not", Object(&SCHEMA)),
        f("nullable", Flag),
        f("discriminator", Any),
        f("minimum", Any),
        f("maximum", Any),
        f("minLength", Any),
        f("maxLength", Any),
        f("minItems", Any),
        f("maxItems", Any),
        f("uniqueItems", Flag),
        f("pattern", Text),
        f("readOnly", Flag),
        f("writeOnly", Flag),
        f("deprecated", Flag),
        f("$ref", Text),
        f("$defs", Map(&SCHEMA)),
    ],
    rest: Some(Any),
};
static EXAMPLE: Def = Def {
    fields: &[
        f("summary", Text),
        f("description", Text),
        f("value", Any),
        f("externalValue", Text),
        since(2, "dataValue", Any),
        since(2, "serializedValue", Text),
    ],
    rest: None,
};
static ENCODING: Def = Def {
    fields: &[
        f("contentType", Text),
        f("headers", Map(&HEADER)),
        f("style", Text),
        f("explode", Flag),
        f("allowReserved", Flag),
    ],
    rest: Some(Any),
};
static MEDIA: Def = Def {
    fields: &[
        f("schema", Object(&SCHEMA)),
        f("example", Any),
        f("examples", Map(&EXAMPLE)),
        f("encoding", Map(&ENCODING)),
        since(2, "itemSchema", Object(&SCHEMA)),
        since(2, "itemEncoding", Object(&ENCODING)),
        since(2, "prefixEncoding", List(&ENCODING)),
    ],
    rest: None,
};
static HEADER: Def = Def {
    fields: &[
        f("description", Text),
        f("required", Flag),
        f("deprecated", Flag),
        f("style", Text),
        f("explode", Flag),
        f("schema", Object(&SCHEMA)),
        f("example", Any),
        f("examples", Map(&EXAMPLE)),
        f("content", Map(&MEDIA)),
    ],
    rest: None,
};
static PARAMETER: Def = Def {
    fields: &[
        req("name", Text),
        req(
            "in",
            OneOf(&["query", "header", "path", "cookie", "querystring"]),
        ),
        f("description", Text),
        f("required", Flag),
        f("deprecated", Flag),
        f("allowEmptyValue", Flag),
        f("style", Text),
        f("explode", Flag),
        f("allowReserved", Flag),
        f("schema", Object(&SCHEMA)),
        f("example", Any),
        f("examples", Map(&EXAMPLE)),
        f("content", Map(&MEDIA)),
    ],
    rest: None,
};
static BODY: Def = Def {
    fields: &[
        f("description", Text),
        req("content", Map(&MEDIA)),
        f("required", Flag),
    ],
    rest: None,
};
static LINK: Def = Def {
    fields: &[
        f("operationRef", Text),
        f("operationId", Text),
        f("parameters", Any),
        f("requestBody", Any),
        f("description", Text),
        f("server", Object(&SERVER)),
    ],
    rest: None,
};
static RESPONSE: Def = Def {
    fields: &[
        Field("description", Text, Until(2), 0),
        since(2, "summary", Text),
        f("headers", Map(&HEADER)),
        f("content", Map(&MEDIA)),
        f("links", Map(&LINK)),
    ],
    rest: None,
};
pub static RESPONSES: Def = Def {
    fields: &[f("default", Object(&RESPONSE))],
    rest: Some(Object(&RESPONSE)),
};
/// Rappel : une expression, puis un chemin.
static CALLBACK: Def = Def {
    fields: &[],
    rest: Some(Object(&PATH_ITEM)),
};
pub static OPERATION: Def = Def {
    fields: &[
        f("tags", Texts),
        f("summary", Text),
        f("description", Text),
        f("externalDocs", Object(&DOCS)),
        f("operationId", Text),
        f("parameters", List(&PARAMETER)),
        f("requestBody", Object(&BODY)),
        Field("responses", Object(&RESPONSES), Until(1), 0),
        f("callbacks", Map(&CALLBACK)),
        f("deprecated", Flag),
        f("security", List(&FREE)),
        f("servers", List(&SERVER)),
    ],
    rest: None,
};
static PATH_ITEM: Def = Def {
    fields: &[
        f("$ref", Text),
        f("summary", Text),
        f("description", Text),
        f("get", Object(&OPERATION)),
        f("put", Object(&OPERATION)),
        f("post", Object(&OPERATION)),
        f("delete", Object(&OPERATION)),
        f("options", Object(&OPERATION)),
        f("head", Object(&OPERATION)),
        f("patch", Object(&OPERATION)),
        f("trace", Object(&OPERATION)),
        since(2, "query", Object(&OPERATION)),
        since(2, "additionalOperations", Map(&OPERATION)),
        f("servers", List(&SERVER)),
        f("parameters", List(&PARAMETER)),
    ],
    rest: None,
};
pub static PATHS: Def = Def {
    fields: &[],
    rest: Some(Object(&PATH_ITEM)),
};
static FLOW: Def = Def {
    fields: &[
        f("authorizationUrl", Text),
        f("tokenUrl", Text),
        f("refreshUrl", Text),
        since(2, "deviceAuthorizationUrl", Text),
        f("scopes", Any),
        f("availableScopes", Any),
    ],
    rest: None,
};
static FLOWS: Def = Def {
    fields: &[
        f("implicit", Object(&FLOW)),
        f("password", Object(&FLOW)),
        f("clientCredentials", Object(&FLOW)),
        f("authorizationCode", Object(&FLOW)),
        since(2, "deviceAuthorization", Object(&FLOW)),
    ],
    rest: None,
};
static SECURITY_SCHEME: Def = Def {
    fields: &[
        req("type", Text),
        f("description", Text),
        f("name", Text),
        f("in", Text),
        f("scheme", Text),
        f("bearerFormat", Text),
        f("flows", Object(&FLOWS)),
        f("openIdConnectUrl", Text),
        f("scopes", Any),
        since(2, "oauth2MetadataUrl", Text),
        since(2, "deprecated", Flag),
    ],
    rest: None,
};
static COMPONENTS: Def = Def {
    fields: &[
        f("schemas", Map(&SCHEMA)),
        f("responses", Map(&RESPONSE)),
        f("parameters", Map(&PARAMETER)),
        f("examples", Map(&EXAMPLE)),
        f("requestBodies", Map(&BODY)),
        f("headers", Map(&HEADER)),
        f("securitySchemes", Map(&SECURITY_SCHEME)),
        f("links", Map(&LINK)),
        f("callbacks", Map(&CALLBACK)),
        since(1, "pathItems", Map(&PATH_ITEM)),
        since(2, "mediaTypes", Map(&MEDIA)),
    ],
    rest: None,
};
pub static OPENAPI: Def = Def {
    fields: &[
        req("openapi", Text),
        req("info", Object(&INFO)),
        since(1, "jsonSchemaDialect", Text),
        since(2, "$self", Text),
        f("servers", List(&SERVER)),
        Field("paths", Object(&PATHS), Until(1), 0),
        since(1, "webhooks", Map(&PATH_ITEM)),
        f("components", Object(&COMPONENTS)),
        f("security", List(&FREE)),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
    ],
    rest: None,
};

// ------------------------------------------------------------------ AsyncAPI

static ASYNC_INFO: Def = Def {
    fields: &[
        req("title", Text),
        req("version", Any),
        f("description", Text),
        f("termsOfService", Text),
        f("contact", Object(&CONTACT)),
        f("license", Object(&LICENSE)),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
    ],
    rest: None,
};
static ASYNC_PARAMETER: Def = Def {
    fields: &[
        f("description", Text),
        f("schema", Object(&SCHEMA)),
        f("location", Text),
        f("enum", Texts),
        f("default", Any),
        f("examples", Any),
    ],
    rest: None,
};
static MESSAGE_EXAMPLE: Def = Def {
    fields: &[
        f("name", Text),
        f("summary", Text),
        f("headers", Any),
        f("payload", Any),
    ],
    rest: None,
};
/// Message, ou `oneOf` de messages (2.x).
static MESSAGE: Def = Def {
    fields: &[
        f("messageId", Text),
        f("name", Text),
        f("title", Text),
        f("summary", Text),
        f("description", Text),
        f("contentType", Text),
        f("schemaFormat", Text),
        f("headers", Object(&SCHEMA)),
        f("payload", Object(&SCHEMA)),
        f("correlationId", Any),
        f("examples", List(&MESSAGE_EXAMPLE)),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
        f("bindings", Any),
        f("traits", Any),
        f("oneOf", List(&MESSAGE)),
    ],
    rest: None,
};
static ASYNC_OPERATION_2: Def = Def {
    fields: &[
        f("operationId", Text),
        f("summary", Text),
        f("description", Text),
        f("message", Object(&MESSAGE)),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
        f("security", Any),
        f("bindings", Any),
        f("traits", Any),
    ],
    rest: None,
};
static CHANNEL_2: Def = Def {
    fields: &[
        f("$ref", Text),
        f("description", Text),
        f("servers", Texts),
        f("subscribe", Object(&ASYNC_OPERATION_2)),
        f("publish", Object(&ASYNC_OPERATION_2)),
        f("parameters", Map(&ASYNC_PARAMETER)),
        f("bindings", Any),
    ],
    rest: None,
};
static ASYNC_SERVER_2: Def = Def {
    fields: &[
        req("url", Text),
        req("protocol", Text),
        f("protocolVersion", Any),
        f("description", Text),
        f("variables", Map(&VARIABLE)),
        f("security", Any),
        f("tags", List(&TAG)),
        f("bindings", Any),
    ],
    rest: None,
};
static ASYNC_COMPONENTS: Def = Def {
    fields: &[
        f("schemas", Map(&SCHEMA)),
        f("messages", Map(&MESSAGE)),
        f("parameters", Map(&ASYNC_PARAMETER)),
        f("securitySchemes", Map(&SECURITY_SCHEME)),
        f("servers", Any),
        f("serverVariables", Any),
        f("channels", Any),
        f("operations", Any),
        f("replies", Any),
        f("replyAddresses", Any),
        f("correlationIds", Any),
        f("externalDocs", Any),
        f("tags", Any),
        f("operationTraits", Any),
        f("messageTraits", Any),
        f("serverBindings", Any),
        f("channelBindings", Any),
        f("operationBindings", Any),
        f("messageBindings", Any),
    ],
    rest: None,
};
pub static ASYNCAPI_2: Def = Def {
    fields: &[
        req("asyncapi", Text),
        f("id", Text),
        req("info", Object(&ASYNC_INFO)),
        f("servers", Map(&ASYNC_SERVER_2)),
        f("defaultContentType", Text),
        req("channels", Map(&CHANNEL_2)),
        f("components", Object(&ASYNC_COMPONENTS)),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
    ],
    rest: None,
};
static ASYNC_SERVER_3: Def = Def {
    fields: &[
        req("host", Text),
        req("protocol", Text),
        f("protocolVersion", Any),
        f("pathname", Text),
        f("title", Text),
        f("summary", Text),
        f("description", Text),
        f("variables", Map(&VARIABLE)),
        f("security", Any),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
        f("bindings", Any),
    ],
    rest: None,
};
static CHANNEL_3: Def = Def {
    fields: &[
        f("address", Any),
        f("messages", Map(&MESSAGE)),
        f("title", Text),
        f("summary", Text),
        f("description", Text),
        f("servers", List(&FREE)),
        f("parameters", Map(&ASYNC_PARAMETER)),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
        f("bindings", Any),
    ],
    rest: None,
};
static ASYNC_OPERATION_3: Def = Def {
    fields: &[
        req("action", OneOf(&["send", "receive"])),
        req("channel", Object(&FREE)),
        f("title", Text),
        f("summary", Text),
        f("description", Text),
        f("messages", List(&FREE)),
        f("reply", Any),
        f("tags", List(&TAG)),
        f("externalDocs", Object(&DOCS)),
        f("security", Any),
        f("bindings", Any),
        f("traits", Any),
    ],
    rest: None,
};
pub static ASYNCAPI_3: Def = Def {
    fields: &[
        req("asyncapi", Text),
        f("id", Text),
        req("info", Object(&ASYNC_INFO)),
        f("servers", Map(&ASYNC_SERVER_3)),
        f("defaultContentType", Text),
        f("channels", Map(&CHANNEL_3)),
        f("operations", Map(&ASYNC_OPERATION_3)),
        f("components", Object(&ASYNC_COMPONENTS)),
    ],
    rest: None,
};

/// Racine et version mineure d'après la version déclarée.
pub fn root(kind: &str, version: &str) -> Option<(&'static Def, u8)> {
    let mut parts = version.split('.');
    let major = parts.next()?;
    let minor: u8 = parts.next()?.parse().ok()?;
    match (kind, major) {
        ("openapi", "3") if minor <= 2 => Some((&OPENAPI, minor)),
        ("asyncapi", "2") => Some((&ASYNCAPI_2, u8::MAX)),
        ("asyncapi", "3") => Some((&ASYNCAPI_3, u8::MAX)),
        _ => None,
    }
}

/// Clés permises à l'endroit `path` (segments depuis la racine) et si elles sont
/// exigées ; vide où tout est permis.
pub fn keys(root: (&'static Def, u8), path: &[String]) -> Vec<(&'static str, bool)> {
    let (mut def, minor) = root;
    // Vrai : les clés d'ici sont libres (noms de schémas, chemins).
    let mut free = false;
    for step in path {
        if free {
            free = false;
            continue;
        }
        let shape = def
            .fields
            .iter()
            .find(|field| field.0 == step)
            .map(|field| field.1)
            .or(def.rest);
        match shape {
            Some(Object(next)) => def = next,
            Some(Map(next) | List(next)) => {
                def = next;
                free = true;
            }
            _ => return Vec::new(),
        }
    }
    if free {
        return Vec::new();
    }
    def.fields
        .iter()
        .filter(|field| field.3 <= minor)
        .map(|field| {
            let required = match field.2 {
                No => false,
                Always => true,
                Until(until) => minor < until,
            };
            (field.0, required)
        })
        .collect()
}
