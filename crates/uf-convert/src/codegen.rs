//! Génération de code depuis une requête résolue (plan 23).

use serde_json::json;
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

#[derive(Debug, Clone, Default)]
pub struct CodegenOptions {
    /// Paires (nom, valeur) à remplacer par `<SECRET:nom>` dans la sortie.
    pub secrets: Vec<(String, String)>,
}

pub trait CodeGen {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String;
}

fn apply_secrets(mut text: String, options: &CodegenOptions) -> String {
    let mut secrets: Vec<&(String, String)> = options.secrets.iter().collect();
    secrets.sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
    for (name, value) in secrets {
        if !value.is_empty() {
            text = text.replace(value, &format!("<SECRET:{name}>"));
        }
    }
    text
}

/// Découpe une commande de type shell en argument, avec guillemets simples POSIX.
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn curl_args(request: &CodegenRequest) -> Vec<String> {
    let mut args = vec!["-X".to_owned(), request.method.clone(), request.url.clone()];
    for header in &request.headers {
        args.push("-H".to_owned());
        args.push(format!("{}: {}", header.name, header.value));
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            args.push("--data-raw".to_owned());
            args.push(text.clone());
        }
        CodegenBody::File(path) => {
            args.push("--data-binary".to_owned());
            args.push(format!("@{path}"));
        }
        CodegenBody::Form(parts) => {
            for part in parts {
                let mut value = match (&part.file, &part.value) {
                    (Some(path), _) => format!("@{path}"),
                    (None, Some(value)) => value.clone(),
                    (None, None) => String::new(),
                };
                if let Some(content_type) = &part.content_type {
                    value.push_str(&format!(";type={content_type}"));
                }
                args.push("-F".to_owned());
                args.push(format!("{}={value}", part.name));
            }
        }
    }
    args
}

#[derive(Debug)]
pub struct Curl;
impl CodeGen for Curl {
    fn id(&self) -> &'static str {
        "curl"
    }
    fn label(&self) -> &'static str {
        "cURL"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        let mut out = String::from("curl");
        for arg in curl_args(request) {
            out.push(' ');
            out.push_str(&quote(&arg));
        }
        apply_secrets(out, options)
    }
}

#[derive(Debug)]
pub struct Fetch;
impl CodeGen for Fetch {
    fn id(&self) -> &'static str {
        "fetch"
    }
    fn label(&self) -> &'static str {
        "JavaScript fetch"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        let headers: serde_json::Map<String, serde_json::Value> = request
            .headers
            .iter()
            .map(|header| (header.name.clone(), json!(header.value)))
            .collect();
        let header_literal = serde_json::to_string(&headers).unwrap_or_else(|_| "{}".to_owned());
        let body = match &request.body {
            CodegenBody::None => String::new(),
            CodegenBody::Text(text) => format!(
                ",\n  body: {},",
                serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
            ),
            CodegenBody::File(path) => format!(",\n  body: await Deno.readFile({path:?}),"),
            CodegenBody::Form(parts) => {
                let fields: Vec<String> = parts
                    .iter()
                    .map(|part| {
                        let value = part.value.clone().unwrap_or_default();
                        format!("form.append({:?}, {:?});", part.name, value)
                    })
                    .collect();
                format!(
                    ",\n  body: (() => {{ const form = new FormData(); {} return form; }})(),",
                    fields.join(" ")
                )
            }
        };
        let source = format!(
            "const response = await fetch({}, {{\n  method: {},\n  headers: {}{}\n}});\nconst data = await response.text();\nconsole.log(data);",
            quote(&request.url),
            serde_json::to_string(&request.method).unwrap_or_else(|_| "\"GET\"".to_owned()),
            header_literal,
            body
        );
        apply_secrets(source, options)
    }
}

#[derive(Debug)]
pub struct PythonRequests;
impl CodeGen for PythonRequests {
    fn id(&self) -> &'static str {
        "python-requests"
    }
    fn label(&self) -> &'static str {
        "Python requests"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        let headers: serde_json::Value = serde_json::Value::Object(
            request
                .headers
                .iter()
                .map(|h| (h.name.clone(), json!(h.value)))
                .collect(),
        );
        let mut arguments = vec![
            format!("{:?}", request.method),
            format!("{:?}", request.url),
            format!("headers={headers}"),
        ];
        match &request.body {
            CodegenBody::None => {}
            CodegenBody::Text(text) => arguments.push(format!("data={text:?}")),
            CodegenBody::File(path) => arguments.push(format!("data=open({path:?}, 'rb')")),
            CodegenBody::Form(parts) => {
                let mut files = Vec::new();
                for part in parts {
                    match (&part.file, &part.value) {
                        (Some(path), _) => {
                            files.push(format!("({:?}, open({path:?}, 'rb'))", part.name))
                        }
                        (None, Some(value)) => {
                            files.push(format!("({:?}, (None, {:?}))", part.name, value))
                        }
                        _ => {}
                    }
                }
                arguments.push(format!("files=[{}]", files.join(", ")));
            }
        }
        let source = format!(
            "import requests\n\nresponse = requests.request({})\nprint(response.text)",
            arguments.join(", ")
        );
        apply_secrets(source, options)
    }
}

/// Générateurs du lot 1 (le lot 2 viendra plus tard).
pub fn all() -> Vec<Box<dyn CodeGen>> {
    vec![Box::new(Curl), Box::new(Fetch), Box::new(PythonRequests)]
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
    fn generators_are_listed() {
        let ids = ids();
        assert!(ids.iter().any(|(id, _)| *id == "curl"));
        assert!(ids.iter().any(|(id, _)| *id == "fetch"));
        assert!(ids.iter().any(|(id, _)| *id == "python-requests"));
    }
}
