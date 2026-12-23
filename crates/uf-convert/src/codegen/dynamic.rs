//! Générateurs dynamiques : PHP Guzzle et cURL, Ruby Net::HTTP, Dart http.

use super::{
    CodeGen, CodegenBody, CodegenOptions, CodegenPart, CodegenRequest, file_name, finish, indent,
};

/// Chaîne littérale PHP ou Ruby à guillemets simples (seuls \ et ' sont spéciaux).
pub(super) fn single_quoted(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn dart_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn guzzle_multipart(parts: &[CodegenPart], options: &CodegenOptions) -> String {
    let i2 = indent(options, 3);
    let i3 = indent(options, 4);
    let mut out = String::new();
    for part in parts {
        out.push_str(&format!("{i2}[\n"));
        out.push_str(&format!("{i3}'name' => {},\n", single_quoted(&part.name)));
        match (&part.file, &part.value) {
            (Some(path), _) => {
                out.push_str(&format!(
                    "{i3}'contents' => fopen({}, 'r'),\n",
                    single_quoted(path)
                ));
                out.push_str(&format!(
                    "{i3}'filename' => {},\n",
                    single_quoted(file_name(path))
                ));
                if let Some(content_type) = &part.content_type {
                    out.push_str(&format!(
                        "{i3}'headers' => ['Content-Type' => {}],\n",
                        single_quoted(content_type)
                    ));
                }
            }
            (None, Some(value)) => {
                out.push_str(&format!("{i3}'contents' => {},\n", single_quoted(value)));
                if let Some(content_type) = &part.content_type {
                    out.push_str(&format!(
                        "{i3}'headers' => ['Content-Type' => {}],\n",
                        single_quoted(content_type)
                    ));
                }
            }
            _ => {}
        }
        out.push_str(&format!("{i2}],\n"));
    }
    out
}

fn render_php_guzzle(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let i3 = indent(options, 3);
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut out = String::from(
        "<?php\nrequire 'vendor/autoload.php';\n\n$client = new \\GuzzleHttp\\Client();\n$response = $client->request(",
    );
    out.push_str(&format!(
        "{}, {},\n{i1}[\n",
        single_quoted(&request.method),
        single_quoted(&request.url)
    ));
    let headers: Vec<_> = request
        .headers
        .iter()
        .filter(|h| !(form && h.name.eq_ignore_ascii_case("content-type")))
        .collect();
    if !headers.is_empty() {
        out.push_str(&format!("{i2}'headers' => [\n"));
        for h in headers {
            out.push_str(&format!(
                "{i3}{} => {},\n",
                single_quoted(&h.name),
                single_quoted(&h.value)
            ));
        }
        out.push_str(&format!("{i2}],\n"));
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            out.push_str(&format!("{i2}'body' => {},\n", single_quoted(text)));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!(
                "{i2}'body' => fopen({}, 'r'),\n",
                single_quoted(path)
            ));
        }
        CodegenBody::Form(parts) => {
            out.push_str(&format!("{i2}'multipart' => [\n"));
            out.push_str(&guzzle_multipart(parts, options));
            out.push_str(&format!("{i2}],\n"));
        }
    }
    out.push_str(&format!("{i1}]\n);\necho $response->getBody();\n"));
    out
}

#[derive(Debug)]
pub struct PhpGuzzle;
impl CodeGen for PhpGuzzle {
    fn id(&self) -> &'static str {
        "php-guzzle"
    }
    fn label(&self) -> &'static str {
        "PHP Guzzle"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_php_guzzle, request, options)
    }
}

fn php_curl_form(parts: &[CodegenPart], options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let mut out = String::new();
    let mut index = 0;
    for part in parts {
        match (&part.file, &part.value) {
            (Some(path), _) => {
                let content_type = part
                    .content_type
                    .as_deref()
                    .unwrap_or("application/octet-stream");
                out.push_str(&format!(
                    "{i1}{} => new CURLFile({}, {}, {}),\n",
                    single_quoted(&part.name),
                    single_quoted(path),
                    single_quoted(content_type),
                    single_quoted(file_name(path))
                ));
            }
            (None, Some(value)) => {
                out.push_str(&format!(
                    "{i1}{} => {},\n",
                    single_quoted(&part.name),
                    single_quoted(value)
                ));
            }
            _ => {}
        }
        index += 1;
    }
    let _ = index;
    out
}

pub(super) fn render_php_curl(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut out = String::from("<?php\n$ch = curl_init();\n");
    out.push_str(&format!(
        "curl_setopt($ch, CURLOPT_URL, {});\n",
        single_quoted(&request.url)
    ));
    out.push_str("curl_setopt($ch, CURLOPT_RETURNTRANSFER, true);\n");
    out.push_str(&format!(
        "curl_setopt($ch, CURLOPT_CUSTOMREQUEST, {});\n",
        single_quoted(&request.method)
    ));
    let headers: Vec<_> = request
        .headers
        .iter()
        .filter(|h| !(form && h.name.eq_ignore_ascii_case("content-type")))
        .collect();
    if !headers.is_empty() {
        out.push_str("curl_setopt($ch, CURLOPT_HTTPHEADER, [\n");
        for h in headers {
            out.push_str(&format!(
                "{i1}{},\n",
                single_quoted(&format!("{}: {}", h.name, h.value))
            ));
        }
        out.push_str("]);\n");
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            out.push_str(&format!(
                "curl_setopt($ch, CURLOPT_POSTFIELDS, {});\n",
                single_quoted(text)
            ));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!(
                "curl_setopt($ch, CURLOPT_POSTFIELDS, file_get_contents({}));\n",
                single_quoted(path)
            ));
        }
        CodegenBody::Form(parts) => {
            out.push_str("curl_setopt($ch, CURLOPT_POSTFIELDS, [\n");
            out.push_str(&php_curl_form(parts, options));
            out.push_str("]);\n");
        }
    }
    out.push_str("$response = curl_exec($ch);\ncurl_close($ch);\necho $response;\n");
    out
}

#[derive(Debug)]
pub struct PhpCurl;
impl CodeGen for PhpCurl {
    fn id(&self) -> &'static str {
        "php-curl"
    }
    fn label(&self) -> &'static str {
        "PHP cURL"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_php_curl, request, options)
    }
}

fn render_ruby(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let form = matches!(request.body, CodegenBody::Form(_));
    let has_body = !matches!(request.body, CodegenBody::None);
    let mut out = format!(
        "require 'net/http'\nrequire 'uri'\n\nuri = URI.parse({})\nhttp = Net::HTTP.new(uri.host, uri.port)\nhttp.use_ssl = uri.scheme == 'https'\nrequest = Net::HTTPGenericRequest.new({}, {has_body}, true, uri.request_uri)\n",
        single_quoted(&request.url),
        single_quoted(&request.method)
    );
    for h in &request.headers {
        if form && h.name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "request[{}] = {}\n",
            single_quoted(&h.name),
            single_quoted(&h.value)
        ));
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            out.push_str(&format!("request.body = {}\n", single_quoted(text)));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!(
                "request.body = File.binread({})\n",
                single_quoted(path)
            ));
        }
        CodegenBody::Form(parts) => {
            out.push_str("request.set_form([\n");
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => out.push_str(&format!(
                        "{i1}[{}, File.open({}, 'rb')],\n",
                        single_quoted(&part.name),
                        single_quoted(path)
                    )),
                    (None, Some(value)) => out.push_str(&format!(
                        "{i1}[{}, {}],\n",
                        single_quoted(&part.name),
                        single_quoted(value)
                    )),
                    _ => {}
                }
            }
            out.push_str("], 'multipart/form-data')\n");
        }
    }
    out.push_str("response = http.request(request)\nputs response.body\n");
    out
}

#[derive(Debug)]
pub struct RubyNetHttp;
impl CodeGen for RubyNetHttp {
    fn id(&self) -> &'static str {
        "ruby"
    }
    fn label(&self) -> &'static str {
        "Ruby Net::HTTP"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_ruby, request, options)
    }
}

fn render_dart_http(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let mut imports = String::from("import 'package:http/http.dart' as http;\n");
    if matches!(request.body, CodegenBody::File(_)) {
        imports.push_str("import 'dart:io';\n");
    }
    let mut out = format!("{imports}\nFuture<void> main() async {{\n");
    match &request.body {
        CodegenBody::Form(parts) => {
            out.push_str(&format!(
                "{i1}final request = http.MultipartRequest({}, Uri.parse({}));\n",
                dart_string(&request.method),
                dart_string(&request.url)
            ));
            for h in &request.headers {
                if h.name.eq_ignore_ascii_case("content-type") {
                    continue;
                }
                out.push_str(&format!(
                    "{i1}request.headers[{}] = {};\n",
                    dart_string(&h.name),
                    dart_string(&h.value)
                ));
            }
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => out.push_str(&format!(
                        "{i1}request.files.add(await http.MultipartFile.fromPath({}, {}));\n",
                        dart_string(&part.name),
                        dart_string(path)
                    )),
                    (None, Some(value)) => out.push_str(&format!(
                        "{i1}request.fields[{}] = {};\n",
                        dart_string(&part.name),
                        dart_string(value)
                    )),
                    _ => {}
                }
            }
        }
        body => {
            out.push_str(&format!(
                "{i1}final request = http.Request({}, Uri.parse({}));\n",
                dart_string(&request.method),
                dart_string(&request.url)
            ));
            for h in &request.headers {
                out.push_str(&format!(
                    "{i1}request.headers[{}] = {};\n",
                    dart_string(&h.name),
                    dart_string(&h.value)
                ));
            }
            match body {
                CodegenBody::Text(text) => {
                    out.push_str(&format!("{i1}request.body = {};\n", dart_string(text)));
                }
                CodegenBody::File(path) => {
                    out.push_str(&format!(
                        "{i1}request.bodyBytes = await File({}).readAsBytes();\n",
                        dart_string(path)
                    ));
                }
                _ => {}
            }
        }
    }
    let _ = i2;
    out.push_str(&format!(
        "{i1}final response = await http.Response.fromStream(await request.send());\n{i1}print(response.body);\n}}\n"
    ));
    out
}

#[derive(Debug)]
pub struct DartHttp;
impl CodeGen for DartHttp {
    fn id(&self) -> &'static str {
        "dart-http"
    }
    fn label(&self) -> &'static str {
        "Dart http"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_dart_http, request, options)
    }
}
