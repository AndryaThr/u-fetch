//! Génération de code depuis une requête résolue (plan 23, lots 1 et 2).
//!
//! Le registre all() et le trait CodeGen sont l'API publique. Chaque famille
//! de langage vit dans un sous-module ; les générateurs du lot 1 (curl, fetch,
//! python-requests) sont conservés.

mod dynamic;
mod jvm;
pub mod live;
mod native;
mod python;
mod shell;
mod soap;
mod web;

pub use dynamic::{DartHttp, PhpCurl, PhpGuzzle, RubyNetHttp};
pub use jvm::{CsharpHttpClient, CsharpRestSharp, JavaHttpClient, JavaOkHttp, KotlinOkHttp};
pub use native::{CCurl, GoNetHttp, RustReqwest, SwiftUrlSession};
pub use python::{GraphqlGql, PythonHttpx, PythonRequests};
pub use shell::{Curl, Httpie, Powershell, Wget, curl_args};
pub use soap::{SoapJaxWs, SoapPhp, SoapWcf, SoapZeep};
pub use web::{Axios, Fetch, GraphqlApollo, GraphqlUrql, NodeHttp};

use uf_model::CoreError;

#[derive(Debug, Clone, PartialEq)]
pub struct CodegenHeader {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodegenPart {
    pub name: String,
    pub value: Option<String>,
    pub file: Option<String>,
    pub content_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CodegenBody {
    None,
    Text(String),
    File(String),
    Form(Vec<CodegenPart>),
}

/// Une requête prête à être traduite (auth et variables déjà résolues).
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<CodegenHeader>,
    pub body: CodegenBody,
}

/// Options de génération.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenOptions {
    /// Paires (nom, valeur) à remplacer par <SECRET:nom> dans la sortie.
    pub secrets: Vec<(String, String)>,
    /// Largeur d'un niveau d'indentation, en espaces (2 par défaut).
    pub indent: usize,
    /// Conserve les variables {{nom}} : l'appelant fournit une requête non rendue.
    pub keep_variables: bool,
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self {
            secrets: Vec::new(),
            indent: 2,
            keep_variables: false,
        }
    }
}

pub trait CodeGen {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String;
}

fn sorted_secrets(options: &CodegenOptions) -> Vec<&(String, String)> {
    let mut secrets: Vec<&(String, String)> = options.secrets.iter().collect();
    secrets.sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
    secrets
}

fn apply_secrets(mut text: String, options: &CodegenOptions) -> String {
    for (name, value) in sorted_secrets(options) {
        if !value.is_empty() {
            text = text.replace(value.as_str(), &format!("<SECRET:{name}>"));
        }
    }
    text
}

fn mask_text(text: &mut String, options: &CodegenOptions) {
    for (name, value) in sorted_secrets(options) {
        if !value.is_empty() {
            *text = text.replace(value.as_str(), &format!("<SECRET:{name}>"));
        }
    }
}

/// Masque les secrets dans la requête AVANT le générateur : la valeur n'est
/// plus jamais échappée, donc remplacée par le marqueur dans la sortie même
/// lorsqu'elle contient des caractères échappés (guillemets, sauts de ligne).
fn mask_request(request: &CodegenRequest, options: &CodegenOptions) -> CodegenRequest {
    if options.secrets.is_empty() {
        return request.clone();
    }
    let mut out = request.clone();
    mask_text(&mut out.url, options);
    for header in &mut out.headers {
        mask_text(&mut header.name, options);
        mask_text(&mut header.value, options);
    }
    match &mut out.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => mask_text(text, options),
        CodegenBody::File(path) => mask_text(path, options),
        CodegenBody::Form(parts) => {
            for part in parts {
                mask_text(&mut part.name, options);
                if let Some(value) = &mut part.value {
                    mask_text(value, options);
                }
                if let Some(file) = &mut part.file {
                    mask_text(file, options);
                }
                if let Some(content_type) = &mut part.content_type {
                    mask_text(content_type, options);
                }
            }
        }
    }
    out
}

/// Exécute un générateur en masquant les secrets avant et après le rendu.
pub(crate) fn finish(
    render: fn(&CodegenRequest, &CodegenOptions) -> String,
    request: &CodegenRequest,
    options: &CodegenOptions,
) -> String {
    let masked = mask_request(request, options);
    apply_secrets(render(&masked, options), options)
}

/// Comme les générateurs internes, pour un générateur fourni par l'hôte : `render`
/// ne reçoit aucun secret, et sa sortie est masquée à son tour.
pub fn masked<E>(
    request: &CodegenRequest,
    options: &CodegenOptions,
    render: impl FnOnce(&CodegenRequest) -> Result<String, E>,
) -> Result<String, E> {
    let source = render(&mask_request(request, options))?;
    Ok(apply_secrets(source, options))
}

pub(crate) fn indent_unit(options: &CodegenOptions) -> String {
    " ".repeat(options.indent.max(1))
}

/// Indentation d'un nombre de niveaux (0, 1, 2…).
pub(crate) fn indent(options: &CodegenOptions, levels: usize) -> String {
    indent_unit(options).repeat(levels)
}

pub(crate) fn header<'a>(request: &'a CodegenRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

pub(crate) fn is_https(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
}

/// Nom de fichier affiché dans un multipart à partir d'un chemin.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("fichier")
}

/// Parties d'une requête GraphQL, extraites du body JSON ou de l'URL (GET).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GraphqlParts {
    pub query: String,
    pub variables: Option<serde_json::Value>,
    pub operation_name: Option<String>,
}

/// Une requête GraphQL POST porte son body en JSON ; une requête GET porte
/// query, variables et operationName dans l'URL. On ne s'appuie que sur ce
/// que le coeur a bien voulu mettre dans CodegenRequest.
pub(crate) fn graphql_parts(request: &CodegenRequest) -> Option<GraphqlParts> {
    match &request.body {
        CodegenBody::Text(text) => {
            let value: serde_json::Value = serde_json::from_str(text).ok()?;
            let object = value.as_object()?;
            let query = object.get("query")?.as_str()?;
            Some(GraphqlParts {
                query: query.to_owned(),
                variables: object.get("variables").filter(|v| !v.is_null()).cloned(),
                operation_name: object
                    .get("operationName")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
            })
        }
        CodegenBody::None => {
            let (_, query) = request.url.split_once('?')?;
            let mut query_text = None;
            let mut variables = None;
            let mut operation_name = None;
            for pair in query.split('&') {
                let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                let key = percent_decode(key);
                let value = percent_decode(value);
                match key.as_str() {
                    "query" => query_text = Some(value),
                    "variables" if !value.is_empty() => {
                        variables = serde_json::from_str(&value).ok();
                    }
                    "operationName" if !value.is_empty() => operation_name = Some(value),
                    _ => {}
                }
            }
            Some(GraphqlParts {
                query: query_text?,
                variables,
                operation_name,
            })
        }
        _ => None,
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Tous les générateurs, dans l'ordre d'affichage du registre.
pub fn all() -> Vec<Box<dyn CodeGen>> {
    vec![
        Box::new(Curl),
        Box::new(Fetch),
        Box::new(PythonRequests),
        Box::new(Wget),
        Box::new(Httpie),
        Box::new(Powershell),
        Box::new(Axios),
        Box::new(NodeHttp),
        Box::new(PythonHttpx),
        Box::new(GoNetHttp),
        Box::new(JavaOkHttp),
        Box::new(JavaHttpClient),
        Box::new(CsharpHttpClient),
        Box::new(CsharpRestSharp),
        Box::new(PhpGuzzle),
        Box::new(PhpCurl),
        Box::new(RubyNetHttp),
        Box::new(RustReqwest),
        Box::new(SwiftUrlSession),
        Box::new(KotlinOkHttp),
        Box::new(DartHttp),
        Box::new(CCurl),
        Box::new(GraphqlApollo),
        Box::new(GraphqlUrql),
        Box::new(GraphqlGql),
        Box::new(SoapZeep),
        Box::new(SoapJaxWs),
        Box::new(SoapWcf),
        Box::new(SoapPhp),
    ]
}

pub fn get(id: &str) -> Option<Box<dyn CodeGen>> {
    all().into_iter().find(|generator| generator.id() == id)
}

pub fn ids() -> Vec<(&'static str, &'static str)> {
    all()
        .iter()
        .map(|generator| (generator.id(), generator.label()))
        .collect()
}

pub fn generate(
    id: &str,
    request: &CodegenRequest,
    options: &CodegenOptions,
) -> Result<String, CoreError> {
    let generator =
        get(id).ok_or_else(|| CoreError::new("codegen-unknown").arg("generator", id))?;
    Ok(generator.generate(request, options))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CodegenRequest {
        CodegenRequest {
            method: "POST".into(),
            url: "https://example.test/path?q=a b".into(),
            headers: vec![
                CodegenHeader {
                    name: "Content-Type".into(),
                    value: "application/json".into(),
                },
                CodegenHeader {
                    name: "X-Qute".into(),
                    value: "it's a \"quote\" $HOME".into(),
                },
            ],
            body: CodegenBody::Text("{\"a\": \"é\"}".into()),
        }
    }

    #[test]
    fn curl_escapes_and_masks_secrets() {
        let options = CodegenOptions {
            secrets: vec![("token".into(), "s3cr3t".into())],
            ..CodegenOptions::default()
        };
        let request = CodegenRequest {
            headers: vec![
                CodegenHeader {
                    name: "Authorization".into(),
                    value: "Bearer s3cr3t".into(),
                },
                CodegenHeader {
                    name: "X-Quoted".into(),
                    value: "it's $HOME".into(),
                },
            ],
            ..sample()
        };
        let source = generate("curl", &request, &options).unwrap();
        assert!(source.contains("<SECRET:token>"));
        assert!(!source.contains("s3cr3t"));
        assert!(source.contains("'\\''"));
        assert!(generate("inconnu", &sample(), &options).unwrap_err().code == "codegen-unknown");
    }

    #[test]
    fn all_generators_are_listed_with_unique_ids() {
        let ids = ids();
        let mut unique: Vec<&str> = ids.iter().map(|(id, _)| *id).collect();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        for id in [
            "curl",
            "fetch",
            "python-requests",
            "wget",
            "httpie",
            "powershell",
            "axios",
            "node-http",
            "python-httpx",
            "go",
            "java-okhttp",
            "java-httpclient",
            "csharp-httpclient",
            "csharp-restsharp",
            "php-guzzle",
            "php-curl",
            "ruby",
            "rust-reqwest",
            "swift",
            "kotlin-okhttp",
            "dart-http",
            "c-curl",
            "graphql-apollo",
            "graphql-urql",
            "graphql-gql",
            "soap-zeep",
            "soap-jaxws",
            "soap-wcf",
            "soap-php",
        ] {
            assert!(get(id).is_some(), "générateur absent : {id}");
        }
        assert!(ids.iter().all(|(_, label)| !label.is_empty()));
    }

    #[test]
    fn every_generator_hides_secrets_even_escaped() {
        let secret = "s3c'r\"e\nt";
        let options = CodegenOptions {
            secrets: vec![("token".into(), secret.into())],
            ..CodegenOptions::default()
        };
        let mut request = sample();
        request.headers.push(CodegenHeader {
            name: "Authorization".into(),
            value: format!("Bearer {secret}"),
        });
        for generator in all() {
            let source = generator.generate(&request, &options);
            assert!(!source.contains("s3c'r"), "{}", generator.id());
            assert!(
                source.contains("<SECRET:token>"),
                "{} ne masque pas le secret",
                generator.id()
            );
        }
    }

    #[test]
    fn graphql_parts_from_json_and_get() {
        let request = CodegenRequest {
            method: "POST".into(),
            url: "https://example.test/graphql".into(),
            headers: vec![],
            body: CodegenBody::Text(
                "{\"query\":\"query Q { ok }\",\"variables\":{\"a\":1},\"operationName\":\"Q\"}"
                    .into(),
            ),
        };
        let parts = graphql_parts(&request).unwrap();
        assert_eq!(parts.query, "query Q { ok }");
        assert_eq!(parts.variables.unwrap()["a"], 1);
        assert_eq!(parts.operation_name.as_deref(), Some("Q"));

        let get = CodegenRequest {
            method: "GET".into(),
            url: "https://example.test/graphql?query=query%20Q%20%7Bok%7D&variables=%7B%7D".into(),
            headers: vec![],
            body: CodegenBody::None,
        };
        assert_eq!(graphql_parts(&get).unwrap().query, "query Q {ok}");
    }
}
