//! Générateurs Python : requests, httpx et gql (GraphQL).

use super::{
    CodeGen, CodegenBody, CodegenOptions, CodegenPart, CodegenRequest, file_name, finish,
    graphql_parts, indent,
};

/// Chaîne littérale Python à guillemets doubles.
pub(super) fn py_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn py_headers_block(request: &CodegenRequest, level: usize, options: &CodegenOptions) -> String {
    if request.headers.is_empty() {
        return "{}".to_owned();
    }
    let inner = indent(options, level + 1);
    let outer = indent(options, level);
    let mut out = String::from("{\n");
    for header in &request.headers {
        out.push_str(&format!(
            "{inner}{}: {},\n",
            py_string(&header.name),
            py_string(&header.value)
        ));
    }
    out.push_str(&format!("{outer}}}"));
    out
}

fn requests_form(parts: &[CodegenPart], level: usize, options: &CodegenOptions) -> String {
    let inner = indent(options, level + 1);
    let outer = indent(options, level);
    let mut items = Vec::new();
    for part in parts {
        match (&part.file, &part.value) {
            (Some(path), _) => {
                let tuple = match &part.content_type {
                    Some(content_type) => format!(
                        "({}, open({}, \"rb\"), {})",
                        py_string(file_name(path)),
                        py_string(path),
                        py_string(content_type)
                    ),
                    None => format!("open({}, \"rb\")", py_string(path)),
                };
                items.push(format!("{}: {}", py_string(&part.name), tuple));
            }
            (None, Some(value)) => {
                let tuple = match &part.content_type {
                    Some(content_type) => {
                        format!("(None, {}, {})", py_string(value), py_string(content_type))
                    }
                    None => format!("(None, {})", py_string(value)),
                };
                items.push(format!("{}: {}", py_string(&part.name), tuple));
            }
            _ => {}
        }
    }
    if items.is_empty() {
        return "{}".to_owned();
    }
    let mut out = String::from("{\n");
    for item in items {
        out.push_str(&format!("{inner}{item},\n"));
    }
    out.push_str(&format!("{outer}}}"));
    out
}

fn httpx_form(parts: &[CodegenPart], level: usize, options: &CodegenOptions) -> String {
    let inner = indent(options, level + 1);
    let outer = indent(options, level);
    let mut items = Vec::new();
    for part in parts {
        match (&part.file, &part.value) {
            (Some(path), _) => {
                let content_type = part
                    .content_type
                    .as_deref()
                    .unwrap_or("application/octet-stream");
                items.push(format!(
                    "({}, ({}, open({}, \"rb\"), {}))",
                    py_string(&part.name),
                    py_string(file_name(path)),
                    py_string(path),
                    py_string(content_type)
                ));
            }
            (None, Some(value)) => {
                let tuple = match &part.content_type {
                    Some(content_type) => {
                        format!("(None, {}, {})", py_string(value), py_string(content_type))
                    }
                    None => format!("(None, {})", py_string(value)),
                };
                items.push(format!("({}, {})", py_string(&part.name), tuple));
            }
            _ => {}
        }
    }
    if items.is_empty() {
        return "[]".to_owned();
    }
    let mut out = String::from("[\n");
    for item in items {
        out.push_str(&format!("{inner}{item},\n"));
    }
    out.push_str(&format!("{outer}]"));
    out
}

pub(super) fn render_python_requests(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let headers = py_headers_block(request, 0, options);
    let mut out = format!(
        "import requests\n\nheaders = {headers}\n\nresponse = requests.request(\n{i1}{},\n{i1}{},\n{i1}headers=headers,\n",
        py_string(&request.method),
        py_string(&request.url)
    );
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            // Avant 2.32, requests compte les caractères et non les octets :
            // un texte accentué partirait tronqué.
            let encode = if text.is_ascii() {
                ""
            } else {
                ".encode(\"utf-8\")"
            };
            out.push_str(&format!("{i1}data={}{encode},\n", py_string(text)));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!("{i1}data=open({}, \"rb\"),\n", py_string(path)));
        }
        CodegenBody::Form(parts) => {
            let form = requests_form(parts, 1, options);
            out.push_str(&format!("{i1}files={form},\n"));
        }
    }
    out.push_str(")\nprint(response.text)");
    out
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
        finish(render_python_requests, request, options)
    }
}

fn render_python_httpx(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let headers = py_headers_block(request, 0, options);
    let mut out = format!(
        "import httpx\n\nheaders = {headers}\n\nresponse = httpx.request(\n{i1}{},\n{i1}{},\n{i1}headers=headers,\n",
        py_string(&request.method),
        py_string(&request.url)
    );
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            out.push_str(&format!("{i1}content={},\n", py_string(text)));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!("{i1}content=open({}, \"rb\"),\n", py_string(path)));
        }
        CodegenBody::Form(parts) => {
            let files = httpx_form(parts, 1, options);
            out.push_str(&format!("{i1}files={files},\n"));
        }
    }
    out.push_str(")\nprint(response.text)");
    out
}

#[derive(Debug)]
pub struct PythonHttpx;
impl CodeGen for PythonHttpx {
    fn id(&self) -> &'static str {
        "python-httpx"
    }
    fn label(&self) -> &'static str {
        "Python httpx"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_python_httpx, request, options)
    }
}

fn py_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "None".to_owned(),
        serde_json::Value::Bool(true) => "True".to_owned(),
        serde_json::Value::Bool(false) => "False".to_owned(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::String(text) => py_string(text),
        serde_json::Value::Array(items) => format!(
            "[{}]",
            items.iter().map(py_value).collect::<Vec<_>>().join(", ")
        ),
        serde_json::Value::Object(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, value)| format!("{}: {}", py_string(key), py_value(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// gql : client Python sur transport httpx ; repli sur httpx hors GraphQL.
fn render_graphql_gql(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let Some(parts) = graphql_parts(request) else {
        return render_python_httpx(request, options);
    };
    let i1 = indent(options, 1);
    let headers = py_headers_block(request, 1, options);
    let mut out = format!(
        "from gql import Client, gql\nfrom gql.transport.httpx import HTTPXTransport\n\ntransport = HTTPXTransport(\n{i1}url={},\n{i1}headers={headers},\n)\nclient = Client(transport=transport)\nquery = gql({})\n",
        py_string(&request.url),
        py_string(&parts.query)
    );
    match (&parts.variables, &parts.operation_name) {
        (Some(variables), Some(name)) => out.push_str(&format!(
            "result = client.execute(query, variable_values={}, operation_name={})\n",
            py_value(variables),
            py_string(name)
        )),
        (Some(variables), None) => out.push_str(&format!(
            "result = client.execute(query, variable_values={})\n",
            py_value(variables)
        )),
        (None, Some(name)) => out.push_str(&format!(
            "result = client.execute(query, operation_name={})\n",
            py_string(name)
        )),
        (None, None) => out.push_str("result = client.execute(query)\n"),
    }
    out.push_str("print(result)");
    out
}

#[derive(Debug)]
pub struct GraphqlGql;
impl CodeGen for GraphqlGql {
    fn id(&self) -> &'static str {
        "graphql-gql"
    }
    fn label(&self) -> &'static str {
        "GraphQL Python gql"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_graphql_gql, request, options)
    }
}
