//! Générateurs JavaScript : fetch, axios, Node http et clients GraphQL.

use super::{
    CodeGen, CodegenBody, CodegenHeader, CodegenOptions, CodegenRequest, finish, graphql_parts,
    indent, is_https,
};

/// Chaîne littérale JavaScript (JSON est un sous-ensemble de JS pour les chaînes).
pub(super) fn js(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())
}

fn is_content_type(header: &CodegenHeader) -> bool {
    header.name.eq_ignore_ascii_case("content-type")
}

fn header_entries(request: &CodegenRequest, skip_content_type: bool) -> Vec<(String, String)> {
    request
        .headers
        .iter()
        .filter(|header| !(skip_content_type && is_content_type(header)))
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect()
}

/// Objet JavaScript multi-lignes, indenté au niveau demandé.
fn js_headers(entries: &[(String, String)], level: usize, options: &CodegenOptions) -> String {
    if entries.is_empty() {
        return "{}".to_owned();
    }
    let inner = indent(options, level + 1);
    let outer = indent(options, level);
    let mut out = String::from("{\n");
    for (name, value) in entries {
        out.push_str(&format!("{inner}{}: {},\n", js(name), js(value)));
    }
    out.push_str(&format!("{outer}}}"));
    out
}

fn render_fetch(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let form = matches!(request.body, CodegenBody::Form(_));
    let headers = header_entries(request, form);
    let header_block = js_headers(&headers, 1, options);
    let body = match &request.body {
        CodegenBody::None => String::new(),
        CodegenBody::Text(text) => format!(",\n{i1}body: {},", js(text)),
        CodegenBody::File(path) => {
            format!(",\n{i1}body: await Deno.readFile({}),", js(path))
        }
        CodegenBody::Form(parts) => {
            let mut lines = String::new();
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => lines.push_str(&format!(
                        "{i2}form.append({}, new Blob([await Deno.readFile({})]), {});\n",
                        js(&part.name),
                        js(path),
                        js(super::file_name(path))
                    )),
                    (None, Some(value)) => lines.push_str(&format!(
                        "{i2}form.append({}, {});\n",
                        js(&part.name),
                        js(value)
                    )),
                    _ => {}
                }
            }
            format!(
                ",\n{i1}body: (() => {{\n{i2}const form = new FormData();\n{lines}{i2}return form;\n{i1}}})(),"
            )
        }
    };
    format!(
        "const response = await fetch({}, {{\n{i1}method: {},\n{i1}headers: {}{}\n}});\nconst data = await response.text();\nconsole.log(data);",
        js(&request.url),
        js(&request.method),
        header_block,
        body
    )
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
        finish(render_fetch, request, options)
    }
}

fn render_axios(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut imports = String::from("import axios from \"axios\";\n");
    let mut prelude = String::new();
    let mut data: Option<String> = None;
    let mut fs_imported = false;
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => data = Some(js(text)),
        CodegenBody::File(path) => {
            imports.push_str("import { readFileSync } from \"node:fs\";\n");
            data = Some(format!("readFileSync({})", js(path)));
        }
        CodegenBody::Form(parts) => {
            let mut lines = String::from("const form = new FormData();\n");
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        if !fs_imported {
                            imports.push_str("import { readFileSync } from \"node:fs\";\n");
                            fs_imported = true;
                        }
                        lines.push_str(&format!(
                            "form.append({}, new Blob([readFileSync({})]), {});\n",
                            js(&part.name),
                            js(path),
                            js(super::file_name(path))
                        ));
                    }
                    (None, Some(value)) => {
                        lines.push_str(&format!(
                            "form.append({}, {});\n",
                            js(&part.name),
                            js(value)
                        ));
                    }
                    _ => {}
                }
            }
            prelude = lines;
            data = Some("form".to_owned());
        }
    }
    let headers = header_entries(request, form);
    let header_block = js_headers(&headers, 1, options);
    let mut out = imports;
    out.push('\n');
    if !prelude.is_empty() {
        out.push_str(&prelude);
        out.push('\n');
    }
    out.push_str(&format!(
        "const response = await axios.request({{\n{i1}method: {},\n{i1}url: {},\n{i1}headers: {}",
        js(&request.method),
        js(&request.url),
        header_block
    ));
    if let Some(data) = data {
        out.push_str(&format!(",\n{i1}data: {data}"));
    }
    out.push_str("\n});\nconsole.log(response.data);");
    out
}

#[derive(Debug)]
pub struct Axios;
impl CodeGen for Axios {
    fn id(&self) -> &'static str {
        "axios"
    }
    fn label(&self) -> &'static str {
        "JavaScript axios"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_axios, request, options)
    }
}

const NODE_BOUNDARY: &str = "----ufetchBoundary";

fn multipart_head(boundary: &str, part: &super::CodegenPart, with_file: bool) -> String {
    let disposition = if with_file {
        format!(
            "form-data; name=\"{}\"; filename=\"{}\"",
            part.name,
            super::file_name(part.file.as_deref().unwrap_or("fichier"))
        )
    } else {
        format!("form-data; name=\"{}\"", part.name)
    };
    let mut head = format!("--{boundary}\r\nContent-Disposition: {disposition}\r\n");
    if let Some(content_type) = &part.content_type {
        head.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    head.push_str("\r\n");
    head
}

fn render_node_http(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let module = if is_https(&request.url) {
        "node:https"
    } else {
        "node:http"
    };
    let mut imports = String::new();
    let mut prelude = String::new();
    let mut body: Option<&str> = None;
    let mut headers = header_entries(request, false);
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            prelude = format!("const body = {};\n", js(text));
            body = Some("body");
        }
        CodegenBody::File(path) => {
            imports.push_str("const { readFileSync } = require(\"node:fs\");\n\n");
            prelude = format!("const body = readFileSync({});\n", js(path));
            body = Some("body");
        }
        CodegenBody::Form(parts) => {
            if parts.iter().any(|part| part.file.is_some()) {
                imports.push_str("const { readFileSync } = require(\"node:fs\");\n\n");
            }
            let mut lines = format!("const boundary = {NODE_BOUNDARY:?};\nconst chunks = [];\n");
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        let head = multipart_head(NODE_BOUNDARY, part, true);
                        lines.push_str(&format!("chunks.push(Buffer.from({}));\n", js(&head)));
                        lines.push_str(&format!("chunks.push(readFileSync({}));\n", js(path)));
                        lines.push_str("chunks.push(Buffer.from(\"\\r\\n\"));\n");
                    }
                    (None, Some(value)) => {
                        let mut text = multipart_head(NODE_BOUNDARY, part, false);
                        text.push_str(value);
                        text.push_str("\r\n");
                        lines.push_str(&format!("chunks.push(Buffer.from({}));\n", js(&text)));
                    }
                    _ => {}
                }
            }
            lines.push_str(&format!(
                "chunks.push(Buffer.from(\"--{NODE_BOUNDARY}--\\r\\n\"));\n"
            ));
            lines.push_str("const body = Buffer.concat(chunks);\n");
            prelude = lines;
            body = Some("body");
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            {
                headers.push((
                    "Content-Type".to_owned(),
                    format!("multipart/form-data; boundary={NODE_BOUNDARY}"),
                ));
            }
        }
    }
    let header_block = js_headers(&headers, 1, options);
    let mut out = imports;
    out.push_str(&format!("const http = require(\"{module}\");\n\n"));
    if !prelude.is_empty() {
        out.push_str(&prelude);
        out.push('\n');
    }
    out.push_str(&format!(
        "const req = http.request({}, {{\n{i1}method: {},\n{i1}headers: {header_block},\n}}, (res) => {{\n{i2}let data = \"\";\n{i2}res.setEncoding(\"utf8\");\n{i2}res.on(\"data\", (chunk) => {{\n{i2}{i1}data += chunk;\n{i2}}});\n{i2}res.on(\"end\", () => {{\n{i2}{i1}console.log(data);\n{i2}}});\n}});\nreq.on(\"error\", console.error);\n",
        js(&request.url),
        js(&request.method)
    ));
    if body.is_some() {
        out.push_str("req.write(body);\n");
    }
    out.push_str("req.end();");
    out
}

#[derive(Debug)]
pub struct NodeHttp;
impl CodeGen for NodeHttp {
    fn id(&self) -> &'static str {
        "node-http"
    }
    fn label(&self) -> &'static str {
        "Node.js http"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_node_http, request, options)
    }
}

/// Apollo Client : requête ou mutation GraphQL extraite du body JSON, avec
/// repli sur fetch pour une requête HTTP ordinaire.
fn render_graphql_apollo(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let Some(parts) = graphql_parts(request) else {
        return render_fetch(request, options);
    };
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let headers: Vec<(String, String)> = request
        .headers
        .iter()
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect();
    let header_block = js_headers(&headers, 2, options);
    let action = if parts.query.trim_start().starts_with("mutation") {
        "mutate"
    } else {
        "query"
    };
    let mut out = String::from(
        "import { ApolloClient, HttpLink, InMemoryCache, gql } from \"@apollo/client\";\n\n",
    );
    out.push_str(&format!(
        "const client = new ApolloClient({{\n{i1}link: new HttpLink({{\n{i2}uri: {},\n{i2}headers: {header_block},\n{i1}}}),\n{i1}cache: new InMemoryCache(),\n}});\n\n",
        js(&request.url)
    ));
    out.push_str(&format!("const document = gql({});\n\n", js(&parts.query)));
    out.push_str(&format!(
        "const result = await client.{action}({{\n{i1}query: document,\n"
    ));
    if let Some(variables) = &parts.variables {
        out.push_str(&format!(
            "{i1}variables: {},\n",
            serde_json::to_string(variables).unwrap_or_else(|_| "{}".to_owned())
        ));
    }
    out.push_str("});\nconsole.log(result.data);");
    out
}

#[derive(Debug)]
pub struct GraphqlApollo;
impl CodeGen for GraphqlApollo {
    fn id(&self) -> &'static str {
        "graphql-apollo"
    }
    fn label(&self) -> &'static str {
        "GraphQL Apollo Client"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_graphql_apollo, request, options)
    }
}

/// urql : document gql et client core ; repli sur fetch hors GraphQL.
fn render_graphql_urql(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let Some(parts) = graphql_parts(request) else {
        return render_fetch(request, options);
    };
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let headers: Vec<(String, String)> = request
        .headers
        .iter()
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect();
    let header_block = js_headers(&headers, 2, options);
    let action = if parts.query.trim_start().starts_with("mutation") {
        "mutation"
    } else {
        "query"
    };
    let variables = parts
        .variables
        .as_ref()
        .and_then(|value| serde_json::to_string(value).ok())
        .unwrap_or_else(|| "{}".to_owned());
    format!(
        "import {{ Client, cacheExchange, fetchExchange, gql }} from \"@urql/core\";\n\nconst client = new Client({{\n{i1}url: {},\n{i1}exchanges: [cacheExchange, fetchExchange],\n{i1}fetchOptions: {{\n{i2}headers: {header_block},\n{i1}}},\n}});\n\nconst document = gql({});\nconst result = await client.{action}(document, {variables}).toPromise();\nconsole.log(result.data);",
        js(&request.url),
        js(&parts.query)
    )
}

#[derive(Debug)]
pub struct GraphqlUrql;
impl CodeGen for GraphqlUrql {
    fn id(&self) -> &'static str {
        "graphql-urql"
    }
    fn label(&self) -> &'static str {
        "GraphQL urql"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_graphql_urql, request, options)
    }
}
