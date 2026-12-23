//! Générateurs natifs : Go net/http, Rust reqwest, Swift URLSession et C libcurl.

use std::collections::BTreeSet;

use super::{CodeGen, CodegenBody, CodegenOptions, CodegenRequest, file_name, finish, indent};

pub(super) fn go_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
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

/// Corps multipart Go avec les imports qu'il exige.
fn go_form(parts: &[super::CodegenPart]) -> (String, BTreeSet<&'static str>) {
    let mut imports: BTreeSet<&'static str> = BTreeSet::new();
    imports.insert("bytes");
    imports.insert("mime/multipart");
    let mut out =
        String::from("\tvar payload bytes.Buffer\n\twriter := multipart.NewWriter(&payload)\n");
    for part in parts {
        match (&part.file, &part.value) {
            (Some(path), _) => {
                imports.insert("os");
                if let Some(content_type) = &part.content_type {
                    imports.insert("net/textproto");
                    out.push_str("\theader := make(textproto.MIMEHeader)\n");
                    out.push_str(&format!(
                        "\theader.Set(\"Content-Disposition\", {})\n",
                        go_string(&format!(
                            "form-data; name=\"{}\"; filename=\"{}\"",
                            part.name,
                            file_name(path)
                        ))
                    ));
                    out.push_str(&format!(
                        "\theader.Set(\"Content-Type\", {})\n",
                        go_string(content_type)
                    ));
                    out.push_str("\tpart, err := writer.CreatePart(header)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n");
                } else {
                    out.push_str(&format!(
                        "\tpart, err := writer.CreateFormFile({}, {})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n",
                        go_string(&part.name),
                        go_string(file_name(path))
                    ));
                }
                out.push_str(&format!(
                    "\tfile, err := os.Open({})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\tio.Copy(part, file)\n\tfile.Close()\n",
                    go_string(path)
                ));
            }
            (None, Some(value)) => match &part.content_type {
                Some(content_type) => {
                    imports.insert("net/textproto");
                    out.push_str("\theader := make(textproto.MIMEHeader)\n");
                    out.push_str(&format!(
                        "\theader.Set(\"Content-Disposition\", {})\n",
                        go_string(&format!("form-data; name=\"{}\"", part.name))
                    ));
                    out.push_str(&format!(
                        "\theader.Set(\"Content-Type\", {})\n",
                        go_string(content_type)
                    ));
                    out.push_str("\tpart, err := writer.CreatePart(header)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n");
                    out.push_str(&format!("\tpart.Write([]byte({}))\n", go_string(value)));
                }
                None => {
                    out.push_str(&format!(
                        "\twriter.WriteField({}, {})\n",
                        go_string(&part.name),
                        go_string(value)
                    ));
                }
            },
            _ => {}
        }
    }
    out.push_str("\twriter.Close()\n");
    (out, imports)
}

fn render_go(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let mut imports: BTreeSet<&'static str> = BTreeSet::new();
    imports.insert("fmt");
    imports.insert("io");
    imports.insert("net/http");
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut prelude = String::new();
    let body_expr = match &request.body {
        CodegenBody::None => "nil".to_owned(),
        CodegenBody::Text(text) => {
            imports.insert("strings");
            format!("strings.NewReader({})", go_string(text))
        }
        CodegenBody::File(path) => {
            imports.insert("os");
            format!(
                "func() io.Reader {{ file, err := os.Open({}); if err != nil {{ panic(err) }}; return file }}()",
                go_string(path)
            )
        }
        CodegenBody::Form(parts) => {
            let (code, extra) = go_form(parts);
            prelude = code;
            imports.extend(extra);
            "&payload".to_owned()
        }
    };
    let mut out = String::from("package main\n\nimport (\n");
    for import in &imports {
        out.push_str(&format!("\t{import:?}\n"));
    }
    out.push_str(")\n\nfunc main() {\n");
    out.push_str(&prelude);
    out.push_str(&format!(
        "\treq, err := http.NewRequest({}, {}, {body_expr})\n",
        go_string(&request.method),
        go_string(&request.url)
    ));
    out.push_str("\tif err != nil {\n\t\tpanic(err)\n\t}\n");
    for h in &request.headers {
        if form && h.name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "\treq.Header.Set({}, {})\n",
            go_string(&h.name),
            go_string(&h.value)
        ));
    }
    if form {
        out.push_str("\treq.Header.Set(\"Content-Type\", writer.FormDataContentType())\n");
    }
    out.push_str(
        "\tres, err := http.DefaultClient.Do(req)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n",
    );
    out.push_str("\tdefer res.Body.Close()\n\tdata, err := io.ReadAll(res.Body)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tfmt.Println(string(data))\n}\n");
    let _ = options;
    let _ = indent(options, 1);
    out
}

#[derive(Debug)]
pub struct GoNetHttp;
impl CodeGen for GoNetHttp {
    fn id(&self) -> &'static str {
        "go"
    }
    fn label(&self) -> &'static str {
        "Go net/http"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_go, request, options)
    }
}

fn rust_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn render_rust_reqwest(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut prelude = String::new();
    let mut out = String::from(
        "use reqwest::Method;\n\n#[tokio::main]\nasync fn main() -> Result<(), Box<dyn std::error::Error>> {\n",
    );
    out.push_str(&format!(
        "{i1}let client = reqwest::Client::new();\n{i1}let mut request = client.request(Method::from_bytes({}.as_bytes())?, {});\n",
        rust_string(&request.method),
        rust_string(&request.url)
    ));
    for h in &request.headers {
        if form && h.name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "{i1}request = request.header({}, {});\n",
            rust_string(&h.name),
            rust_string(&h.value)
        ));
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            out.push_str(&format!(
                "{i1}request = request.body({});\n",
                rust_string(text)
            ));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!(
                "{i1}request = request.body(std::fs::read({})?);\n",
                rust_string(path)
            ));
        }
        CodegenBody::Form(parts) => {
            let mut form_lines = format!("{i1}let mut form = reqwest::multipart::Form::new();\n");
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        let content_type = part
                            .content_type
                            .as_deref()
                            .unwrap_or("application/octet-stream");
                        form_lines.push_str(&format!(
                            "{i1}form = form.part({}, reqwest::multipart::Part::bytes(std::fs::read({})?).file_name({}).mime_str({})?);\n",
                            rust_string(&part.name),
                            rust_string(path),
                            rust_string(file_name(path)),
                            rust_string(content_type)
                        ));
                    }
                    (None, Some(value)) => match &part.content_type {
                        Some(content_type) => form_lines.push_str(&format!(
                            "{i1}form = form.part({}, reqwest::multipart::Part::text({}).mime_str({})?);\n",
                            rust_string(&part.name),
                            rust_string(value),
                            rust_string(content_type)
                        )),
                        None => form_lines.push_str(&format!(
                            "{i1}form = form.text({}, {});\n",
                            rust_string(&part.name),
                            rust_string(value)
                        )),
                    },
                    _ => {}
                }
            }
            form_lines.push_str(&format!("{i1}request = request.multipart(form);\n"));
            prelude = form_lines;
        }
    }
    out.push_str(&prelude);
    out.push_str(&format!(
        "{i1}let response = request.send().await?;\n{i1}println!(\"{{}}\", response.text().await?);\n{i1}Ok(())\n}}\n"
    ));
    out
}

#[derive(Debug)]
pub struct RustReqwest;
impl CodeGen for RustReqwest {
    fn id(&self) -> &'static str {
        "rust-reqwest"
    }
    fn label(&self) -> &'static str {
        "Rust reqwest"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_rust_reqwest, request, options)
    }
}

fn swift_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn render_swift(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let i3 = indent(options, 3);
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut out = String::from("import Foundation\n\n");
    out.push_str(&format!(
        "var request = URLRequest(url: URL(string: {})!)\n",
        swift_string(&request.url)
    ));
    out.push_str(&format!(
        "request.httpMethod = {}\n",
        swift_string(&request.method)
    ));
    for h in &request.headers {
        if form && h.name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "request.setValue({}, forHTTPHeaderField: {})\n",
            swift_string(&h.value),
            swift_string(&h.name)
        ));
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            out.push_str(&format!(
                "request.httpBody = {}.data(using: .utf8)\n",
                swift_string(text)
            ));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!(
                "request.httpBody = try! Data(contentsOf: URL(fileURLWithPath: {}))\n",
                swift_string(path)
            ));
        }
        CodegenBody::Form(parts) => {
            out.push_str("let boundary = \"----ufetchBoundary\"\nvar body = Data()\n");
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        let mut tail = format!(
                            "\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                            part.name,
                            file_name(path)
                        );
                        if let Some(content_type) = &part.content_type {
                            tail.push_str(&format!("Content-Type: {content_type}\r\n"));
                        }
                        tail.push_str("\r\n");
                        out.push_str(&format!(
                            "body.append((\"--\" + boundary + {}).data(using: .utf8)!)\n",
                            swift_string(&tail)
                        ));
                        out.push_str(&format!(
                            "body.append(try! Data(contentsOf: URL(fileURLWithPath: {})))\n",
                            swift_string(path)
                        ));
                        out.push_str("body.append(\"\\r\\n\".data(using: .utf8)!)\n");
                    }
                    (None, Some(value)) => {
                        let mut tail = format!(
                            "\r\nContent-Disposition: form-data; name=\"{}\"\r\n",
                            part.name
                        );
                        if let Some(content_type) = &part.content_type {
                            tail.push_str(&format!("Content-Type: {content_type}\r\n"));
                        }
                        tail.push_str("\r\n");
                        tail.push_str(value);
                        tail.push_str("\r\n");
                        out.push_str(&format!(
                            "body.append((\"--\" + boundary + {}).data(using: .utf8)!)\n",
                            swift_string(&tail)
                        ));
                    }
                    _ => {}
                }
            }
            out.push_str("body.append(\"--\\(boundary)--\\r\\n\".data(using: .utf8)!)\n");
            out.push_str("request.setValue(\"multipart/form-data; boundary=\\(boundary)\", forHTTPHeaderField: \"Content-Type\")\nrequest.httpBody = body\n");
        }
    }
    let _ = i1;
    let _ = i2;
    let _ = i3;
    out.push_str("let semaphore = DispatchSemaphore(value: 0)\n");
    out.push_str(&format!(
        "let task = URLSession.shared.dataTask(with: request) {{ data, response, error in\n{i1}if let data = data {{\n{i1}{i1}print(String(decoding: data, as: UTF8.self))\n{i1}}}\n{i1}semaphore.signal()\n}}\ntask.resume()\nsemaphore.wait()\n"
    ));
    out
}

#[derive(Debug)]
pub struct SwiftUrlSession;
impl CodeGen for SwiftUrlSession {
    fn id(&self) -> &'static str {
        "swift"
    }
    fn label(&self) -> &'static str {
        "Swift URLSession"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_swift, request, options)
    }
}

fn c_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\{:03o}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn render_c_curl(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut out = String::from(
        "#include <curl/curl.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\nint main(void) {\n",
    );
    out.push_str(&format!(
        "{i1}CURL *curl = curl_easy_init();\n{i1}if (!curl) {{\n{i2}return 1;\n{i1}}}\n"
    ));
    out.push_str(&format!("{i1}struct curl_slist *headers = NULL;\n"));
    for h in &request.headers {
        if form && h.name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "{i1}headers = curl_slist_append(headers, {});\n",
            c_string(&format!("{}: {}", h.name, h.value))
        ));
    }
    out.push_str(&format!(
        "{i1}curl_easy_setopt(curl, CURLOPT_URL, {});\n",
        c_string(&request.url)
    ));
    out.push_str(&format!(
        "{i1}curl_easy_setopt(curl, CURLOPT_CUSTOMREQUEST, {});\n",
        c_string(&request.method)
    ));
    out.push_str(&format!(
        "{i1}curl_easy_setopt(curl, CURLOPT_HTTPHEADER, headers);\n"
    ));
    let mut cleanup = String::new();
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            out.push_str(&format!("{i1}char body[] = {};\n", c_string(text)));
            out.push_str(&format!(
                "{i1}curl_easy_setopt(curl, CURLOPT_POSTFIELDS, body);\n{i1}curl_easy_setopt(curl, CURLOPT_POSTFIELDSIZE, (long)(sizeof(body) - 1));\n"
            ));
        }
        CodegenBody::File(path) => {
            out.push_str(&format!(
                "{i1}FILE *file = fopen({}, \"rb\");\n{i1}if (!file) {{\n{i2}return 1;\n{i1}}}\n",
                c_string(path)
            ));
            out.push_str(&format!(
                "{i1}fseek(file, 0, SEEK_END);\n{i1}long size = ftell(file);\n{i1}fseek(file, 0, SEEK_SET);\n{i1}char *body = (char *)malloc((size_t)size + 1);\n{i1}if (!body) {{\n{i2}return 1;\n{i1}}}\n{i1}fread(body, 1, (size_t)size, file);\n{i1}fclose(file);\n{i1}curl_easy_setopt(curl, CURLOPT_POSTFIELDS, body);\n{i1}curl_easy_setopt(curl, CURLOPT_POSTFIELDSIZE, size);\n"
            ));
            cleanup.push_str(&format!("{i1}free(body);\n"));
        }
        CodegenBody::Form(parts) => {
            out.push_str(&format!(
                "{i1}curl_mime *mime = curl_mime_init(curl);\n{i1}curl_mimepart *part = NULL;\n"
            ));
            for part in parts {
                out.push_str(&format!("{i1}part = curl_mime_addpart(mime);\n"));
                out.push_str(&format!(
                    "{i1}curl_mime_name(part, {});\n",
                    c_string(&part.name)
                ));
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        out.push_str(&format!(
                            "{i1}curl_mime_filedata(part, {});\n{i1}curl_mime_filename(part, {});\n",
                            c_string(path),
                            c_string(file_name(path))
                        ));
                        if let Some(content_type) = &part.content_type {
                            out.push_str(&format!(
                                "{i1}curl_mime_type(part, {});\n",
                                c_string(content_type)
                            ));
                        }
                    }
                    (None, Some(value)) => {
                        out.push_str(&format!(
                            "{i1}curl_mime_data(part, {}, CURL_ZERO_TERMINATED);\n",
                            c_string(value)
                        ));
                        if let Some(content_type) = &part.content_type {
                            out.push_str(&format!(
                                "{i1}curl_mime_type(part, {});\n",
                                c_string(content_type)
                            ));
                        }
                    }
                    _ => {}
                }
            }
            out.push_str(&format!(
                "{i1}curl_easy_setopt(curl, CURLOPT_MIMEPOST, mime);\n"
            ));
        }
    }
    out.push_str(&format!(
        "{i1}CURLcode result = curl_easy_perform(curl);\n{i1}if (result != CURLE_OK) {{\n{i2}fprintf(stderr, \"%s\\n\", curl_easy_strerror(result));\n{i1}}}\n"
    ));
    out.push_str(&cleanup);
    if form {
        out.push_str(&format!("{i1}curl_mime_free(mime);\n"));
    }
    out.push_str(&format!(
        "{i1}curl_slist_free_all(headers);\n{i1}curl_easy_cleanup(curl);\n{i1}return result == CURLE_OK ? 0 : 1;\n}}\n"
    ));
    out
}

#[derive(Debug)]
pub struct CCurl;
impl CodeGen for CCurl {
    fn id(&self) -> &'static str {
        "c-curl"
    }
    fn label(&self) -> &'static str {
        "C libcurl"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_c_curl, request, options)
    }
}
