//! Exécution du code généré contre le backend de test (plan 23).
//!
//! Chaque test est conditionnel : quand le langage ou sa bibliothèque n'est
//! pas installé sur le poste, il affiche un avertissement et ne fait rien.
//! Le journal /__admin/log est comparé à la requête demandée.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use uf_convert::codegen::{self, CodegenBody, CodegenHeader, CodegenOptions, CodegenRequest};
use uf_testkit::TestServer;

fn request(server: &TestServer) -> CodegenRequest {
    CodegenRequest {
        method: "POST".into(),
        url: format!("{}/post?x=1&lang=fr", server.url()),
        headers: vec![
            CodegenHeader {
                name: "Content-Type".into(),
                value: "application/json".into(),
            },
            CodegenHeader {
                name: "X-Test".into(),
                value: "bonjour".into(),
            },
        ],
        body: CodegenBody::Text("{\"a\":1,\"b\":\"é\"}".into()),
    }
}

fn graphql_request(server: &TestServer) -> CodegenRequest {
    CodegenRequest {
        method: "POST".into(),
        url: format!("{}/graphql", server.url()),
        headers: vec![CodegenHeader {
            name: "Content-Type".into(),
            value: "application/json".into(),
        }],
        body: CodegenBody::Text("{\"query\":\"query { categories }\"}".into()),
    }
}

fn available(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn skip(language: &str, why: &str) {
    eprintln!("codegen : test d'exécution {language} ignoré ({why})");
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("uf-codegen-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// Dossier gitignoré sous la racine du dépôt : un import Node y résout
    /// node_modules comme depuis le dépôt.
    fn in_repo(name: &str) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/codegen-tests");
        let path = base.join(format!("{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, program: &str, args: &[&str]) -> Output {
    let output = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|error| panic!("lancement de {program} : {error}"));
    assert!(
        output.status.success(),
        "{program} {} a échoué :\nstdout : {}\nstderr : {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn last_entry(server: &TestServer) -> serde_json::Value {
    let response = server.admin("GET", "/log", None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&response.body).unwrap();
    let entries = value["entries"].as_array().expect("tableau entries");
    assert_eq!(entries.len(), 1, "une seule requête attendue : {entries:?}");
    entries[0].clone()
}

fn verify_post(server: &TestServer, label: &str) {
    let entry = last_entry(server);
    assert_eq!(entry["method"], "POST", "{label}");
    assert_eq!(entry["path"], "/post", "{label}");
    assert_eq!(entry["query"]["x"], "1", "{label}");
    assert_eq!(entry["query"]["lang"], "fr", "{label}");
    // RestSharp ajoute « ; charset=utf-8 » : comparer le type média.
    let content_type = entry["headers"]["content-type"]
        .as_str()
        .unwrap_or_default();
    assert_eq!(
        content_type.split(';').next().unwrap_or_default().trim(),
        "application/json",
        "{label} : content-type {content_type}"
    );
    assert_eq!(entry["headers"]["x-test"], "bonjour", "{label}");
    assert_eq!(entry["body"], "{\"a\":1,\"b\":\"é\"}", "{label}");
}

fn verify_graphql(server: &TestServer, label: &str) {
    let entry = last_entry(server);
    assert_eq!(entry["method"], "POST", "{label}");
    assert_eq!(entry["path"], "/graphql", "{label}");
    assert_eq!(
        entry["headers"]["content-type"], "application/json",
        "{label}"
    );
    assert!(
        entry["body"]
            .as_str()
            .unwrap_or_default()
            .contains("categories"),
        "{label} : body GraphQL {}",
        entry["body"]
    );
}

fn generate(id: &str, request: &CodegenRequest) -> String {
    codegen::generate(id, request, &CodegenOptions::default()).unwrap()
}

fn python() -> Option<&'static str> {
    ["python", "python3", "py"]
        .into_iter()
        .find(|candidate| available(candidate, &["--version"]))
}

fn python_has(python: &str, modules: &str) -> bool {
    available(python, &["-c", &format!("import {modules}")])
}

fn powershell() -> Option<&'static str> {
    ["powershell", "pwsh"]
        .into_iter()
        .find(|candidate| available(candidate, &["-NoProfile", "-Command", "exit 0"]))
}

#[test]
fn exec_curl() {
    let program = if cfg!(windows) { "curl.exe" } else { "curl" };
    if !available(program, &["--version"]) {
        skip("curl", "curl introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let request = request(&server);
    let output = Command::new(program)
        .args(codegen::curl_args(&request))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    verify_post(&server, "curl");
}

#[test]
fn exec_wget() {
    if !available("wget", &["--version"]) {
        skip("wget", "wget introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("wget");
    let source = generate("wget", &request(&server));
    dir.write("run.sh", &source);
    run(dir.path(), "sh", &["run.sh"]);
    verify_post(&server, "wget");
}

#[test]
fn exec_httpie() {
    if !available("http", &["--version"]) {
        skip("httpie", "commande http (HTTPie) introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("httpie");
    let source = generate("httpie", &request(&server));
    dir.write("run.sh", &source);
    run(dir.path(), "sh", &["run.sh"]);
    verify_post(&server, "HTTPie");
}

#[test]
fn exec_powershell() {
    let Some(program) = powershell() else {
        skip("powershell", "powershell/pwsh introuvable");
        return;
    };
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("powershell");
    let source = generate("powershell", &request(&server));
    let path = dir.path().join("run.ps1");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(source.as_bytes());
    std::fs::write(&path, bytes).unwrap();
    run(
        dir.path(),
        program,
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            path.to_str().unwrap(),
        ],
    );
    verify_post(&server, "PowerShell");
}

#[test]
fn exec_python_requests() {
    let Some(python) = python() else {
        skip("python-requests", "python introuvable");
        return;
    };
    if !python_has(python, "requests") {
        skip("python-requests", "module requests absent");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("python-requests");
    let source = generate("python-requests", &request(&server));
    dir.write("main.py", &source);
    run(dir.path(), python, &["main.py"]);
    verify_post(&server, "python-requests");
}

#[test]
fn exec_python_httpx() {
    let Some(python) = python() else {
        skip("python-httpx", "python introuvable");
        return;
    };
    if !python_has(python, "httpx") {
        skip("python-httpx", "module httpx absent");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("python-httpx");
    let source = generate("python-httpx", &request(&server));
    dir.write("main.py", &source);
    run(dir.path(), python, &["main.py"]);
    verify_post(&server, "python-httpx");
}

#[test]
fn exec_graphql_gql() {
    let Some(python) = python() else {
        skip("graphql-gql", "python introuvable");
        return;
    };
    if !python_has(python, "gql, httpx") {
        skip("graphql-gql", "modules gql/httpx absents");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("graphql-gql");
    let source = generate("graphql-gql", &graphql_request(&server));
    dir.write("main.py", &source);
    run(dir.path(), python, &["main.py"]);
    verify_graphql(&server, "graphql-gql");
}

#[test]
fn exec_fetch() {
    if !available("node", &["--version"]) {
        skip("fetch", "node introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("fetch");
    let source = generate("fetch", &request(&server));
    dir.write("main.mjs", &source);
    run(dir.path(), "node", &["main.mjs"]);
    verify_post(&server, "fetch");
}

#[test]
fn exec_node_http() {
    if !available("node", &["--version"]) {
        skip("node-http", "node introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("node-http");
    let source = generate("node-http", &request(&server));
    dir.write("main.cjs", &source);
    run(dir.path(), "node", &["main.cjs"]);
    verify_post(&server, "node-http");
}

fn node_module(name: &str) -> bool {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Command::new("node")
        .args(["-e", &format!("require.resolve({name:?})")])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[test]
fn exec_axios() {
    if !available("node", &["--version"]) {
        skip("axios", "node introuvable");
        return;
    }
    if !node_module("axios") {
        skip("axios", "paquet npm axios absent");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::in_repo("axios");
    let source = generate("axios", &request(&server));
    dir.write("main.mjs", &source);
    run(dir.path(), "node", &["main.mjs"]);
    verify_post(&server, "axios");
}

#[test]
fn exec_graphql_apollo() {
    if !available("node", &["--version"]) {
        skip("graphql-apollo", "node introuvable");
        return;
    }
    if !node_module("@apollo/client") || !node_module("graphql") {
        skip(
            "graphql-apollo",
            "paquets npm @apollo/client/graphql absents",
        );
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::in_repo("graphql-apollo");
    let source = generate("graphql-apollo", &graphql_request(&server));
    dir.write("main.mjs", &source);
    run(dir.path(), "node", &["main.mjs"]);
    verify_graphql(&server, "graphql-apollo");
}

#[test]
fn exec_graphql_urql() {
    if !available("node", &["--version"]) {
        skip("graphql-urql", "node introuvable");
        return;
    }
    if !node_module("@urql/core") || !node_module("graphql") {
        skip("graphql-urql", "paquets npm @urql/core/graphql absents");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::in_repo("graphql-urql");
    let source = generate("graphql-urql", &graphql_request(&server));
    dir.write("main.mjs", &source);
    run(dir.path(), "node", &["main.mjs"]);
    verify_graphql(&server, "graphql-urql");
}

#[test]
fn exec_java_httpclient() {
    if !available("javac", &["-version"]) || !available("java", &["-version"]) {
        skip("java-httpclient", "JDK introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("java-httpclient");
    let source = generate("java-httpclient", &request(&server));
    dir.write("Main.java", &source);
    std::fs::create_dir_all(dir.path().join("classes")).unwrap();
    run(dir.path(), "javac", &["-d", "classes", "Main.java"]);
    run(dir.path(), "java", &["-cp", "classes", "Main"]);
    verify_post(&server, "java-httpclient");
}

#[test]
fn exec_java_okhttp() {
    let Some(classpath) = std::env::var_os("UF_OKHTTP_CP") else {
        skip("java-okhttp", "classpath OkHttp absent (UF_OKHTTP_CP)");
        return;
    };
    if !available("javac", &["-version"]) || !available("java", &["-version"]) {
        skip("java-okhttp", "JDK introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("java-okhttp");
    let source = generate("java-okhttp", &request(&server));
    dir.write("Main.java", &source);
    std::fs::create_dir_all(dir.path().join("classes")).unwrap();
    let cp = classpath.to_string_lossy().into_owned();
    run(
        dir.path(),
        "javac",
        &["-cp", &cp, "-d", "classes", "Main.java"],
    );
    run(
        dir.path(),
        "java",
        &[
            "-cp",
            &format!("classes{}{cp}", if cfg!(windows) { ";" } else { ":" }),
            "Main",
        ],
    );
    verify_post(&server, "java-okhttp");
}

fn dotnet_framework() -> Option<String> {
    let output = Command::new("dotnet").arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let major: u32 = text.trim().split('.').next()?.parse().ok()?;
    Some(format!("net{major}.0"))
}

fn csproj(framework: &str, package: Option<(&str, &str)>) -> String {
    let mut xml = format!(
        "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <OutputType>Exe</OutputType>\n    <TargetFramework>{framework}</TargetFramework>\n    <Nullable>enable</Nullable>\n    <ImplicitUsings>disable</ImplicitUsings>\n  </PropertyGroup>\n"
    );
    if let Some((name, version)) = package {
        xml.push_str(&format!(
            "  <ItemGroup>\n    <PackageReference Include=\"{name}\" Version=\"{version}\" />\n  </ItemGroup>\n"
        ));
    }
    xml.push_str("</Project>\n");
    xml
}

#[test]
fn exec_csharp_httpclient() {
    let Some(framework) = dotnet_framework() else {
        skip("csharp-httpclient", "SDK dotnet introuvable");
        return;
    };
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("csharp-httpclient");
    dir.write("probe.csproj", &csproj(&framework, None));
    let source = generate("csharp-httpclient", &request(&server));
    dir.write("Program.cs", &source);
    run(dir.path(), "dotnet", &["run", "--project", "probe.csproj"]);
    verify_post(&server, "csharp-httpclient");
}

fn nuget_version(package: &str) -> Option<String> {
    let root = std::env::var_os("NUGET_PACKAGES")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|home| PathBuf::from(home).join(".nuget").join("packages"))
        })
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".nuget").join("packages"))
        })?;
    let mut versions: Vec<String> = std::fs::read_dir(root.join(package))
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    versions.sort();
    versions.pop()
}

#[test]
fn exec_csharp_restsharp() {
    let Some(framework) = dotnet_framework() else {
        skip("csharp-restsharp", "SDK dotnet introuvable");
        return;
    };
    let Some(version) = nuget_version("restsharp") else {
        skip("csharp-restsharp", "paquet NuGet RestSharp absent du cache");
        return;
    };
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("csharp-restsharp");
    dir.write(
        "probe.csproj",
        &csproj(&framework, Some(("RestSharp", &version))),
    );
    let source = generate("csharp-restsharp", &request(&server));
    dir.write("Program.cs", &source);
    run(dir.path(), "dotnet", &["run", "--project", "probe.csproj"]);
    verify_post(&server, "csharp-restsharp");
}

#[test]
fn exec_php_curl() {
    if !available("php", &["--version"]) {
        skip("php-curl", "php introuvable");
        return;
    }
    if !available(
        "php",
        &["-r", "exit(function_exists('curl_init') ? 0 : 1);"],
    ) {
        skip("php-curl", "extension curl de PHP absente");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("php-curl");
    let source = generate("php-curl", &request(&server));
    dir.write("main.php", &source);
    run(dir.path(), "php", &["main.php"]);
    verify_post(&server, "php-curl");
}

#[test]
fn exec_php_guzzle() {
    if !available("php", &["--version"]) {
        skip("php-guzzle", "php introuvable");
        return;
    }
    let Some(autoload) = std::env::var_os("UF_GUZZLE_AUTOLOAD") else {
        skip("php-guzzle", "autoload Guzzle absent (UF_GUZZLE_AUTOLOAD)");
        return;
    };
    let autoload = PathBuf::from(autoload);
    // Le code généré fait require 'vendor/autoload.php' depuis le dossier courant.
    let Some(project) = autoload.parent().and_then(|vendor| vendor.parent()) else {
        skip(
            "php-guzzle",
            "UF_GUZZLE_AUTOLOAD doit pointer vers vendor/autoload.php",
        );
        return;
    };
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("php-guzzle");
    let source = generate("php-guzzle", &request(&server));
    let script = dir.write("main.php", &source);
    run(project, "php", &[script.to_str().unwrap()]);
    verify_post(&server, "php-guzzle");
}

#[test]
fn exec_ruby() {
    if !available("ruby", &["--version"]) {
        skip("ruby", "ruby introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("ruby");
    let source = generate("ruby", &request(&server));
    dir.write("main.rb", &source);
    run(dir.path(), "ruby", &["main.rb"]);
    verify_post(&server, "ruby");
}

#[test]
fn exec_go() {
    if !available("go", &["version"]) {
        skip("go", "go introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("go");
    let source = generate("go", &request(&server));
    dir.write("main.go", &source);
    run(dir.path(), "go", &["run", "main.go"]);
    verify_post(&server, "go");
}

#[test]
fn exec_swift() {
    if !available("swift", &["--version"]) {
        skip("swift", "swift introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("swift");
    let source = generate("swift", &request(&server));
    dir.write("main.swift", &source);
    run(dir.path(), "swift", &["main.swift"]);
    verify_post(&server, "swift");
}

#[test]
fn exec_kotlin_okhttp() {
    let Some(classpath) = std::env::var_os("UF_KOTLIN_CP") else {
        skip(
            "kotlin-okhttp",
            "classpath Kotlin/OkHttp absent (UF_KOTLIN_CP)",
        );
        return;
    };
    if !available("kotlinc", &["-version"]) {
        skip("kotlin-okhttp", "kotlinc introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("kotlin-okhttp");
    let source = generate("kotlin-okhttp", &request(&server));
    dir.write("Main.kt", &source);
    let cp = classpath.to_string_lossy().into_owned();
    run(
        dir.path(),
        "kotlinc",
        &["Main.kt", "-cp", &cp, "-include-runtime", "-d", "main.jar"],
    );
    run(
        dir.path(),
        "java",
        &[
            "-cp",
            &format!("main.jar{}{cp}", if cfg!(windows) { ";" } else { ":" }),
            "MainKt",
        ],
    );
    verify_post(&server, "kotlin-okhttp");
}

#[test]
fn exec_dart_http() {
    if !available("dart", &["--version"]) {
        skip("dart-http", "dart introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("dart-http");
    dir.write(
        "pubspec.yaml",
        "name: ufetch_codegen_probe\nenvironment:\n  sdk: '>=3.0.0 <4.0.0'\ndependencies:\n  http: ^1.0.0\n",
    );
    let source = generate("dart-http", &request(&server));
    dir.write("bin/main.dart", &source);
    let fetched = Command::new("dart")
        .args(["pub", "get"])
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output();
    match fetched {
        Ok(output) if output.status.success() => {}
        _ => {
            skip("dart-http", "dart pub get impossible (paquet http absent)");
            return;
        }
    }
    run(dir.path(), "dart", &["run", "bin/main.dart"]);
    verify_post(&server, "dart-http");
}

#[test]
fn exec_c_curl() {
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|program| available(program, &["--version"]));
    let Some(compiler) = compiler else {
        skip("c-curl", "compilateur C introuvable");
        return;
    };
    let probe = TempDir::new("c-probe");
    probe.write("probe.c", "#include <curl/curl.h>\nint main(void) { curl_global_init(CURL_GLOBAL_DEFAULT); return 0; }\n");
    let probe_ok = Command::new(compiler)
        .args(["probe.c", "-lcurl", "-o", "probe"])
        .current_dir(probe.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !probe_ok {
        skip("c-curl", "en-têtes ou bibliothèque libcurl absents");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("c-curl");
    let source = generate("c-curl", &request(&server));
    dir.write("main.c", &source);
    run(dir.path(), compiler, &["main.c", "-lcurl", "-o", "main"]);
    let binary = if cfg!(windows) { "main.exe" } else { "./main" };
    run(dir.path(), binary, &[]);
    verify_post(&server, "c-curl");
}

#[test]
fn exec_rust_reqwest() {
    if !available("cargo", &["--version"]) {
        skip("rust-reqwest", "cargo introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("rust-reqwest");
    dir.write(
        "Cargo.toml",
        "[package]\nname = \"ufetch-codegen-probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\nreqwest = { version = \"0.13\", default-features = false, features = [\"multipart\", \"rustls\"] }\ntokio = { version = \"1\", features = [\"macros\", \"rt-multi-thread\"] }\n",
    );
    let source = generate("rust-reqwest", &request(&server));
    dir.write("src/main.rs", &source);
    // Hors ligne d'abord : si les crates ne sont pas en cache, le test est
    // ignoré (avertissement) plutôt que de lancer un téléchargement réseau.
    let offline = Command::new("cargo")
        .args(["run", "--offline", "--quiet"])
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    if !offline.status.success() {
        skip(
            "rust-reqwest",
            "crates reqwest/tokio absentes du cache cargo (essayer cargo fetch)",
        );
        eprintln!("{}", String::from_utf8_lossy(&offline.stderr));
        return;
    }
    let log = server.admin("GET", "/log", None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&log.body).unwrap();
    if value["entries"].as_array().map(|a| a.len()).unwrap_or(0) == 1 {
        verify_post(&server, "rust-reqwest");
    } else {
        panic!("rust-reqwest : requête attendue, journal {value}");
    }
}

// ---------------------------------------------------------------- temps réel

use uf_convert::codegen::live::{self, CodegenEmit, CodegenLive, LiveKind};

/// Session que le serveur ferme après deux messages : le programme généré finit.
fn ws(server: &TestServer) -> CodegenLive {
    CodegenLive {
        request: CodegenRequest {
            method: "GET".into(),
            url: format!(
                "{}/ws/flaky?after=2&clean=1",
                server.url().replace("http", "ws")
            ),
            headers: vec![CodegenHeader {
                name: "X-Test".into(),
                value: "bon \"jour\"".into(),
            }],
            body: CodegenBody::None,
        },
        kind: LiveKind::Ws {
            subprotocols: Vec::new(),
            messages: vec!["{\"a\":\"é\"}".into(), "deux".into()],
        },
    }
}

fn sse(server: &TestServer) -> CodegenLive {
    let mut request = request(server);
    request.url = format!("{}/sse/post", server.url());
    CodegenLive {
        request,
        kind: LiveKind::Sse,
    }
}

fn live_source(id: &str, session: &CodegenLive) -> String {
    live::generate(id, session, &CodegenOptions::default()).unwrap()
}

fn printed(label: &str, output: &Output, expected: &str) {
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains(expected),
        "{label} : {text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn exec_live_js() {
    if !available(
        "node",
        &["-e", "process.exit(globalThis.WebSocket ? 0 : 1)"],
    ) {
        skip("ws-js", "node sans WebSocket");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("live-js");
    dir.write("ws.mjs", &live_source("ws-js", &ws(&server)));
    printed("ws-js", &run(dir.path(), "node", &["ws.mjs"]), "deux");
    dir.write("sse.mjs", &live_source("sse-js", &sse(&server)));
    printed("sse-js", &run(dir.path(), "node", &["sse.mjs"]), "é");
}

/// `UF_GRPCURL` : chemin de grpcurl s'il n'est pas dans le `PATH`.
#[test]
fn exec_live_grpcurl() {
    let tool = std::env::var("UF_GRPCURL").unwrap_or_else(|_| "grpcurl".into());
    if !available("sh", &["-c", "true"]) || !available(&tool, &["-version"]) {
        skip("grpc-grpcurl", "sh ou grpcurl introuvable");
        return;
    }
    let server = TestServer::start_grpc().unwrap();
    let protos = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/server/protos");
    let dir = TempDir::new("live-grpcurl");
    for file in ["orders.proto", "common/money.proto"] {
        let text = std::fs::read_to_string(protos.join(file)).unwrap();
        dir.write(&format!("protos/{file}"), &text);
    }
    let call = |method: &str, proto: Option<&str>, messages: &[&str]| CodegenLive {
        request: CodegenRequest {
            method: "POST".into(),
            url: format!(
                "{}/orders.v1.OrderService/{method}",
                server.grpc_url().unwrap().replace("grpc", "http")
            ),
            headers: vec![CodegenHeader {
                name: "x-tenant".into(),
                value: "l'acme".into(),
            }],
            body: CodegenBody::None,
        },
        kind: LiveKind::Grpc {
            service: "orders.v1.OrderService".into(),
            method: method.into(),
            proto: proto.map(str::to_owned),
            messages: messages.iter().map(|m| (*m).to_owned()).collect(),
            deadline_ms: Some(5000),
            verify: true,
        },
    };
    let cases = [
        ("GetOrder", vec!["{ \"id\": \"d'été\" }"], "d'été"),
        (
            "RecordLines",
            vec!["{\"quantity\": 2}", "{\"quantity\": 5}"],
            "\"quantity\": 7",
        ),
        ("WatchOrders", vec!["{ \"count\": 2 }"], "order-2"),
    ];
    for (method, messages, expected) in cases {
        // Sans `.proto`, la server reflection de Node décrit des fichiers sans leurs
        // imports, que grpcurl refuse : seul le fichier est vérifié ici.
        let source = live_source(
            "grpc-grpcurl",
            &call(method, Some("protos/orders.proto"), &messages),
        );
        let source = source.replacen("grpcurl", &format!("'{tool}'"), 1);
        dir.write("call.sh", &source);
        printed(method, &run(dir.path(), "sh", &["call.sh"]), expected);
    }
    let reflected = live_source("grpc-grpcurl", &call("GetOrder", None, &["{}"]));
    assert!(!reflected.contains("proto "), "{reflected}");
}

#[test]
fn exec_live_curl() {
    if !available("sh", &["-c", "curl --version"]) {
        skip("sse-curl", "sh ou curl introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    let dir = TempDir::new("live-curl");
    let source = live_source("sse-curl", &sse(&server));
    assert!(source.starts_with("curl -N "), "{source}");
    dir.write("sse.sh", &source);
    printed("sse-curl", &run(dir.path(), "sh", &["sse.sh"]), "data:");
}

#[test]
fn exec_live_java() {
    if !available("java", &["--version"]) {
        skip("ws-java", "java introuvable");
        return;
    }
    let server = TestServer::start().unwrap();
    for (id, session) in [("ws-java", ws(&server)), ("sse-java", sse(&server))] {
        let dir = TempDir::new(id);
        dir.write("Main.java", &live_source(id, &session));
        let args = ["-Dstdout.encoding=UTF-8", "Main.java"];
        printed(id, &run(dir.path(), "java", &args), "é");
    }
}

#[test]
fn exec_live_csharp() {
    let Some(framework) = dotnet_framework() else {
        skip("ws-csharp", "SDK dotnet introuvable");
        return;
    };
    let server = TestServer::start().unwrap();
    for (id, session, expected) in [
        ("ws-csharp", ws(&server), "deux"),
        ("sse-csharp", sse(&server), "a"),
    ] {
        let dir = TempDir::new(id);
        dir.write("probe.csproj", &csproj(&framework, None));
        dir.write("Program.cs", &live_source(id, &session));
        let args = ["run", "--project", "probe.csproj"];
        printed(id, &run(dir.path(), "dotnet", &args), expected);
    }
}

/// Python et Socket.IO : bibliothèques rarement installées, la syntaxe est vérifiée.
#[test]
fn live_python_and_socketio_sources_parse() {
    let server = TestServer::start().unwrap();
    let sio = CodegenLive {
        request: CodegenRequest {
            method: "GET".into(),
            url: format!("{}?room=a%20b", server.url()),
            ..ws(&server).request
        },
        kind: LiveKind::Sio {
            path: "/sio4".into(),
            namespace: "/game".into(),
            msgpack: true,
            auth: Some(serde_json::json!({ "token": "x", "beta": true, "n": null })),
            emits: vec![CodegenEmit {
                event: "join".into(),
                args: vec![serde_json::json!({ "room": 1 }), serde_json::json!("Ada")],
                ack: true,
            }],
        },
    };
    let dir = TempDir::new("live-parse");
    if available("python", &["--version"]) {
        for (id, session) in [
            ("ws-python", ws(&server)),
            ("sse-python", sse(&server)),
            ("sio-python", sio.clone()),
        ] {
            dir.write("source.py", &live_source(id, &session));
            run(dir.path(), "python", &["-m", "py_compile", "source.py"]);
        }
    } else {
        skip("python", "python introuvable");
    }
    if available("node", &["--version"]) {
        dir.write("sio.mjs", &live_source("sio-js", &sio));
        run(dir.path(), "node", &["--check", "sio.mjs"]);
    } else {
        skip("sio-js", "node introuvable");
    }
}

#[test]
fn live_generators_hide_secrets() {
    let server = TestServer::start().unwrap();
    let options = CodegenOptions {
        secrets: vec![("token".into(), "bon \"jour\"".into())],
        ..CodegenOptions::default()
    };
    for id in live::ids("ws") {
        let source = live::generate(id, &ws(&server), &options).unwrap();
        assert!(source.contains("<SECRET:token>"), "{id} : {source}");
        assert!(!source.contains("jour"), "{id} : {source}");
    }
}

fn soap_request(server: &TestServer, v12: bool) -> CodegenRequest {
    let (kind, namespace) = match v12 {
        true => (
            "application/soap+xml; charset=utf-8; action=\"urn:catalog#GetProduct\"",
            "http://www.w3.org/2003/05/soap-envelope",
        ),
        false => (
            "text/xml; charset=utf-8",
            "http://schemas.xmlsoap.org/soap/envelope/",
        ),
    };
    let header = |name: &str, value: &str| CodegenHeader {
        name: name.into(),
        value: value.into(),
    };
    let mut headers = vec![header("Content-Type", kind), header("X-Test", "bonjour")];
    if !v12 {
        headers.push(header("SOAPAction", "\"urn:catalog#GetProduct\""));
    }
    CodegenRequest {
        method: "POST".into(),
        url: format!("{}/soap", server.url()),
        headers,
        body: CodegenBody::Text(format!(
            "<s:Envelope xmlns:s=\"{namespace}\" xmlns:c=\"urn:catalog\">\n  <s:Header><c:lang>é</c:lang></s:Header>\n  <s:Body><c:GetProductRequest><c:id>1</c:id></c:GetProductRequest></s:Body>\n</s:Envelope>"
        )),
    }
}

/// Joue le code généré en SOAP 1.1 puis 1.2 ; `play` reçoit la source.
fn verify_soap(id: &str, play: impl Fn(&Path, &str) -> Output) {
    for v12 in [false, true] {
        let server = TestServer::start().unwrap();
        let dir = TempDir::new(&format!("{id}-{v12}"));
        let output = play(dir.path(), &generate(id, &soap_request(&server, v12)));
        let entry = last_entry(&server);
        let text = |name: &str| entry["headers"][name].as_str().unwrap_or_default();
        let kind = text("content-type");
        if v12 {
            assert!(kind.starts_with("application/soap+xml"), "{id} : {kind}");
            assert!(kind.contains("urn:catalog#GetProduct"), "{id} : {kind}");
        } else {
            assert!(kind.starts_with("text/xml"), "{id} : {kind}");
            assert_eq!(text("soapaction"), "\"urn:catalog#GetProduct\"", "{id}");
        }
        assert_eq!(text("x-test"), "bonjour", "{id}");
        let body = entry["body"].as_str().unwrap_or_default();
        assert!(
            body.contains("GetProductRequest") && body.contains('é'),
            "{id} : {body}"
        );
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(shown.contains("GetProductResponse"), "{id} : {shown}");
    }
}

#[test]
fn exec_soap_zeep() {
    let Some(python) = python().filter(|python| python_has(python, "zeep")) else {
        skip("soap-zeep", "python ou zeep introuvable");
        return;
    };
    verify_soap("soap-zeep", |dir, source| {
        std::fs::write(dir.join("main.py"), source).unwrap();
        run(dir, python, &["-X", "utf8", "main.py"])
    });
}

#[test]
fn exec_soap_jaxws() {
    let Some(classpath) = std::env::var_os("UF_JAXWS_CP") else {
        skip("soap-jaxws", "classpath JAX-WS absent (UF_JAXWS_CP)");
        return;
    };
    let classpath = classpath.to_string_lossy().into_owned();
    verify_soap("soap-jaxws", |dir, source| {
        std::fs::write(dir.join("Main.java"), source).unwrap();
        let compile = [
            "-encoding",
            "UTF-8",
            "-cp",
            &classpath,
            "-d",
            ".",
            "Main.java",
        ];
        run(dir, "javac", &compile);
        let separator = if cfg!(windows) { ';' } else { ':' };
        let classes = format!("{classpath}{separator}.");
        run(dir, "java", &["-cp", &classes, "Main"])
    });
}

#[test]
fn exec_soap_wcf() {
    let (Some(framework), Some(version)) = (
        dotnet_framework(),
        nuget_version("system.servicemodel.http"),
    ) else {
        skip(
            "soap-wcf",
            "SDK dotnet ou System.ServiceModel.Http introuvable",
        );
        return;
    };
    let project = csproj(&framework, Some(("System.ServiceModel.Http", &version)));
    verify_soap("soap-wcf", |dir, source| {
        std::fs::write(dir.join("probe.csproj"), &project).unwrap();
        std::fs::write(dir.join("Program.cs"), source).unwrap();
        run(dir, "dotnet", &["run", "--project", "probe.csproj"])
    });
}

#[test]
fn exec_soap_php() {
    if !available("php", &["-r", "exit(class_exists('SoapClient') ? 0 : 1);"]) {
        skip("soap-php", "php ou son extension soap introuvable");
        return;
    }
    verify_soap("soap-php", |dir, source| {
        std::fs::write(dir.join("main.php"), source).unwrap();
        run(dir, "php", &["main.php"])
    });
}
