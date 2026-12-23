//! Générateurs JVM et .NET : Java OkHttp et HttpClient, C# HttpClient et
//! RestSharp, Kotlin OkHttp.

use super::{
    CodeGen, CodegenBody, CodegenOptions, CodegenPart, CodegenRequest, file_name, finish, header,
    indent,
};

pub(super) fn java_string(value: &str) -> String {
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

fn kotlin_string(value: &str) -> String {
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

/// Suffixe de continuation Java/Kotlin : ligne vide indentée.
fn java_chain(level: usize, options: &CodegenOptions) -> String {
    indent(options, level)
}

fn okhttp_media(content_type: Option<&str>) -> String {
    match content_type {
        Some(value) => format!("MediaType.parse({})", java_string(value)),
        None => "null".to_owned(),
    }
}

fn kotlin_media(content_type: Option<&str>) -> String {
    format!(
        "{}.toMediaType()",
        kotlin_string(content_type.unwrap_or("application/octet-stream"))
    )
}

fn render_java_okhttp(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let i3 = indent(options, 3);
    let i4 = indent(options, 4);
    let content_type = header(request, "content-type");
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut body_decl = String::new();
    let mut body_arg = "null".to_owned();
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            body_arg = "body".to_owned();
            body_decl = format!(
                "{i2}RequestBody body = RequestBody.create({}, {});\n",
                java_string(text),
                okhttp_media(content_type)
            );
        }
        CodegenBody::File(path) => {
            body_arg = "body".to_owned();
            body_decl = format!(
                "{i2}RequestBody body = RequestBody.create(new File({}), {});\n",
                java_string(path),
                okhttp_media(content_type)
            );
        }
        CodegenBody::Form(parts) => {
            body_arg = "body".to_owned();
            let mut builder = format!(
                "{i2}RequestBody body = new MultipartBody.Builder()\n{i3}.setType(MultipartBody.FORM)\n"
            );
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        let media = okhttp_media(
                            part.content_type.as_deref().or(Some("application/octet-stream")),
                        );
                        builder.push_str(&format!(
                            "{i3}.addFormDataPart({}, {}, RequestBody.create(new File({}), {media}))\n",
                            java_string(&part.name),
                            java_string(file_name(path)),
                            java_string(path)
                        ));
                    }
                    (None, Some(value)) => match &part.content_type {
                        Some(ct) => builder.push_str(&format!(
                            "{i3}.addFormDataPart({}, null, RequestBody.create({}, MediaType.parse({})))\n",
                            java_string(&part.name),
                            java_string(value),
                            java_string(ct)
                        )),
                        None => builder.push_str(&format!(
                            "{i3}.addFormDataPart({}, {})\n",
                            java_string(&part.name),
                            java_string(value)
                        )),
                    },
                    _ => {}
                }
            }
            builder.push_str(&format!("{i3}.build();\n"));
            body_decl = builder;
        }
    }
    let mut header_lines = String::new();
    for h in &request.headers {
        if !form
            && !matches!(request.body, CodegenBody::None)
            && h.name.eq_ignore_ascii_case("content-type")
        {
            continue;
        }
        header_lines.push_str(&format!(
            "{i3}.addHeader({}, {})\n",
            java_string(&h.name),
            java_string(&h.value)
        ));
    }
    let _ = i4;
    let chain = java_chain(3, options);
    format!(
        "import java.io.File;\nimport okhttp3.MediaType;\nimport okhttp3.MultipartBody;\nimport okhttp3.OkHttpClient;\nimport okhttp3.Request;\nimport okhttp3.RequestBody;\nimport okhttp3.Response;\n\npublic class Main {{\n{i1}public static void main(String[] args) throws Exception {{\n{i2}OkHttpClient client = new OkHttpClient();\n{body_decl}{i2}Request request = new Request.Builder()\n{chain}.url({})\n{chain}.method({}, {body_arg})\n{header_lines}{chain}.build();\n{i2}try (Response response = client.newCall(request).execute()) {{\n{i3}System.out.println(response.body().string());\n{i2}}}\n{i1}}}\n}}\n",
        java_string(&request.url),
        java_string(&request.method)
    )
}

#[derive(Debug)]
pub struct JavaOkHttp;
impl CodeGen for JavaOkHttp {
    fn id(&self) -> &'static str {
        "java-okhttp"
    }
    fn label(&self) -> &'static str {
        "Java OkHttp"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_java_okhttp, request, options)
    }
}

fn java_form_preamble(parts: &[CodegenPart], options: &CodegenOptions) -> String {
    let i2 = indent(options, 2);
    let mut out = format!(
        "{i2}String boundary = \"----ufetchBoundary\";\n{i2}ByteArrayOutputStream body = new ByteArrayOutputStream();\n"
    );
    for part in parts {
        let disposition = if part.file.is_some() {
            format!(
                "form-data; name=\"{}\"; filename=\"{}\"",
                part.name,
                file_name(part.file.as_deref().unwrap_or("fichier"))
            )
        } else {
            format!("form-data; name=\"{}\"", part.name)
        };
        let mut tail = format!("\r\nContent-Disposition: {disposition}\r\n");
        if let Some(content_type) = &part.content_type {
            tail.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        tail.push_str("\r\n");
        let head = format!("\"--\" + boundary + {}", java_string(&tail));
        match (&part.file, &part.value) {
            (Some(path), _) => {
                out.push_str(&format!(
                    "{i2}body.write(({head}).getBytes(StandardCharsets.UTF_8));\n"
                ));
                out.push_str(&format!(
                    "{i2}body.write(Files.readAllBytes(Path.of({})));\n",
                    java_string(path)
                ));
                out.push_str(&format!(
                    "{i2}body.write(\"\\r\\n\".getBytes(StandardCharsets.UTF_8));\n"
                ));
            }
            (None, Some(value)) => {
                out.push_str(&format!(
                    "{i2}body.write(({head} + {} + \"\\r\\n\").getBytes(StandardCharsets.UTF_8));\n",
                    java_string(value)
                ));
            }
            _ => {}
        }
    }
    out.push_str(&format!(
        "{i2}body.write((\"--\" + boundary + \"--\\r\\n\").getBytes(StandardCharsets.UTF_8));\n"
    ));
    out
}

pub(super) fn render_java_httpclient(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let i3 = indent(options, 3);
    let form = matches!(request.body, CodegenBody::Form(_));
    let content_type = header(request, "content-type");
    let mut preamble = String::new();
    let publisher = match &request.body {
        CodegenBody::None => "HttpRequest.BodyPublishers.noBody()".to_owned(),
        CodegenBody::Text(text) => {
            format!("HttpRequest.BodyPublishers.ofString({})", java_string(text))
        }
        CodegenBody::File(path) => format!(
            "HttpRequest.BodyPublishers.ofFile(Path.of({}))",
            java_string(path)
        ),
        CodegenBody::Form(parts) => {
            preamble = java_form_preamble(parts, options);
            "HttpRequest.BodyPublishers.ofByteArray(body.toByteArray())".to_owned()
        }
    };
    let mut header_lines = String::new();
    for h in &request.headers {
        if h.name.eq_ignore_ascii_case("content-type") && !matches!(request.body, CodegenBody::None)
        {
            continue;
        }
        header_lines.push_str(&format!(
            "{i3}.header({}, {})\n",
            java_string(&h.name),
            java_string(&h.value)
        ));
    }
    if form {
        header_lines.push_str(&format!(
            "{i3}.header(\"Content-Type\", \"multipart/form-data; boundary=\" + boundary)\n"
        ));
    } else if let Some(content_type) = content_type
        && !matches!(request.body, CodegenBody::None)
    {
        header_lines.push_str(&format!(
            "{i3}.header(\"Content-Type\", {})\n",
            java_string(content_type)
        ));
    }
    format!(
        "import java.io.ByteArrayOutputStream;\nimport java.net.URI;\nimport java.net.http.HttpClient;\nimport java.net.http.HttpRequest;\nimport java.net.http.HttpResponse;\nimport java.nio.charset.StandardCharsets;\nimport java.nio.file.Files;\nimport java.nio.file.Path;\n\npublic class Main {{\n{i1}public static void main(String[] args) throws Exception {{\n{i2}HttpClient client = HttpClient.newHttpClient();\n{preamble}{i2}HttpRequest request = HttpRequest.newBuilder()\n{i3}.uri(URI.create({}))\n{i3}.method({}, {publisher})\n{header_lines}{i3}.build();\n{i2}HttpResponse<String> response = client.send(request, HttpResponse.BodyHandlers.ofString());\n{i2}System.out.println(response.body());\n{i1}}}\n}}\n",
        java_string(&request.url),
        java_string(&request.method)
    )
}

#[derive(Debug)]
pub struct JavaHttpClient;
impl CodeGen for JavaHttpClient {
    fn id(&self) -> &'static str {
        "java-httpclient"
    }
    fn label(&self) -> &'static str {
        "Java HttpClient"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_java_httpclient, request, options)
    }
}

pub(super) fn cs_string(value: &str) -> String {
    java_string(value)
}

pub(super) fn render_csharp_httpclient(
    request: &CodegenRequest,
    options: &CodegenOptions,
) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let i3 = indent(options, 3);
    let content_type = header(request, "content-type").map(str::to_owned);
    let mut lines = String::new();
    for h in &request.headers {
        if h.name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        lines.push_str(&format!(
            "{i2}request.Headers.TryAddWithoutValidation({}, {});\n",
            cs_string(&h.name),
            cs_string(&h.value)
        ));
    }
    match &request.body {
        CodegenBody::None => {
            if let Some(content_type) = &content_type {
                lines.push_str(&format!(
                    "{i2}request.Content = new ByteArrayContent(Array.Empty<byte>());\n{i2}request.Content.Headers.TryAddWithoutValidation(\"Content-Type\", {});\n",
                    cs_string(content_type)
                ));
            }
        }
        CodegenBody::Text(text) => {
            lines.push_str(&format!(
                "{i2}request.Content = new ByteArrayContent(Encoding.UTF8.GetBytes({}));\n",
                cs_string(text)
            ));
            if let Some(content_type) = &content_type {
                lines.push_str(&format!(
                    "{i2}request.Content.Headers.TryAddWithoutValidation(\"Content-Type\", {});\n",
                    cs_string(content_type)
                ));
            }
        }
        CodegenBody::File(path) => {
            lines.push_str(&format!(
                "{i2}request.Content = new ByteArrayContent(File.ReadAllBytes({}));\n",
                cs_string(path)
            ));
            if let Some(content_type) = &content_type {
                lines.push_str(&format!(
                    "{i2}request.Content.Headers.TryAddWithoutValidation(\"Content-Type\", {});\n",
                    cs_string(content_type)
                ));
            }
        }
        CodegenBody::Form(parts) => {
            lines.push_str(&format!(
                "{i2}var multipart = new MultipartFormDataContent();\n"
            ));
            for (index, part) in parts.iter().enumerate() {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        lines.push_str(&format!(
                            "{i2}var filePart{index} = new ByteArrayContent(File.ReadAllBytes({}));\n",
                            cs_string(path)
                        ));
                        if let Some(ct) = &part.content_type {
                            lines.push_str(&format!(
                                "{i2}filePart{index}.Headers.ContentType = new MediaTypeHeaderValue({});\n",
                                cs_string(ct)
                            ));
                        }
                        lines.push_str(&format!(
                            "{i2}multipart.Add(filePart{index}, {}, {});\n",
                            cs_string(&part.name),
                            cs_string(file_name(path))
                        ));
                    }
                    (None, Some(value)) => {
                        lines.push_str(&format!(
                            "{i2}var part{index} = new StringContent({});\n",
                            cs_string(value)
                        ));
                        if let Some(ct) = &part.content_type {
                            lines.push_str(&format!(
                                "{i2}part{index}.Headers.ContentType = new MediaTypeHeaderValue({});\n",
                                cs_string(ct)
                            ));
                        }
                        lines.push_str(&format!(
                            "{i2}multipart.Add(part{index}, {});\n",
                            cs_string(&part.name)
                        ));
                    }
                    _ => {}
                }
            }
            lines.push_str(&format!("{i2}request.Content = multipart;\n"));
            let _ = i3;
        }
    }
    format!(
        "using System;\nusing System.IO;\nusing System.Net.Http;\nusing System.Net.Http.Headers;\nusing System.Text;\nusing System.Threading.Tasks;\n\nclass Program\n{{\n{i1}static async Task Main()\n{i1}{{\n{i2}using var client = new HttpClient();\n{i2}using var request = new HttpRequestMessage(new HttpMethod({}), {});\n{lines}{i2}using var response = await client.SendAsync(request);\n{i2}Console.WriteLine(await response.Content.ReadAsStringAsync());\n{i1}}}\n}}\n",
        cs_string(&request.method),
        cs_string(&request.url)
    )
}

#[derive(Debug)]
pub struct CsharpHttpClient;
impl CodeGen for CsharpHttpClient {
    fn id(&self) -> &'static str {
        "csharp-httpclient"
    }
    fn label(&self) -> &'static str {
        "C# HttpClient"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_csharp_httpclient, request, options)
    }
}

/// RestSharp exige une URL de base et une ressource séparées.
fn split_url(url: &str) -> (String, String) {
    let Some(scheme_end) = url.find("://") else {
        return (String::new(), url.to_owned());
    };
    let rest = &url[scheme_end + 3..];
    match rest.find(['/', '?', '#']) {
        Some(at) => {
            let base = &url[..scheme_end + 3 + at];
            let tail = &rest[at..];
            let resource = if tail.starts_with('/') {
                tail.to_owned()
            } else {
                format!("/{tail}")
            };
            (base.to_owned(), resource)
        }
        None => (url.to_owned(), "/".to_owned()),
    }
}

fn restsharp_method(method: &str) -> &'static str {
    match method.to_ascii_uppercase().as_str() {
        "GET" => "Method.Get",
        "POST" => "Method.Post",
        "PUT" => "Method.Put",
        "PATCH" => "Method.Patch",
        "DELETE" => "Method.Delete",
        "HEAD" => "Method.Head",
        "OPTIONS" => "Method.Options",
        _ => "Method.Post",
    }
}

fn render_csharp_restsharp(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let (base, resource) = split_url(&request.url);
    let content_type = header(request, "content-type").map(str::to_owned);
    let mut lines = String::new();
    for h in &request.headers {
        if h.name.eq_ignore_ascii_case("content-type") && !matches!(request.body, CodegenBody::None)
        {
            continue;
        }
        lines.push_str(&format!(
            "{i2}request.AddHeader({}, {});\n",
            cs_string(&h.name),
            cs_string(&h.value)
        ));
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            lines.push_str(&format!(
                "{i2}request.AddStringBody({}, {});\n",
                cs_string(text),
                cs_string(content_type.as_deref().unwrap_or("text/plain"))
            ));
        }
        CodegenBody::File(path) => {
            lines.push_str(&format!(
                "{i2}request.AddParameter({}, File.ReadAllBytes({}), ParameterType.RequestBody);\n",
                cs_string(
                    content_type
                        .as_deref()
                        .unwrap_or("application/octet-stream")
                ),
                cs_string(path)
            ));
        }
        CodegenBody::Form(parts) => {
            lines.push_str(&format!("{i2}request.AlwaysMultipartFormData = true;\n"));
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => lines.push_str(&format!(
                        "{i2}request.AddFile({}, {}, {});\n",
                        cs_string(&part.name),
                        cs_string(path),
                        cs_string(
                            part.content_type
                                .as_deref()
                                .unwrap_or("application/octet-stream")
                        )
                    )),
                    (None, Some(value)) => lines.push_str(&format!(
                        "{i2}request.AddParameter({}, {});\n",
                        cs_string(&part.name),
                        cs_string(value)
                    )),
                    _ => {}
                }
            }
        }
    }
    format!(
        "using System;\nusing System.IO;\nusing System.Threading.Tasks;\nusing RestSharp;\n\nclass Program\n{{\n{i1}static async Task Main()\n{i1}{{\n{i2}var options = new RestClientOptions({});\n{i2}using var client = new RestClient(options);\n{i2}var request = new RestRequest({}, {});\n{lines}{i2}var response = await client.ExecuteAsync(request);\n{i2}Console.WriteLine(response.Content);\n{i1}}}\n}}\n",
        cs_string(&base),
        cs_string(&resource),
        restsharp_method(&request.method)
    )
}

#[derive(Debug)]
pub struct CsharpRestSharp;
impl CodeGen for CsharpRestSharp {
    fn id(&self) -> &'static str {
        "csharp-restsharp"
    }
    fn label(&self) -> &'static str {
        "C# RestSharp"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_csharp_restsharp, request, options)
    }
}

fn render_kotlin_okhttp(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let i2 = indent(options, 2);
    let content_type = header(request, "content-type");
    let form = matches!(request.body, CodegenBody::Form(_));
    let mut body_decl = String::new();
    let mut body_arg = "null".to_owned();
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            body_arg = "body".to_owned();
            body_decl = format!(
                "{i1}val body = {}.toRequestBody({})\n",
                kotlin_string(text),
                match content_type {
                    Some(ct) => kotlin_media(Some(ct)),
                    None => "null".to_owned(),
                }
            );
        }
        CodegenBody::File(path) => {
            body_arg = "body".to_owned();
            body_decl = format!(
                "{i1}val body = File({}).asRequestBody({})\n",
                kotlin_string(path),
                kotlin_media(content_type)
            );
        }
        CodegenBody::Form(parts) => {
            body_arg = "body".to_owned();
            let mut builder = format!(
                "{i1}val body = MultipartBody.Builder()\n{i2}.setType(MultipartBody.FORM)\n"
            );
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => builder.push_str(&format!(
                        "{i2}.addFormDataPart({}, {}, File({}).asRequestBody({}))\n",
                        kotlin_string(&part.name),
                        kotlin_string(file_name(path)),
                        kotlin_string(path),
                        kotlin_media(part.content_type.as_deref())
                    )),
                    (None, Some(value)) => builder.push_str(&format!(
                        "{i2}.addFormDataPart({}, {})\n",
                        kotlin_string(&part.name),
                        kotlin_string(value)
                    )),
                    _ => {}
                }
            }
            builder.push_str(&format!("{i2}.build()\n"));
            body_decl = builder;
        }
    }
    let mut header_lines = String::new();
    for h in &request.headers {
        if !form
            && !matches!(request.body, CodegenBody::None)
            && h.name.eq_ignore_ascii_case("content-type")
        {
            continue;
        }
        header_lines.push_str(&format!(
            "{i2}.header({}, {})\n",
            kotlin_string(&h.name),
            kotlin_string(&h.value)
        ));
    }
    format!(
        "import java.io.File\nimport okhttp3.MediaType.Companion.toMediaType\nimport okhttp3.MultipartBody\nimport okhttp3.OkHttpClient\nimport okhttp3.Request\nimport okhttp3.RequestBody.Companion.asRequestBody\nimport okhttp3.RequestBody.Companion.toRequestBody\n\nfun main() {{\n{i1}val client = OkHttpClient()\n{body_decl}{i1}val request = Request.Builder()\n{i2}.url({})\n{i2}.method({}, {body_arg})\n{header_lines}{i2}.build()\n{i1}client.newCall(request).execute().use {{ response ->\n{i2}println(response.body?.string())\n{i1}}}\n}}\n",
        kotlin_string(&request.url),
        kotlin_string(&request.method)
    )
}

#[derive(Debug)]
pub struct KotlinOkHttp;
impl CodeGen for KotlinOkHttp {
    fn id(&self) -> &'static str {
        "kotlin-okhttp"
    }
    fn label(&self) -> &'static str {
        "Kotlin OkHttp"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_kotlin_okhttp, request, options)
    }
}
