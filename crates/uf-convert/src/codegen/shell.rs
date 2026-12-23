//! Générateurs shell : curl, wget, HTTPie et PowerShell.

use super::{
    CodeGen, CodegenBody, CodegenOptions, CodegenPart, CodegenRequest, file_name, finish, header,
    indent, indent_unit,
};

/// Guillemets simples POSIX : rien n'est interprété entre '…'.
pub(super) fn quote(value: &str) -> String {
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

pub(super) fn render_curl(request: &CodegenRequest, _options: &CodegenOptions) -> String {
    let mut out = String::from("curl");
    for arg in curl_args(request) {
        out.push(' ');
        out.push_str(&quote(&arg));
    }
    out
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
        finish(render_curl, request, options)
    }
}

const WGET_BOUNDARY: &str = "----ufetchBoundary";

/// wget ne construit pas multipart/form-data : on écrit le corps dans un
/// fichier temporaire avec printf/cat puis on le passe à --body-file.
fn wget_form_body(parts: &[CodegenPart]) -> String {
    let mut out = String::from("body_file=$(mktemp)\n");
    for part in parts {
        let dash = format!("--{WGET_BOUNDARY}");
        match (&part.file, &part.value) {
            (Some(path), _) => {
                let mut rows = vec![quote(&dash)];
                rows.push(quote(&format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"",
                    part.name,
                    file_name(path)
                )));
                if let Some(content_type) = &part.content_type {
                    rows.push(quote(&format!("Content-Type: {content_type}")));
                }
                rows.push("''".to_owned());
                out.push_str(&format!(
                    "printf '%s\\r\\n' {} >> \"$body_file\"\n",
                    rows.join(" ")
                ));
                out.push_str(&format!("cat {} >> \"$body_file\"\n", quote(path)));
                out.push_str("printf '\\r\\n' >> \"$body_file\"\n");
            }
            (None, Some(value)) => {
                let mut rows = vec![quote(&dash)];
                rows.push(quote(&format!(
                    "Content-Disposition: form-data; name=\"{}\"",
                    part.name
                )));
                if let Some(content_type) = &part.content_type {
                    rows.push(quote(&format!("Content-Type: {content_type}")));
                }
                rows.push("''".to_owned());
                rows.push(quote(value));
                out.push_str(&format!(
                    "printf '%s\\r\\n' {} >> \"$body_file\"\n",
                    rows.join(" ")
                ));
            }
            _ => {}
        }
    }
    out.push_str(&format!(
        "printf '%s\\r\\n' {} >> \"$body_file\"\n",
        quote(&format!("--{WGET_BOUNDARY}--"))
    ));
    out
}

fn render_wget(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let cont = format!(" \\\n{}", indent_unit(options));
    let mut args = vec![format!("--method={}", quote(&request.method))];
    for header in &request.headers {
        if matches!(request.body, CodegenBody::Form(_))
            && header.name.eq_ignore_ascii_case("content-type")
        {
            continue;
        }
        args.push(format!(
            "--header={}",
            quote(&format!("{}: {}", header.name, header.value))
        ));
    }
    let mut prefix = String::new();
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => args.push(format!("--body-data={}", quote(text))),
        CodegenBody::File(path) => args.push(format!("--body-file={}", quote(path))),
        CodegenBody::Form(parts) => {
            prefix = wget_form_body(parts);
            args.push(format!(
                "--header={}",
                quote(&format!(
                    "Content-Type: multipart/form-data; boundary={WGET_BOUNDARY}"
                ))
            ));
            args.push("--body-file=\"$body_file\"".to_owned());
        }
    }
    args.push(quote(&request.url));
    let mut out = prefix;
    out.push_str("wget ");
    out.push_str(&args.join(&cont));
    if matches!(request.body, CodegenBody::Form(_)) {
        out.push('\n');
        out.push_str("rm -f \"$body_file\"\n");
    }
    out
}

#[derive(Debug)]
pub struct Wget;
impl CodeGen for Wget {
    fn id(&self) -> &'static str {
        "wget"
    }
    fn label(&self) -> &'static str {
        "wget"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_wget, request, options)
    }
}

fn render_httpie(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let cont = format!(" \\\n{}", indent_unit(options));
    let mut args: Vec<String> = Vec::new();
    let form = matches!(request.body, CodegenBody::Form(_));
    if form {
        args.push("--form".to_owned());
    }
    args.push(request.method.clone());
    args.push(quote(&request.url));
    for header in &request.headers {
        if form && header.name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        args.push(quote(&format!("{}: {}", header.name, header.value)));
    }
    let redirect = match &request.body {
        CodegenBody::None => String::new(),
        CodegenBody::Text(text) => {
            args.push(format!("--raw={}", quote(text)));
            String::new()
        }
        CodegenBody::File(path) => format!(" < {}", quote(path)),
        CodegenBody::Form(parts) => {
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        let mut item = format!("{}@{}", part.name, path);
                        if let Some(content_type) = &part.content_type {
                            item.push_str(&format!(";type={content_type}"));
                        }
                        args.push(quote(&item));
                    }
                    (None, Some(value)) => {
                        args.push(quote(&format!("{}={value}", part.name)));
                    }
                    _ => {}
                }
            }
            String::new()
        }
    };
    format!("http {}{}", args.join(&cont), redirect)
}

#[derive(Debug)]
pub struct Httpie;
impl CodeGen for Httpie {
    fn id(&self) -> &'static str {
        "httpie"
    }
    fn label(&self) -> &'static str {
        "HTTPie"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_httpie, request, options)
    }
}

/// PowerShell traite les apostrophes typographiques comme des délimiteurs de
/// chaîne : pour ces valeurs on passe par Base64 plutôt qu'un guillemet.
fn is_smart_quote(c: char) -> bool {
    matches!(
        c,
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201c}' | '\u{201d}' | '\u{201e}'
    )
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = ((chunk[0] as u32) << 16)
            | ((*chunk.get(1).unwrap_or(&0) as u32) << 8)
            | (*chunk.get(2).unwrap_or(&0) as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn ps_expr(value: &str) -> String {
    if value.chars().any(is_smart_quote) {
        format!(
            "([System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{}')))",
            base64(value.as_bytes())
        )
    } else {
        format!("'{}'", value.replace('\'', "''"))
    }
}

fn render_powershell(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let mut out = String::new();
    let mut call = format!(
        "Invoke-RestMethod -Method {} -Uri {}",
        ps_expr(&request.method),
        ps_expr(&request.url)
    );
    let form = matches!(request.body, CodegenBody::Form(_));
    let content_type = header(request, "content-type").map(str::to_owned);
    let headers: Vec<_> = request
        .headers
        .iter()
        .filter(|h| !h.name.eq_ignore_ascii_case("content-type"))
        .collect();
    if !headers.is_empty() {
        out.push_str("$headers = @{\n");
        for header in headers {
            out.push_str(&format!(
                "{i1}{} = {}\n",
                ps_expr(&header.name),
                ps_expr(&header.value)
            ));
        }
        out.push_str("}\n");
        call.push_str(" -Headers $headers");
    }
    if !form && let Some(content_type) = &content_type {
        call.push_str(&format!(" -ContentType {}", ps_expr(content_type)));
    }
    match &request.body {
        CodegenBody::None => {}
        CodegenBody::Text(text) => {
            // Windows PowerShell encode un corps texte en Latin-1 pour
            // application/json : passer des octets UTF-8 explicitement.
            out.push_str(&format!(
                "$body = [System.Text.Encoding]::UTF8.GetBytes({})\n",
                ps_expr(text)
            ));
            call.push_str(" -Body $body");
        }
        CodegenBody::File(path) => {
            call.push_str(&format!(" -InFile {}", ps_expr(path)));
        }
        CodegenBody::Form(parts) => {
            out.push_str("$form = @{\n");
            for part in parts {
                match (&part.file, &part.value) {
                    (Some(path), _) => {
                        out.push_str(&format!(
                            "{i1}{} = Get-Item -LiteralPath {}\n",
                            ps_expr(&part.name),
                            ps_expr(path)
                        ));
                    }
                    (None, Some(value)) => {
                        out.push_str(&format!(
                            "{i1}{} = {}\n",
                            ps_expr(&part.name),
                            ps_expr(value)
                        ));
                    }
                    _ => {}
                }
            }
            out.push_str("}\n");
            call.push_str(" -Form $form");
        }
    }
    out.push_str(&call);
    out
}

#[derive(Debug)]
pub struct Powershell;
impl CodeGen for Powershell {
    fn id(&self) -> &'static str {
        "powershell"
    }
    fn label(&self) -> &'static str {
        "PowerShell Invoke-RestMethod"
    }
    fn generate(&self, request: &CodegenRequest, options: &CodegenOptions) -> String {
        finish(render_powershell, request, options)
    }
}
