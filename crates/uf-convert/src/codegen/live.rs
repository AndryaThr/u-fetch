//! Code des sessions temps réel (plan 41) : connexion, envoi des messages
//! enregistrés, affichage de ce qui arrive.

use serde_json::Value;
use uf_model::CoreError;

use super::jvm::{cs_string, java_string};
use super::native::go_string;
use super::python::py_string;
use super::shell::quote;
use super::web::js;
use super::{
    CodegenBody, CodegenHeader, CodegenOptions, CodegenRequest, apply_secrets, indent,
    mask_request, mask_text,
};

/// Émission Socket.IO.
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenEmit {
    pub event: String,
    pub args: Vec<Value>,
    pub ack: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LiveKind {
    Ws {
        subprotocols: Vec<String>,
        /// Messages texte, dans l'ordre d'envoi.
        messages: Vec<String>,
    },
    Sse,
    Sio {
        path: String,
        namespace: String,
        /// Paquets en MessagePack.
        msgpack: bool,
        auth: Option<Value>,
        emits: Vec<CodegenEmit>,
    },
    Grpc {
        service: String,
        method: String,
        /// Fichier de la collection ; absent : server reflection.
        proto: Option<String>,
        messages: Vec<String>,
        deadline_ms: Option<u64>,
        verify: bool,
    },
}

/// Session prête à être traduite (auth et variables déjà résolues).
#[derive(Debug, Clone, PartialEq)]
pub struct CodegenLive {
    pub request: CodegenRequest,
    pub kind: LiveKind,
}

const WS: &[&str] = &[
    "ws-js",
    "ws-python",
    "ws-go",
    "ws-java",
    "ws-csharp",
    "ws-websocat",
    "ws-wscat",
];
const SSE: &[&str] = &[
    "sse-curl",
    "sse-js",
    "sse-python",
    "sse-go",
    "sse-java",
    "sse-csharp",
];
const SIO: &[&str] = &["sio-js", "sio-python"];
const GRPC: &[&str] = &["grpc-grpcurl"];

/// Générateurs d'une requête d'après son extension (`ws`, `sse`, `sio`, `grpc`).
pub fn ids(kind: &str) -> &'static [&'static str] {
    match kind {
        "ws" => WS,
        "sse" => SSE,
        "sio" => SIO,
        "grpc" => GRPC,
        _ => &[],
    }
}

pub fn generate(
    id: &str,
    live: &CodegenLive,
    options: &CodegenOptions,
) -> Result<String, CoreError> {
    let request = mask_request(&live.request, options);
    let mut kind = live.kind.clone();
    let mask_value = |value: &mut Value| {
        crate::common::map_strings(value, &[], &|text| {
            let mut text = text.to_owned();
            mask_text(&mut text, options);
            text
        });
    };
    match &mut kind {
        LiveKind::Ws { messages, .. } => messages.iter_mut().for_each(|m| mask_text(m, options)),
        LiveKind::Sse => {}
        LiveKind::Grpc { messages, .. } => {
            messages.iter_mut().for_each(|m| mask_text(m, options));
        }
        LiveKind::Sio { auth, emits, .. } => {
            auth.iter_mut().for_each(mask_value);
            emits
                .iter_mut()
                .flat_map(|e| &mut e.args)
                .for_each(mask_value);
        }
    }
    let out = match &kind {
        LiveKind::Ws {
            subprotocols,
            messages,
        } => {
            let ws = Ws {
                request: &request,
                subprotocols,
                messages,
                options,
            };
            match id {
                "ws-js" => ws.js(),
                "ws-python" => ws.python(),
                "ws-go" => ws.go(),
                "ws-java" => ws.java(),
                "ws-csharp" => ws.csharp(),
                "ws-websocat" => ws.websocat(),
                "ws-wscat" => ws.wscat(),
                _ => return Err(unknown(id)),
            }
        }
        LiveKind::Sse => match id {
            "sse-curl" => {
                let curl = super::shell::render_curl(&request, options);
                curl.replacen("curl ", "curl -N ", 1)
            }
            "sse-js" => sse_js(&request, options),
            "sse-python" => sse_python(&request, options),
            "sse-go" => sse_go(&request),
            "sse-java" => sse_java(&request, options),
            "sse-csharp" => sse_csharp(&request, options),
            _ => return Err(unknown(id)),
        },
        LiveKind::Grpc { .. } if id == "grpc-grpcurl" => grpcurl(&request, &kind),
        LiveKind::Grpc { .. } => return Err(unknown(id)),
        LiveKind::Sio {
            path,
            namespace,
            msgpack,
            auth,
            emits,
        } => match id {
            "sio-js" => sio_js(
                &request,
                path,
                namespace,
                *msgpack,
                auth.as_ref(),
                emits,
                options,
            ),
            "sio-python" => sio_python(
                &request,
                path,
                namespace,
                *msgpack,
                auth.as_ref(),
                emits,
                options,
            ),
            _ => return Err(unknown(id)),
        },
    };
    Ok(apply_secrets(out, options))
}

/// À lancer depuis le dossier de la collection, où se trouve le `.proto`.
fn grpcurl(request: &CodegenRequest, kind: &LiveKind) -> String {
    let LiveKind::Grpc {
        service,
        method,
        proto,
        messages,
        deadline_ms,
        verify,
    } = kind
    else {
        unreachable!("appelée pour gRPC")
    };
    let (scheme, rest) = request.url.split_once("://").unwrap_or(("", &request.url));
    let tls = scheme == "https";
    let host = rest.split('/').next().unwrap_or_default();
    let mut lines = vec!["grpcurl".to_owned()];
    if !tls {
        lines.push("-plaintext".into());
    } else if !verify {
        lines.push("-insecure".into());
    }
    if let Some(ms) = deadline_ms {
        lines.push(format!("-max-time {}", *ms as f64 / 1000.0));
    }
    match proto {
        Some(proto) if proto.ends_with(".proto") => {
            // Un import se cherche depuis chaque dossier parent, comme ici.
            let mut end = proto.rfind('/');
            while let Some(at) = end {
                lines.push(format!("-import-path {}", quote(&proto[..at])));
                end = proto[..at].rfind('/');
            }
            lines.push("-import-path .".into());
            let name = proto.rsplit('/').next().unwrap_or(proto);
            lines.push(format!("-proto {}", quote(name)));
        }
        Some(set) => lines.push(format!("-protoset {}", quote(set))),
        None => {}
    }
    for header in &request.headers {
        // Posés par grpcurl lui-même.
        if ![
            "host",
            "content-type",
            "accept",
            "accept-encoding",
            "user-agent",
        ]
        .contains(&&*header.name.to_ascii_lowercase())
        {
            lines.push(format!(
                "-H {}",
                quote(&format!("{}: {}", header.name, header.value))
            ));
        }
    }
    if !messages.is_empty() {
        lines.push(format!("-d {}", quote(&messages.join("\n"))));
    }
    lines.push(format!(
        "{} {}",
        quote_host(host, tls),
        quote(&format!("{service}/{method}"))
    ));
    lines.join(" \\\n  ") + "\n"
}

/// grpcurl veut un port.
fn quote_host(host: &str, tls: bool) -> String {
    let ported = host
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.is_empty() && !port.contains(']'));
    if ported {
        quote(host)
    } else {
        quote(&format!("{host}:{}", if tls { 443 } else { 80 }))
    }
}

fn unknown(id: &str) -> CoreError {
    CoreError::new("codegen-unknown").arg("generator", id)
}

/// `{nom: valeur, …}` sur une ligne.
fn inline(headers: &[CodegenHeader], quote: fn(&str) -> String) -> String {
    let pairs: Vec<String> = headers
        .iter()
        .map(|h| format!("{}: {}", quote(&h.name), quote(&h.value)))
        .collect();
    format!("{{ {} }}", pairs.join(", "))
}

fn joined(items: &[String], quote: fn(&str) -> String) -> String {
    let items: Vec<String> = items.iter().map(|text| quote(text)).collect();
    items.join(", ")
}

struct Ws<'a> {
    request: &'a CodegenRequest,
    subprotocols: &'a [String],
    messages: &'a [String],
    options: &'a CodegenOptions,
}

impl Ws<'_> {
    /// Une ligne par message.
    fn each(&self, line: impl Fn(&str) -> String) -> String {
        self.messages.iter().map(|m| line(m)).collect()
    }

    fn js(&self) -> String {
        let i1 = indent(self.options, 1);
        let headers = &self.request.headers;
        let protocols = format!("[{}]", joined(self.subprotocols, js));
        let mut args = js(&self.request.url);
        let mut note = "";
        if !headers.is_empty() {
            // Un navigateur refuse les en-têtes ; Node, Deno et Bun les acceptent.
            note = "// Custom headers work in Node.js, Deno and Bun, not in browsers.\n";
            args.push_str(&format!(
                ", {{\n{i1}protocols: {protocols},\n{i1}headers: {},\n}}",
                inline(headers, js)
            ));
        } else if !self.subprotocols.is_empty() {
            args.push_str(&format!(", {protocols}"));
        }
        let send = self.each(|m| format!("{i1}socket.send({});\n", js(m)));
        format!(
            "{note}const socket = new WebSocket({args});\n\n\
             socket.addEventListener(\"open\", () => {{\n{send}}});\n\
             socket.addEventListener(\"message\", ({{ data }}) => console.log(data));\n\
             socket.addEventListener(\"close\", ({{ code, reason }}) => console.log(\"closed\", code, reason));\n\
             socket.addEventListener(\"error\", (event) => console.error(event.message ?? \"error\"));\n"
        )
    }

    fn python(&self) -> String {
        let (i1, i2) = (indent(self.options, 1), indent(self.options, 2));
        let mut args = py_string(&self.request.url);
        if !self.request.headers.is_empty() {
            args.push_str(&format!(
                ", additional_headers={}",
                inline(&self.request.headers, py_string)
            ));
        }
        if !self.subprotocols.is_empty() {
            args.push_str(&format!(
                ", subprotocols=[{}]",
                joined(self.subprotocols, py_string)
            ));
        }
        let send = self.each(|m| format!("{i2}await socket.send({})\n", py_string(m)));
        format!(
            "import asyncio\n\nimport websockets\n\n\n\
             async def main():\n{i1}async with websockets.connect({args}) as socket:\n{send}\
             {i2}async for message in socket:\n{i2}{i1}print(message)\n\n\nasyncio.run(main())\n"
        )
    }

    fn go(&self) -> String {
        let http = if self.request.headers.is_empty() {
            ""
        } else {
            "\t\"net/http\"\n"
        };
        let mut headers = String::new();
        let mut argument = "nil";
        if !self.request.headers.is_empty() {
            argument = "headers";
            headers.push_str("\theaders := http.Header{}\n");
            for h in &self.request.headers {
                headers.push_str(&format!(
                    "\theaders.Add({}, {})\n",
                    go_string(&h.name),
                    go_string(&h.value)
                ));
            }
        }
        let mut dialer = "websocket.DefaultDialer".to_owned();
        let mut setup = String::new();
        if !self.subprotocols.is_empty() {
            setup = format!(
                "\tdialer := websocket.Dialer{{Subprotocols: []string{{{}}}}}\n",
                joined(self.subprotocols, go_string)
            );
            dialer = "dialer".to_owned();
        }
        let send = self.each(|m| {
            format!(
                "\tif err := conn.WriteMessage(websocket.TextMessage, []byte({})); err != nil {{\n\t\tlog.Fatal(err)\n\t}}\n",
                go_string(m)
            )
        });
        format!(
            "package main\n\nimport (\n\t\"fmt\"\n\t\"log\"\n{http}\n\t\"github.com/gorilla/websocket\"\n)\n\n\
             func main() {{\n{headers}{setup}\tconn, _, err := {dialer}.Dial({}, {argument})\n\
             \tif err != nil {{\n\t\tlog.Fatal(err)\n\t}}\n\tdefer conn.Close()\n{send}\
             \tfor {{\n\t\t_, message, err := conn.ReadMessage()\n\t\tif err != nil {{\n\t\t\tlog.Println(err)\n\t\t\treturn\n\t\t}}\n\
             \t\tfmt.Println(string(message))\n\t}}\n}}\n",
            go_string(&self.request.url)
        )
    }

    fn java(&self) -> String {
        let o = self.options;
        let (i1, i2, i3, i4) = (indent(o, 1), indent(o, 2), indent(o, 3), indent(o, 4));
        let mut chain = String::new();
        for h in &self.request.headers {
            chain.push_str(&format!(
                "\n{i3}.header({}, {})",
                java_string(&h.name),
                java_string(&h.value)
            ));
        }
        if !self.subprotocols.is_empty() {
            chain.push_str(&format!(
                "\n{i3}.subprotocols({})",
                joined(self.subprotocols, java_string)
            ));
        }
        let send =
            self.each(|m| format!("{i2}socket.sendText({}, true).join();\n", java_string(m)));
        format!(
            "import java.net.URI;\nimport java.net.http.HttpClient;\nimport java.net.http.WebSocket;\n\
             import java.util.concurrent.CompletionStage;\nimport java.util.concurrent.CountDownLatch;\n\n\
             public class Main {{\n{i1}public static void main(String[] args) throws Exception {{\n\
             {i2}CountDownLatch closed = new CountDownLatch(1);\n\
             {i2}WebSocket.Listener listener = new WebSocket.Listener() {{\n\
             {i3}private final StringBuilder text = new StringBuilder();\n\n\
             {i3}@Override\n{i3}public CompletionStage<?> onText(WebSocket socket, CharSequence data, boolean last) {{\n\
             {i4}text.append(data);\n{i4}if (last) {{\n{i4}{i1}System.out.println(text);\n{i4}{i1}text.setLength(0);\n{i4}}}\n\
             {i4}socket.request(1);\n{i4}return null;\n{i3}}}\n\n\
             {i3}@Override\n{i3}public CompletionStage<?> onClose(WebSocket socket, int code, String reason) {{\n\
             {i4}closed.countDown();\n{i4}return null;\n{i3}}}\n\n\
             {i3}@Override\n{i3}public void onError(WebSocket socket, Throwable error) {{\n\
             {i4}error.printStackTrace();\n{i4}closed.countDown();\n{i3}}}\n{i2}}};\n\
             {i2}WebSocket socket = HttpClient.newHttpClient().newWebSocketBuilder(){chain}\n\
             {i3}.buildAsync(URI.create({}), listener)\n{i3}.join();\n{send}{i2}closed.await();\n{i1}}}\n}}\n",
            java_string(&self.request.url)
        )
    }

    fn csharp(&self) -> String {
        let i1 = indent(self.options, 1);
        let mut setup = String::new();
        for h in &self.request.headers {
            setup.push_str(&format!(
                "socket.Options.SetRequestHeader({}, {});\n",
                cs_string(&h.name),
                cs_string(&h.value)
            ));
        }
        for protocol in self.subprotocols {
            setup.push_str(&format!(
                "socket.Options.AddSubProtocol({});\n",
                cs_string(protocol)
            ));
        }
        let send = self.each(|m| {
            format!(
                "await socket.SendAsync(Encoding.UTF8.GetBytes({}), WebSocketMessageType.Text, true, CancellationToken.None);\n",
                cs_string(m)
            )
        });
        format!(
            "using System;\nusing System.IO;\nusing System.Net.WebSockets;\nusing System.Text;\nusing System.Threading;\n\n\
             using var socket = new ClientWebSocket();\n{setup}\
             await socket.ConnectAsync(new Uri({}), CancellationToken.None);\n{send}\n\
             var buffer = new byte[8192];\nusing var message = new MemoryStream();\n\
             while (socket.State == WebSocketState.Open)\n{{\n\
             {i1}var part = await socket.ReceiveAsync(buffer, CancellationToken.None);\n\
             {i1}if (part.MessageType == WebSocketMessageType.Close) break;\n\
             {i1}message.Write(buffer, 0, part.Count);\n{i1}if (!part.EndOfMessage) continue;\n\
             {i1}Console.WriteLine(Encoding.UTF8.GetString(message.ToArray()));\n{i1}message.SetLength(0);\n}}\n",
            cs_string(&self.request.url)
        )
    }

    fn websocat(&self) -> String {
        let mut out = String::new();
        if !self.messages.is_empty() {
            // Un message par ligne : un JSON sur plusieurs lignes est compacté.
            let lines: Vec<String> = self.messages.iter().map(|m| quote(&one_line(m))).collect();
            out.push_str(&format!("printf '%s\\n' {} | ", lines.join(" ")));
        }
        // `-n` garde la connexion ouverte après la fin de l'entrée.
        out.push_str("websocat -n");
        for h in &self.request.headers {
            out.push_str(&format!(
                " -H {}",
                quote(&format!("{}: {}", h.name, h.value))
            ));
        }
        if !self.subprotocols.is_empty() {
            out.push_str(&format!(
                " --protocol {}",
                quote(&self.subprotocols.join(","))
            ));
        }
        format!("{out} {}\n", quote(&self.request.url))
    }

    fn wscat(&self) -> String {
        let mut out = format!("wscat -c {}", quote(&self.request.url));
        for h in &self.request.headers {
            out.push_str(&format!(
                " -H {}",
                quote(&format!("{}: {}", h.name, h.value))
            ));
        }
        for protocol in self.subprotocols {
            out.push_str(&format!(" -s {}", quote(protocol)));
        }
        for message in self.messages {
            out.push_str(&format!(" -x {}", quote(message)));
        }
        if !self.messages.is_empty() {
            // Attente d'une réponse avant de fermer, en secondes.
            out.push_str(" -w 5");
        }
        format!("{out}\n")
    }
}

fn one_line(text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .map_or_else(|_| text.replace(['\r', '\n'], " "), |v| v.to_string())
}

/// Texte du body ; un fichier ou un formulaire n'a pas de sens pour un flux.
fn body_text(request: &CodegenRequest) -> Option<&str> {
    match &request.body {
        CodegenBody::Text(text) => Some(text),
        _ => None,
    }
}

fn sse_js(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let (i1, i2) = (indent(options, 1), indent(options, 2));
    let body = body_text(request);
    if request.method == "GET" && body.is_none() && request.headers.is_empty() {
        return format!(
            "const source = new EventSource({});\n\n\
             // Named events need their own addEventListener(\"name\", …).\n\
             source.addEventListener(\"message\", (event) => console.log(event.lastEventId, event.data));\n\
             source.addEventListener(\"error\", () => console.error(\"disconnected, retrying\"));\n",
            js(&request.url)
        );
    }
    // `EventSource` n'envoie ni en-têtes ni body.
    let body = body.map_or_else(String::new, |b| format!("\n{i1}body: {},", js(b)));
    format!(
        "const response = await fetch({}, {{\n{i1}method: {},\n{i1}headers: {},{body}\n}});\n\n\
         let buffer = \"\";\nfor await (const chunk of response.body.pipeThrough(new TextDecoderStream())) {{\n\
         {i1}buffer += chunk;\n{i1}const events = buffer.split(/\\r?\\n\\r?\\n/);\n{i1}buffer = events.pop();\n\
         {i1}for (const event of events) {{\n\
         {i2}const data = event.split(/\\r?\\n/).filter((line) => line.startsWith(\"data:\"));\n\
         {i2}console.log(data.map((line) => line.slice(5).trimStart()).join(\"\\n\"));\n{i1}}}\n}}\n",
        js(&request.url),
        js(&request.method),
        inline(&request.headers, js)
    )
}

fn sse_python(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let (i1, i2) = (indent(options, 1), indent(options, 2));
    let mut args = format!(
        "client, {}, {}",
        py_string(&request.method),
        py_string(&request.url)
    );
    if !request.headers.is_empty() {
        args.push_str(&format!(
            ", headers={}",
            inline(&request.headers, py_string)
        ));
    }
    if let Some(body) = body_text(request) {
        args.push_str(&format!(", content={}.encode()", py_string(body)));
    }
    format!(
        "import httpx\nfrom httpx_sse import connect_sse\n\n\
         with httpx.Client(timeout=None) as client:\n{i1}with connect_sse({args}) as source:\n\
         {i2}for event in source.iter_sse():\n{i2}{i1}print(event.id, event.event, event.data)\n"
    )
}

fn sse_go(request: &CodegenRequest) -> String {
    let body = body_text(request).map_or_else(
        || "nil".to_owned(),
        |text| format!("strings.NewReader({})", go_string(text)),
    );
    let headers: String = request
        .headers
        .iter()
        .map(|h| {
            format!(
                "\treq.Header.Set({}, {})\n",
                go_string(&h.name),
                go_string(&h.value)
            )
        })
        .collect();
    format!(
        "package main\n\nimport (\n\t\"bufio\"\n\t\"fmt\"\n\t\"log\"\n\t\"net/http\"\n\t\"strings\"\n)\n\n\
         func main() {{\n\treq, err := http.NewRequest({}, {}, {body})\n\tif err != nil {{\n\t\tlog.Fatal(err)\n\t}}\n{headers}\
         \tres, err := http.DefaultClient.Do(req)\n\tif err != nil {{\n\t\tlog.Fatal(err)\n\t}}\n\tdefer res.Body.Close()\n\n\
         \tlines := bufio.NewScanner(res.Body)\n\tlines.Buffer(nil, 16<<20)\n\tfor lines.Scan() {{\n\
         \t\tif data, ok := strings.CutPrefix(lines.Text(), \"data:\"); ok {{\n\t\t\tfmt.Println(strings.TrimPrefix(data, \" \"))\n\t\t}}\n\t}}\n}}\n",
        go_string(&request.method),
        go_string(&request.url)
    )
}

fn sse_java(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let (i1, i2, i3) = (indent(options, 1), indent(options, 2), indent(options, 3));
    let headers: String = request
        .headers
        .iter()
        .map(|h| {
            format!(
                "\n{i3}.header({}, {})",
                java_string(&h.name),
                java_string(&h.value)
            )
        })
        .collect();
    let body = body_text(request).map_or_else(
        || "HttpRequest.BodyPublishers.noBody()".to_owned(),
        |text| format!("HttpRequest.BodyPublishers.ofString({})", java_string(text)),
    );
    format!(
        "import java.net.URI;\nimport java.net.http.HttpClient;\nimport java.net.http.HttpRequest;\nimport java.net.http.HttpResponse;\n\n\
         public class Main {{\n{i1}public static void main(String[] args) throws Exception {{\n\
         {i2}HttpRequest request = HttpRequest.newBuilder(URI.create({})){headers}\n{i3}.method({}, {body})\n{i3}.build();\n\
         {i2}HttpClient.newHttpClient()\n{i3}.send(request, HttpResponse.BodyHandlers.ofLines())\n{i3}.body()\n\
         {i3}.filter(line -> line.startsWith(\"data:\"))\n{i3}.forEach(line -> System.out.println(line.substring(5).stripLeading()));\n{i1}}}\n}}\n",
        java_string(&request.url),
        java_string(&request.method)
    )
}

fn sse_csharp(request: &CodegenRequest, options: &CodegenOptions) -> String {
    let i1 = indent(options, 1);
    let mut setup = String::new();
    if let Some(body) = body_text(request) {
        setup.push_str(&format!(
            "request.Content = new StringContent({});\n",
            cs_string(body)
        ));
    }
    for h in &request.headers {
        let (name, value) = (cs_string(&h.name), cs_string(&h.value));
        if h.name.eq_ignore_ascii_case("content-type") && body_text(request).is_some() {
            setup.push_str(&format!(
                "request.Content.Headers.ContentType = System.Net.Http.Headers.MediaTypeHeaderValue.Parse({value});\n"
            ));
        } else {
            setup.push_str(&format!(
                "request.Headers.TryAddWithoutValidation({name}, {value});\n"
            ));
        }
    }
    format!(
        "using System;\nusing System.IO;\nusing System.Net.Http;\n\n\
         using var client = new HttpClient {{ Timeout = System.Threading.Timeout.InfiniteTimeSpan }};\n\
         using var request = new HttpRequestMessage(new HttpMethod({}), {});\n{setup}\
         using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead);\n\
         using var reader = new StreamReader(await response.Content.ReadAsStreamAsync());\n\
         while (await reader.ReadLineAsync() is {{ }} line)\n{{\n\
         {i1}if (line.StartsWith(\"data:\")) Console.WriteLine(line[5..].TrimStart());\n}}\n",
        cs_string(&request.method),
        cs_string(&request.url)
    )
}

fn sio_js(
    request: &CodegenRequest,
    path: &str,
    namespace: &str,
    msgpack: bool,
    auth: Option<&Value>,
    emits: &[CodegenEmit],
    options: &CodegenOptions,
) -> String {
    let (i1, i2) = (indent(options, 1), indent(options, 2));
    let (base, query) = split_query(&request.url);
    let mut settings = format!("{i1}path: {},\n", js(path));
    if !query.is_empty() {
        let pairs: Vec<String> = query
            .iter()
            .map(|(k, v)| format!("{}: {}", js(k), js(v)))
            .collect();
        settings.push_str(&format!("{i1}query: {{ {} }},\n", pairs.join(", ")));
    }
    if msgpack {
        settings.push_str(&format!("{i1}parser,\n"));
    }
    if let Some(auth) = auth {
        settings.push_str(&format!("{i1}auth: {auth},\n"));
    }
    if !request.headers.is_empty() {
        settings.push_str(&format!(
            "{i1}extraHeaders: {},\n",
            inline(&request.headers, js)
        ));
    }
    let send: String = emits
        .iter()
        .map(|e| {
            let args: String = e.args.iter().map(|a| format!(", {a}")).collect();
            if e.ack {
                format!(
                    "{i1}socket.emit({}{args}, (...reply) => {{\n{i2}console.log(\"ack\", reply);\n{i1}}});\n",
                    js(&e.event)
                )
            } else {
                format!("{i1}socket.emit({}{args});\n", js(&e.event))
            }
        })
        .collect();
    format!(
        "import {{ io }} from \"socket.io-client\";\n{}\nconst socket = io({}, {{\n{settings}}});\n\n\
         socket.on(\"connect\", () => {{\n{send}}});\n\
         socket.onAny((event, ...args) => console.log(event, ...args));\n\
         socket.on(\"connect_error\", (error) => console.error(error.message));\n",
        if msgpack {
            "import parser from \"socket.io-msgpack-parser\";\n"
        } else {
            ""
        },
        js(&format!(
            "{}{}",
            base.trim_end_matches('/'),
            root(namespace)
        ))
    )
}

fn root(namespace: &str) -> &str {
    if namespace == "/" { "" } else { namespace }
}

fn split_query(url: &str) -> (&str, Vec<(String, String)>) {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let query = query.split('#').next().unwrap_or("");
    let pairs = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (super::percent_decode(k), super::percent_decode(v))
        })
        .collect();
    (base, pairs)
}

/// Valeur JSON en littéral Python.
fn py_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => py_string(s),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(py_value).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(map) => {
            let items: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", py_string(k), py_value(v)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
    }
}

fn sio_python(
    request: &CodegenRequest,
    path: &str,
    namespace: &str,
    msgpack: bool,
    auth: Option<&Value>,
    emits: &[CodegenEmit],
    options: &CodegenOptions,
) -> String {
    let i1 = indent(options, 1);
    let mut args = format!(
        "{}, socketio_path={}, namespaces=[{}]",
        py_string(&request.url),
        py_string(path.trim_start_matches('/')),
        py_string(namespace)
    );
    if !request.headers.is_empty() {
        args.push_str(&format!(
            ", headers={}",
            inline(&request.headers, py_string)
        ));
    }
    if let Some(auth) = auth {
        args.push_str(&format!(", auth={}", py_value(auth)));
    }
    let send: String = emits
        .iter()
        .map(|e| {
            // Un tuple est envoyé comme plusieurs arguments.
            let data: Vec<String> = e.args.iter().map(py_value).collect();
            let data = match data.as_slice() {
                [] => String::new(),
                [one] => format!(", {one}"),
                many => format!(", ({})", many.join(", ")),
            };
            let event = py_string(&e.event);
            let namespace = py_string(namespace);
            if e.ack {
                format!("print(\"ack\", client.call({event}{data}, namespace={namespace}))\n")
            } else {
                format!("client.emit({event}{data}, namespace={namespace})\n")
            }
        })
        .collect();
    format!(
        "import socketio\n\nclient = socketio.Client({})\n\n\n\
         @client.on(\"*\", namespace={})\ndef received(event, *args):\n{i1}print(event, *args)\n\n\n\
         client.connect({args})\n{send}client.wait()\n",
        if msgpack {
            "serializer=\"msgpack\""
        } else {
            ""
        },
        py_string(namespace)
    )
}
